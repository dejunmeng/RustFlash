// Software text rendering for AVM2 TextField and FTE text objects.
//
// The AVM2 display tree already has the layout and formatting model.  This
// module deliberately keeps rendering separate from that model: it reads the
// UTF-16 text/spans, reuses the existing line breaking and advances, and
// rasterizes the outline fonts already shipped with the player.  No platform
// font service or network resource is needed for device text.

fn avm2_text_render_close_contour(
    edges: &mut Vec<GfxEdge>,
    current: &mut (f64, f64),
    start: &mut (f64, f64),
    active: &mut bool,
) {
    if *active
        && ((current.0 - start.0).abs() > 1.0e-6
            || (current.1 - start.1).abs() > 1.0e-6)
    {
        edges.push(GfxEdge::Line {
            x0: current.0,
            y0: current.1,
            x1: start.0,
            y1: start.1,
        });
    }
    *current = *start;
    *active = false;
}

/// Flatten one SWF glyph into font-design-unit edges.  The glyph matrix is
/// applied later, together with the display object's global matrix.
fn avm2_text_render_glyph_edges(records: &[crate::swf::ShapeRecord]) -> Vec<GfxEdge> {
    let mut edges = Vec::new();
    let mut current = (0.0, 0.0);
    let mut start = current;
    let mut active = false;
    for record in records {
        match record {
            crate::swf::ShapeRecord::Style(style) => {
                if let Some((x, y)) = style.move_to {
                    avm2_text_render_close_contour(
                        &mut edges,
                        &mut current,
                        &mut start,
                        &mut active,
                    );
                    current = (x as f64, y as f64);
                    start = current;
                    active = true;
                }
            }
            crate::swf::ShapeRecord::Edge(edge) => {
                if !active {
                    current = (0.0, 0.0);
                    start = current;
                    active = true;
                }
                match edge {
                    crate::swf::EdgeRec::Straight { dx, dy } => {
                        let next = (current.0 + *dx as f64, current.1 + *dy as f64);
                        if (next.0 - current.0).abs() > 1.0e-6
                            || (next.1 - current.1).abs() > 1.0e-6
                        {
                            edges.push(GfxEdge::Line {
                                x0: current.0,
                                y0: current.1,
                                x1: next.0,
                                y1: next.1,
                            });
                        }
                        current = next;
                    }
                    crate::swf::EdgeRec::Curved {
                        cdx,
                        cdy,
                        adx,
                        ady,
                    } => {
                        let control = (current.0 + *cdx as f64, current.1 + *cdy as f64);
                        let next = (control.0 + *adx as f64, control.1 + *ady as f64);
                        gfx_push_quad(
                            &mut edges,
                            current.0,
                            current.1,
                            control.0,
                            control.1,
                            next.0,
                            next.1,
                            0.35,
                        );
                        current = next;
                    }
                }
            }
            crate::swf::ShapeRecord::End => {
                avm2_text_render_close_contour(
                    &mut edges,
                    &mut current,
                    &mut start,
                    &mut active,
                );
                break;
            }
        }
    }
    avm2_text_render_close_contour(&mut edges, &mut current, &mut start, &mut active);
    edges
}

impl Avm2 {
    fn avm2_text_render_format_at(
        &self,
        id: ObjId,
        index: usize,
        default: Option<ObjId>,
    ) -> Option<ObjId> {
        self.heap
            .get(id)
            .and_then(|object| object.text_field.as_ref())
            .and_then(|data| {
                data.spans
                    .iter()
                    .find(|span| index >= span.start && index < span.end)
                    .map(|span| span.format)
            })
            .or(default)
    }

    fn avm2_text_render_values(&self, id: ObjId, format: Option<ObjId>) -> (String, f64, u32, bool, bool) {
        let get = |name| format.and_then(|format| self.heap.lookup(format, name));
        let font = get("font")
            .map(|value| value.as_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "Times New Roman".to_string());
        let size = get("size")
            .map(|value| value.as_number())
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(12.0);
        let color = get("color")
            .or_else(|| self.heap.lookup(id, "textColor"))
            .map(|value| value.as_uint32() & 0x00ff_ffff)
            .unwrap_or(0);
        let bold = get("bold").map(|value| value.as_bool()).unwrap_or(false);
        let italic = get("italic").map(|value| value.as_bool()).unwrap_or(false);
        (font, size, color, bold, italic)
    }

    fn avm2_text_render_font_face(
        &self,
        font_name: &str,
        bold: bool,
        italic: bool,
        embedded: bool,
    ) -> Arc<crate::swf::FontDef> {
        if embedded {
            if let Some(font) = self
                .font_metrics
                .get(&crate::fonts::normalize_font_name(font_name))
                .filter(|font| !font.glyphs.is_empty())
            {
                return font.clone();
            }
        }
        let lower = font_name.to_ascii_lowercase();
        let base = if lower.contains("times") || lower.contains("serif") || lower == "_serif" {
            1
        } else if lower.contains("courier")
            || lower.contains("typewriter")
            || lower == "_typewriter"
        {
            17
        } else {
            // Verdana, Arial, Helvetica, Flex's default device face, and
            // unknown families all use the built-in sans outlines.
            9
        };
        crate::builtin::builtin_styled(base, bold, italic)
    }

    fn avm2_text_render_font(&self, id: ObjId, font_name: &str, bold: bool, italic: bool) -> Arc<crate::swf::FontDef> {
        let embedded = self
            .heap
            .lookup(id, "embedFonts")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        self.avm2_text_render_font_face(font_name, bold, italic, embedded)
    }

    fn avm2_text_render_is_fte_line(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "TextLine"))
            .unwrap_or(false)
    }

    fn avm2_text_render_fte_format(&self, content: &Value) -> Option<ObjId> {
        let Value::Object(id) = content else {
            return None;
        };
        if self.fte_class_is(*id, "GroupElement") {
            for child in self.fte_vector_items(&self.fte_prop(*id, "__fte_elements")) {
                if let Some(format) = self.avm2_text_render_fte_format(&child) {
                    return Some(format);
                }
            }
            return None;
        }
        match self.heap.lookup(*id, "elementFormat") {
            Some(Value::Object(format)) => Some(format),
            _ => None,
        }
    }

    fn avm2_text_render_fte_values(&self, format: Option<ObjId>) -> (String, f64, u32, bool, bool) {
        let get = |name| format.and_then(|format| self.heap.lookup(format, name));
        let description = match get("fontDescription") {
            Some(Value::Object(description)) => Some(description),
            _ => None,
        };
        let font = description
            .and_then(|description| self.heap.lookup(description, "fontName"))
            .map(|value| value.as_string())
            .filter(|name| !name.is_empty())
            .unwrap_or_else(|| "_serif".to_string());
        let size = get("fontSize")
            .map(|value| value.as_number())
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(12.0);
        let color = get("color")
            .map(|value| value.as_uint32() & 0x00ff_ffff)
            .unwrap_or(0);
        let bold = description
            .and_then(|description| self.heap.lookup(description, "fontWeight"))
            .map(|value| value.as_string() == "bold")
            .unwrap_or(false);
        let italic = description
            .and_then(|description| self.heap.lookup(description, "fontPosture"))
            .map(|value| value.as_string() == "italic")
            .unwrap_or(false);
        (font, size, color, bold, italic)
    }

    fn avm2_text_render_clip(&self, id: ObjId, view: &DispMat) -> (i64, i64, i64, i64) {
        let matrix = view.mul(&self.display_global_matrix(id));
        let (x, y, width, height) = self.display_text_field_bounds(id);
        if !x.is_finite() || !y.is_finite() || !width.is_finite() || !height.is_finite() {
            return (0, 0, 0, 0);
        }
        let corners = [
            matrix.apply(x, y),
            matrix.apply(x + width, y),
            matrix.apply(x, y + height),
            matrix.apply(x + width, y + height),
        ];
        let min_x = corners.iter().map(|point| point.0).fold(f64::INFINITY, f64::min);
        let max_x = corners.iter().map(|point| point.0).fold(f64::NEG_INFINITY, f64::max);
        let min_y = corners.iter().map(|point| point.1).fold(f64::INFINITY, f64::min);
        let max_y = corners.iter().map(|point| point.1).fold(f64::NEG_INFINITY, f64::max);
        if !min_x.is_finite() || !min_y.is_finite() || !max_x.is_finite() || !max_y.is_finite() {
            return (0, 0, 0, 0);
        }
        (
            min_x.floor() as i64,
            min_y.floor() as i64,
            max_x.ceil() as i64,
            max_y.ceil() as i64,
        )
    }

}

/// Backend abstraction for AVM2 text drawing. The CPU rasterizer and the
/// GPU scene builder share the same layout/glyph code; only clipping and
/// fill submission differ.
trait AvmTextRenderSink {
    fn vm(&self) -> &Avm2;
    fn text_view(&self) -> DispMat;
    fn glyph_cache_mut(&mut self) -> &mut HashMap<(usize, u16), Rc<Vec<GfxEdge>>>;
    fn text_clip_enter(&mut self, rect: (i64, i64, i64, i64));
    fn text_clip_leave(&mut self);
    fn draw_text_fill(&mut self, mat: &DispMat, color: u32, alpha: f64, edges: &[GfxEdge]);
}

fn avm2_text_render_glyph_for<S: AvmTextRenderSink + ?Sized>(
    sink: &mut S,
    font: &Arc<crate::swf::FontDef>,
    glyph: usize,
) -> Rc<Vec<GfxEdge>> {
    let key = (Arc::as_ptr(font) as usize, glyph as u16);
    if let Some(edges) = sink.glyph_cache_mut().get(&key) {
        return edges.clone();
    }
    let edges = Rc::new(
        font.glyphs
            .get(glyph)
            .map(|records| avm2_text_render_glyph_edges(records))
            .unwrap_or_default(),
    );
    sink.glyph_cache_mut().insert(key, edges.clone());
    edges
}

fn avm2_text_render_line_for<S: AvmTextRenderSink + ?Sized>(
    sink: &mut S,
    id: ObjId,
    units: &[u16],
    line: &TextLineInfo,
    line_x: f64,
    baseline: f64,
    default: Option<ObjId>,
    alpha: f64,
) {
    if line.content_end <= line.start || alpha <= 0.0 {
        return;
    }
    let advances = sink
        .vm()
        .text_field_advances(id, units, line.start, line.content_end, default);
    let global = sink.vm().display_global_matrix(id);
    let spans = sink
        .vm()
        .heap
        .get(id)
        .and_then(|object| object.text_field.as_ref())
        .map(|data| data.spans.clone())
        .unwrap_or_default();
    let mut cursor = line_x;
    for (offset, unit) in units[line.start..line.content_end].iter().enumerate() {
        let index = line.start + offset;
        let format = spans
            .iter()
            .find(|span| index >= span.start && index < span.end)
            .map(|span| span.format)
            .or(default);
        let (font_name, size, color, bold, italic) =
            sink.vm().avm2_text_render_values(id, format);
        let font = sink
            .vm()
            .avm2_text_render_font(id, &font_name, bold, italic);
        let advance = advances.get(offset).copied().unwrap_or(size * 0.5);
        if !matches!(*unit, 0x0009 | 0x000d | 0x000a | 0x0020) {
            if let Some(glyph) = crate::textedit::font_find_glyph(&font, *unit) {
                if glyph < font.glyphs.len() {
                    let em = if font.em == 0 { 1024 } else { font.em } as f64;
                    let scale = (size / em).max(0.0001) as f32;
                    let glyph_matrix = DispMat {
                        a: scale,
                        b: 0.0,
                        c: 0.0,
                        d: scale,
                        tx: rf_twips_from_pixels(cursor),
                        ty: rf_twips_from_pixels(baseline),
                    };
                    let matrix = global.mul(&glyph_matrix);
                    let edges = avm2_text_render_glyph_for(sink, &font, glyph);
                    if !edges.is_empty() {
                        sink.draw_text_fill(&matrix, color, alpha, &edges);
                    }
                }
            }
        }
        cursor += advance;
    }
}

/// Draw an AVM2 TextField into the active render sink.
fn draw_text_field_for<S: AvmTextRenderSink + ?Sized>(sink: &mut S, id: ObjId, alpha: f64) {
    if !sink.vm().object_is_text_field(id) || alpha <= 0.0 {
        return;
    }
    let text = sink.vm().text_field_text_value(id);
    if text.is_empty() {
        return;
    }
    let (bounds_x, bounds_y, bounds_width, bounds_height) =
        sink.vm().display_text_field_bounds(id);
    if bounds_width <= 0.0 || bounds_height <= 0.0 {
        return;
    }
    let units: Vec<u16> = text.encode_utf16().collect();
    let default = sink.vm().text_field_default_format(id);
    let mut lines = sink.vm().text_field_line_info(id);
    if lines.is_empty() {
        return;
    }
    if let Some(display) = sink.vm().heap.get(id).and_then(|o| o.display.as_ref()) {
        display.text_pixels_rendered.set(true);
    }
    if !sink
        .vm()
        .heap
        .lookup(id, "multiline")
        .map(|value| value.as_bool())
        .unwrap_or(false)
    {
        lines.truncate(1);
    }
    let scroll_v = sink
        .vm()
        .heap
        .lookup(id, "scrollV")
        .map(|value| value.as_int32())
        .unwrap_or(1)
        .max(1) as usize;
    let scroll_h = sink
        .vm()
        .heap
        .lookup(id, "scrollH")
        .map(|value| value.as_number())
        .filter(|value| value.is_finite())
        .unwrap_or(0.0)
        .max(0.0);
    let first_visible = scroll_v.saturating_sub(1).min(lines.len());
    let mut y = bounds_y + 2.0
        - lines[..first_visible]
            .iter()
            .map(|line| line.height)
            .sum::<f64>();
    let available = (bounds_width - 4.0).max(0.0);
    let view = sink.text_view();
    let own_clip = sink.vm().avm2_text_render_clip(id, &view);
    sink.text_clip_enter(own_clip);
    for (line_index, line) in lines.iter().enumerate() {
        if line_index < first_visible {
            y += line.height;
            continue;
        }
        let format = sink.vm().avm2_text_render_format_at(id, line.start, default);
        let align = format
            .and_then(|format| sink.vm().heap.lookup(format, "align"))
            .map(|value| value.as_string())
            .unwrap_or_else(|| "left".to_string());
        let line_width = line.width.max(0.0);
        let mut x = bounds_x + 2.0 + line.offset - scroll_h;
        match align.as_str() {
            "center" => x += ((available - line_width) * 0.5).max(0.0),
            "right" => x += (available - line_width).max(0.0),
            _ => {}
        }
        avm2_text_render_line_for(sink, id, &units, line, x, y + line.ascent, default, alpha);
        y += line.height;
    }
    sink.text_clip_leave();
}

/// Basic FTE TextLine rendering.  TextBlock owns the text and layout;
/// TextLine owns the UTF-16 range and display transform.
fn draw_fte_text_line_for<S: AvmTextRenderSink + ?Sized>(sink: &mut S, id: ObjId, alpha: f64) {
    if !sink.vm().avm2_text_render_is_fte_line(id) || alpha <= 0.0 {
        return;
    }
    if sink
        .vm()
        .heap
        .lookup(id, "__fte_hide_text_block")
        .map(|value| value.as_bool())
        .unwrap_or(false)
    {
        return;
    }
    let block = match sink.vm().heap.lookup(id, "textBlock") {
        Some(Value::Object(block)) => block,
        _ => return,
    };
    let content = sink.vm().fte_prop(block, "content");
    let Ok(text) = sink.vm().fte_raw_content_text(&content) else {
        return;
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    let start = sink
        .vm()
        .heap
        .lookup(id, "textBlockBeginIndex")
        .map(|value| value.as_int32())
        .unwrap_or(0)
        .max(0) as usize;
    let length = sink
        .vm()
        .heap
        .lookup(id, "rawTextLength")
        .map(|value| value.as_int32())
        .unwrap_or(0)
        .max(0) as usize;
    let end = start.saturating_add(length).min(units.len());
    if start >= end || start >= units.len() {
        return;
    }
    let (_, _, bounds_width, bounds_height) = sink.vm().display_text_field_bounds(id);
    if bounds_width <= 0.0 || bounds_height <= 0.0 {
        return;
    }
    let format = sink.vm().avm2_text_render_fte_format(&content);
    let (font_name, size, color, bold, italic) = sink.vm().avm2_text_render_fte_values(format);
    let font = sink
        .vm()
        .avm2_text_render_font_face(&font_name, bold, italic, true);
    let em = if font.em == 0 { 1024 } else { font.em } as f64;
    let scale = (size / em).max(0.0001) as f32;
    let baseline = sink
        .vm()
        .heap
        .lookup(id, "ascent")
        .map(|value| value.as_number())
        .filter(|value| value.is_finite())
        .unwrap_or(size * 0.8);
    let global = sink.vm().display_global_matrix(id);
    let view = sink.text_view();
    let own_clip = sink.vm().avm2_text_render_clip(id, &view);
    sink.text_clip_enter(own_clip);
    let mut cursor = 2.0;
    for unit in &units[start..end] {
        let glyph = crate::textedit::font_find_glyph(&font, *unit);
        let advance = glyph
            .and_then(|glyph| font.advances.get(glyph).copied())
            .map(|advance| advance as f64 / em * size)
            .unwrap_or(size * 0.5);
        if !matches!(*unit, 0x0009 | 0x000d | 0x000a | 0x0020) {
            if let Some(glyph) = glyph {
                if glyph < font.glyphs.len() {
                    let glyph_matrix = DispMat {
                        a: scale,
                        b: 0.0,
                        c: 0.0,
                        d: scale,
                        tx: rf_twips_from_pixels(cursor),
                        ty: rf_twips_from_pixels(baseline),
                    };
                    let matrix = global.mul(&glyph_matrix);
                    let edges = avm2_text_render_glyph_for(sink, &font, glyph);
                    if !edges.is_empty() {
                        sink.draw_text_fill(&matrix, color, alpha, &edges);
                    }
                }
            }
        }
        cursor += if *unit == 0x0009 { size * 2.7 } else { advance };
    }
    sink.text_clip_leave();
}

impl<'a> AvmRenderCtx<'a> {
    fn draw_text_field(&mut self, id: ObjId, alpha: f64) {
        draw_text_field_for(self, id, alpha);
    }

    fn draw_fte_text_line(&mut self, id: ObjId, alpha: f64) {
        draw_fte_text_line_for(self, id, alpha);
    }
}

impl<'a> AvmTextRenderSink for AvmRenderCtx<'a> {
    fn vm(&self) -> &Avm2 {
        self.vm
    }

    fn text_view(&self) -> DispMat {
        self.view
    }

    fn glyph_cache_mut(&mut self) -> &mut HashMap<(usize, u16), Rc<Vec<GfxEdge>>> {
        &mut self.glyph_cache
    }

    fn text_clip_enter(&mut self, own_clip: (i64, i64, i64, i64)) {
        self.text_clip_stack.push(self.clip_rect);
        self.clip_rect = Some(match self.clip_rect {
            Some(old) => (
                old.0.max(own_clip.0),
                old.1.max(own_clip.1),
                old.2.min(own_clip.2),
                old.3.min(own_clip.3),
            ),
            None => own_clip,
        });
    }

    fn text_clip_leave(&mut self) {
        self.clip_rect = self.text_clip_stack.pop().flatten();
    }

    fn draw_text_fill(&mut self, mat: &DispMat, color: u32, alpha: f64, edges: &[GfxEdge]) {
        self.draw_fill(mat, color, alpha, edges);
    }
}

#[cfg(test)]
mod text_render_tests {
    use super::*;

    #[test]
    fn builtin_ascii_glyphs_flatten_to_finite_edges() {
        let font = crate::builtin::builtin_styled(9, false, false);
        let mut drawn = 0usize;
        for code in 32u16..=126 {
            let Some(glyph) = crate::textedit::font_find_glyph(&font, code) else {
                continue;
            };
            let Some(records) = font.glyphs.get(glyph) else {
                continue;
            };
            let edges = avm2_text_render_glyph_edges(records);
            assert!(edges.iter().all(|edge| match edge {
                GfxEdge::Line { x0, y0, x1, y1 } => {
                    x0.is_finite() && y0.is_finite() && x1.is_finite() && y1.is_finite()
                }
            }));
            if code == b'A' as u16 {
                assert!(!edges.is_empty(), "built-in sans A must have outlines");
                drawn += 1;
            }
        }
        assert_eq!(drawn, 1);
    }

    #[test]
    fn glyph_flattening_closes_an_open_contour() {
        let records = vec![
            crate::swf::ShapeRecord::Style(crate::swf::StyleRec {
                move_to: Some((0, 0)),
                fill0: Some(1),
                fill1: None,
                line: None,
                new_styles: None,
            }),
            crate::swf::ShapeRecord::Edge(crate::swf::EdgeRec::Straight { dx: 10, dy: 0 }),
            crate::swf::ShapeRecord::End,
        ];
        let edges = avm2_text_render_glyph_edges(&records);
        assert!(edges.iter().any(|edge| matches!(
            edge,
            GfxEdge::Line { x0, y0, x1, y1 }
                if *x0 == 10.0 && *y0 == 0.0 && *x1 == 0.0 && *y1 == 0.0
        )));
    }
}
