//! Top-level player: owns the parsed SWF, display list, rasterizer, AVM state
//! and the frame clock.

use crate::abc::AbcFile;
use crate::avm1::{AvmState, Value};
use crate::avm2::Avm2;
use crate::display::{DisplayList, SCALE_SHOW_ALL};
use crate::geom::SPoint;
use crate::raster::Raster;
use crate::sound::{decode_sound, DecodedSound, SoundEvent};
use crate::swf::{parse_swf, Character, Swf, Tag};
use crate::textedit::EditKey;
use std::collections::HashMap;
use std::fmt::Write as _;
use std::rc::Rc;

static mut GPU_ENABLED: bool = false;

/// Whether the front-end requested the GPU (WebGL2) renderer.
pub fn gpu_enabled() -> bool {
    unsafe { GPU_ENABLED }
}

pub fn set_gpu_enabled(on: bool) {
    unsafe {
        GPU_ENABLED = on;
    }
}

pub struct Player {
    pub swf: Swf,
    /// Size in bytes of the SWF data passed to load (AVM1 byte progress).
    pub swf_bytes_len: usize,
    /// Raw SWF data passed to load (root LoaderInfo.bytes).
    raw_swf: Vec<u8>,
    pub display: DisplayList,
    pub raster: Raster,
    pub avm: AvmState,
    /// AVM2 runtime for ActionScript 3 movies (`FileAttributes` AS3 flag or
    /// any `DoABC` tag). `None` for AVM1 movies.
    pub avm2: Option<Avm2>,
    /// First error encountered while loading/initializing AVM2 scripts.
    pub avm2_error: Option<String>,
    pub frame_rate: f32,
    pub frame_delay_ms: f64,
    pub num_frames: u16,
    pub root_tid: usize,
    pub playing: bool,
    pub auto_advance: bool,
    pub next_frame_time: f64,
    pub now_ms: f64,
    pub started_ms: f64,
    pub mouse: Option<SPoint>,
    pub mouse_down: bool,
    pub rgba: Vec<u8>,
    pub log_cursor: usize,
    pub error: Option<String>,
    /// Pixel rectangles updated by the most recent render.
    pub dirty_px: Vec<crate::geom::SRect>,
    /// Flattened [x0,y0,x1,y1,...] copy of `dirty_px` for the WASM ABI.
    pub dirty_raw: Vec<i32>,
    /// Next time the EditText caret blink phase toggles (ms).
    pub next_blink_ms: f64,
    /// Lazily decoded sound definitions by character id.
    pub sound_cache: HashMap<u16, DecodedSound>,
    /// True when the WebGL2 scene builder is active instead of the CPU rasterizer.
    pub gpu: bool,
    /// Tessellated scene buffers consumed by the WebGL2 front-end.
    pub gpu_scene: crate::gpu::GpuScene,
    /// Directory used to resolve relative Loader/URLRequest paths.
    pub base_dir: Option<String>,
    clipboard_text: String,
}

/// ActionScript 3 movies carry the `FileAttributes.ActionScript3` flag and/or
/// `DoABC`/`DoABC2` tags. Those movies use AVM2 only; AVM1 is disabled.
fn is_as3_swf(swf: &Swf) -> bool {
    if swf.version < 9 {
        return false;
    }
    swf.tags.iter().any(|t| match t {
        Tag::DoAbc { .. } => true,
        Tag::FileAttributes { flags } => flags & 0x08 != 0,
        _ => false,
    })
}

/// Parse each `DoABC` tag in stream order and run its scripts on `vm`.
/// Traces are appended to `logs`; the first parse/run error is recorded in
/// `error` while remaining ABCs are still loaded (cross-ABC references need
/// every later script to be installed).
fn swf_edit_text_plain_text(text: &crate::swf::EditTextDef) -> String {
    if !text.html {
        return text.initial_text.clone();
    }
    fn entity(body: &str) -> Option<char> {
        match body {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            "nbsp" => Some('\u{00a0}'),
            _ => {
                let value = if let Some(hex) = body.strip_prefix("#x").or_else(|| body.strip_prefix("#X")) {
                    u32::from_str_radix(hex, 16).ok()?
                } else if let Some(decimal) = body.strip_prefix('#') {
                    decimal.parse::<u32>().ok()?
                } else {
                    return None;
                };
                char::from_u32(value)
            }
        }
    }

    let mut out = String::new();
    let mut p_open = false;
    let mut chars = text.initial_text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '<' => {
                let mut tag = String::new();
                for c in chars.by_ref() {
                    if c == '>' {
                        break;
                    }
                    tag.push(c);
                }
                let tag = tag.to_ascii_lowercase();
                if tag == "p" || tag.starts_with("p ") {
                    p_open = true;
                } else if tag == "/p" {
                    if p_open && text.multiline {
                        out.push('\n');
                    }
                    p_open = false;
                } else if tag.starts_with("br") && text.multiline {
                    out.push('\n');
                }
            }
            '&' => {
                let mut body = String::new();
                let mut closed = false;
                for c in chars.by_ref() {
                    if c == ';' {
                        closed = true;
                        break;
                    }
                    body.push(c);
                }
                if closed {
                    if let Some(decoded) = entity(&body) {
                        out.push(decoded);
                    } else {
                        out.push('&');
                        out.push_str(&body);
                        out.push(';');
                    }
                } else {
                    out.push('&');
                    out.push_str(&body);
                }
            }
            _ => out.push(c),
        }
    }
    out
}

fn timeline_text_format(
    text: &crate::swf::EditTextDef,
    dictionary: &HashMap<u16, Rc<crate::swf::Character>>,
) -> crate::avm2::TimelineTextFormat {
    let font = text.font_id.and_then(|id| dictionary.get(&id)).and_then(|character| {
        match &**character {
            Character::Font(font) => Some(font),
            _ => None,
        }
    });
    let font_name = text
        .font_class
        .clone()
        .or_else(|| font.map(|font| font.name.clone()))
        .unwrap_or_else(|| "Times New Roman".to_string());
    let align = match text.align {
        0 => "left",
        1 => "center",
        2 => "right",
        _ => "justify",
    };
    crate::avm2::TimelineTextFormat {
        font: font_name,
        size: if text.font_height == 0 {
            12.0
        } else {
            text.font_height as f64 / 20.0
        },
        color: text.text_color & 0x00ff_ffff,
        align: align.to_string(),
        left_margin: if text.has_layout {
            text.left_margin as f64 / 20.0
        } else {
            0.0
        },
        right_margin: if text.has_layout {
            text.right_margin as f64 / 20.0
        } else {
            0.0
        },
        indent: if text.has_layout {
            ((text.indent as i16) as f64 / 20.0).round_ties_even()
        } else {
            0.0
        },
        leading: if text.has_layout {
            text.leading as f64 / 20.0
        } else {
            0.0
        },
        bold: !text.html && font.map(|font| font.bold).unwrap_or(false),
        italic: !text.html && font.map(|font| font.italic).unwrap_or(false),
        multiline: text.multiline,
        word_wrap: text.word_wrap,
        auto_size: text.auto_size,
        advanced_rendering: text.advanced_rendering,
        grid_fit: text.grid_fit,
        thickness: text.thickness,
        sharpness: text.sharpness,
    }
}

/// Convert SWF shape records into flattened fill edges in local pixel
/// coordinates for AVM2 shapeFlag hit testing.
fn shape_fill_edges(ch: &Character) -> Rc<Vec<crate::avm2::GfxEdge>> {
    let records: &[crate::swf::ShapeRecord] = match ch {
        Character::Shape(d) => &d.records,
        Character::Morph(d) => &d.start_records,
        _ => return Rc::new(Vec::new()),
    };
    let mut out: Vec<crate::avm2::GfxEdge> = Vec::new();
    let mut cursor = (0i32, 0i32);
    let mut fill0 = false;
    let mut fill1 = false;
    for rec in records {
        match rec {
            crate::swf::ShapeRecord::Style(s) => {
                if let Some((x, y)) = s.move_to {
                    cursor = (x, y);
                }
                if let Some(i) = s.fill0 {
                    fill0 = i > 0;
                }
                if let Some(i) = s.fill1 {
                    fill1 = i > 0;
                }
                if let Some((fills, _lines)) = &s.new_styles {
                    // Style indices refer to the new style tables; a zero
                    // active index means no fill on that side.
                    if let Some(i) = s.fill0 {
                        fill0 = i > 0 && (i as usize - 1) < fills.len();
                    }
                    if let Some(i) = s.fill1 {
                        fill1 = i > 0 && (i as usize - 1) < fills.len();
                    }
                }
            }
            crate::swf::ShapeRecord::Edge(er) => match er {
                crate::swf::EdgeRec::Straight { dx, dy } => {
                    let next = (cursor.0 + dx, cursor.1 + dy);
                    if fill0 || fill1 {
                        out.push(crate::avm2::GfxEdge::Line {
                            x0: cursor.0 as f64 / 20.0,
                            y0: cursor.1 as f64 / 20.0,
                            x1: next.0 as f64 / 20.0,
                            y1: next.1 as f64 / 20.0,
                        });
                    }
                    cursor = next;
                }
                crate::swf::EdgeRec::Curved { cdx, cdy, adx, ady } => {
                    let control = (cursor.0 + cdx, cursor.1 + cdy);
                    let next = (control.0 + adx, control.1 + ady);
                    if fill0 || fill1 {
                        crate::avm2::gfx_push_quad(
                            &mut out,
                            cursor.0 as f64 / 20.0,
                            cursor.1 as f64 / 20.0,
                            control.0 as f64 / 20.0,
                            control.1 as f64 / 20.0,
                            next.0 as f64 / 20.0,
                            next.1 as f64 / 20.0,
                            0.01,
                        );
                    }
                    cursor = next;
                }
            },
            crate::swf::ShapeRecord::End => {}
        }
    }
    Rc::new(out)
}

#[derive(Clone, Copy)]
struct SwfAffine {
    a: f64,
    b: f64,
    c: f64,
    d: f64,
    tx: f64,
    ty: f64,
}

impl SwfAffine {
    const IDENTITY: Self = Self { a: 1.0, b: 0.0, c: 0.0, d: 1.0, tx: 0.0, ty: 0.0 };

    fn from_matrix(m: &crate::geom::Matrix) -> Self {
        Self {
            a: m.a as f64 / 65536.0,
            b: m.b as f64 / 65536.0,
            c: m.c as f64 / 65536.0,
            d: m.d as f64 / 65536.0,
            tx: m.tx as f64 / 20.0,
            ty: m.ty as f64 / 20.0,
        }
    }

    fn mul(&self, o: &Self) -> Self {
        Self {
            a: self.a * o.a + self.c * o.b,
            b: self.b * o.a + self.d * o.b,
            c: self.a * o.c + self.c * o.d,
            d: self.b * o.c + self.d * o.d,
            tx: self.a * o.tx + self.c * o.ty + self.tx,
            ty: self.b * o.tx + self.d * o.ty + self.ty,
        }
    }

    fn transform_rect(&self, r: (f64, f64, f64, f64)) -> (f64, f64, f64, f64) {
        let (x, y, w, h) = r;
        let pts = [
            (x, y),
            (x + w, y),
            (x, y + h),
            (x + w, y + h),
        ];
        let mut x0 = f64::INFINITY;
        let mut y0 = f64::INFINITY;
        let mut x1 = f64::NEG_INFINITY;
        let mut y1 = f64::NEG_INFINITY;
        for (px, py) in pts {
            let ox = self.a * px + self.c * py + self.tx;
            let oy = self.b * px + self.d * py + self.ty;
            x0 = x0.min(ox);
            y0 = y0.min(oy);
            x1 = x1.max(ox);
            y1 = y1.max(oy);
        }
        (x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0))
    }
}

fn srect_pixels(r: &crate::geom::SRect) -> Option<(f64, f64, f64, f64)> {
    if r.xmax <= r.xmin && r.ymax <= r.ymin {
        return None;
    }
    let x = r.xmin as f64 / 20.0;
    let y = r.ymin as f64 / 20.0;
    let w = r.xmax as f64 / 20.0 - x;
    let h = r.ymax as f64 / 20.0 - y;
    Some((x, y, w, h))
}

fn union_bounds(
    acc: Option<(f64, f64, f64, f64)>,
    next: Option<(f64, f64, f64, f64)>,
) -> Option<(f64, f64, f64, f64)> {
    match (acc, next) {
        (Some(a), Some(b)) => {
            let x0 = a.0.min(b.0);
            let y0 = a.1.min(b.1);
            let x1 = (a.0 + a.2).max(b.0 + b.2);
            let y1 = (a.1 + a.3).max(b.1 + b.3);
            Some((x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)))
        }
        (Some(a), None) => Some(a),
        (None, b) => b,
    }
}

/// Local-space bounds in pixels of a SWF character, used for SimpleButton
/// states (whose ButtonRecord children are not separate AVM2 timeline specs).
fn character_local_bounds_pixels(
    ch: &Character,
    dictionary: &HashMap<u16, Rc<Character>>,
    depth: u32,
) -> Option<(f64, f64, f64, f64)> {
    if depth > 24 {
        return None;
    }
    match ch {
        Character::Shape(d) => srect_pixels(&d.bounds),
        Character::Morph(d) => srect_pixels(&d.start_bounds),
        Character::EditText(d) => srect_pixels(&d.bounds),
        Character::Text(d) => srect_pixels(&d.bounds),
        Character::Bitmap(d) => match &**d {
            crate::swf::BitmapDef::Lossless { width, height, .. } => {
                Some((0.0, 0.0, *width as f64, *height as f64))
            }
            crate::swf::BitmapDef::Jpeg { data, .. } => {
                let mut i = 2usize;
                while i + 9 < data.len() {
                    if data[i] != 0xFF {
                        i += 1;
                        continue;
                    }
                    let marker = data[i + 1];
                    if marker == 0xD8 || marker == 0xD7 || (0xD0..=0xD6).contains(&marker) {
                        i += 2;
                        continue;
                    }
                    let len = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
                    if marker == 0xC0 || marker == 0xC1 || marker == 0xC2 {
                        let h = ((data[i + 5] as u16) << 8) | data[i + 6] as u16;
                        let w = ((data[i + 7] as u16) << 8) | data[i + 8] as u16;
                        return Some((0.0, 0.0, w as f64, h as f64));
                    }
                    i += 2 + len;
                }
                None
            }
        },
        Character::Sprite(sp) => {
            let mut placed: std::collections::BTreeMap<u16, (u16, SwfAffine)> =
                std::collections::BTreeMap::new();
            for tag in sp.tags.iter() {
                match tag {
                    Tag::Place(p) => {
                        let mut matrix = p.matrix.as_ref().map(SwfAffine::from_matrix);
                        if let Some(cid) = p.character_id {
                            let old_matrix = placed.get(&p.depth).map(|(_, m)| *m);
                            let m = matrix.or(old_matrix).unwrap_or(SwfAffine::IDENTITY);
                            placed.insert(p.depth, (cid, m));
                        } else if let Some(m) = matrix.as_mut() {
                            if let Some(entry) = placed.get_mut(&p.depth) {
                                entry.1 = *m;
                            }
                        }
                    }
                    Tag::RemoveObject { depth: d } => {
                        placed.remove(d);
                    }
                    Tag::ShowFrame => break,
                    _ => {}
                }
            }
            let mut acc = None;
            for (cid, m) in placed.values() {
                let Some(child) = dictionary.get(cid) else { continue };
                let cb = character_local_bounds_pixels(child, dictionary, depth + 1);
                acc = union_bounds(acc, cb.map(|r| m.transform_rect(r)));
            }
            acc
        }
        Character::Button(b) => {
            let mut acc = None;
            for rec in b.records.iter().filter(|r| r.up) {
                let Some(child) = dictionary.get(&rec.char_id) else { continue };
                let cb = character_local_bounds_pixels(child, dictionary, depth + 1);
                let m = SwfAffine::from_matrix(&rec.matrix);
                acc = union_bounds(acc, cb.map(|r| m.transform_rect(r)));
            }
            acc
        }
        _ => None,
    }
}

/// True for the DisplayList's auto-generated `instanceN` names. These
/// are render-side only; the VM assigns its own default names.
fn is_generated_instance_name(name: &str) -> bool {
    let Some(rest) = name.strip_prefix("instance") else {
        return false;
    };
    !rest.is_empty() && rest.bytes().all(|b| b.is_ascii_digit())
}

fn collect_timeline_specs(
    display: &DisplayList,
    parent_idx: usize,
    symbols: &HashMap<u16, String>,
    dictionary: &HashMap<u16, Rc<Character>>,
) -> Vec<crate::avm2::TimelineChildSpec> {
    let walk_name = |n: &Option<String>| match n {
        Some(s) if is_generated_instance_name(s) => None,
        other => other.clone(),
    };
    let mut out = Vec::new();
    for oi in display.child_indices(parent_idx) {
        let so = &display.objects[oi];
        let Some(ch) = &so.character else {
            // Script-added display objects (addChild of `new`-created clips)
            // have no character entry but are still reconcilable placements:
            // their own timeline children are walked below.
            let m = &so.xform.mat;
            let srect = |r: &crate::geom::SRect| -> Option<(f64, f64, f64, f64)> {
                if r.xmax <= r.xmin && r.ymax <= r.ymin {
                    return None;
                }
                let x = r.xmin as f64 / 20.0;
                let y = r.ymin as f64 / 20.0;
                let w = r.xmax as f64 / 20.0 - x;
                let h = r.ymax as f64 / 20.0 - y;
                Some((x, y, w, h))
            };
            out.push(crate::avm2::TimelineChildSpec {
                so_id: oi,
                placement_uid: so.uid,
                depth: so.depth as i32,
                clip_depth: so.clip_depth as i32,
                class_name: None,
                character_id: None,
                shape_edges: std::rc::Rc::new(Vec::new()),
                kind: crate::avm2::TimelineChildKind::Sprite,
                name: walk_name(&so.name),
                visible: so.visible,
                filters: so.filters.clone(),
                mouse_enabled: true,
                was_static: false,
                initial_text: None,
                initial_html: None,
                text_format: None,
                mat_a: m.a as f32 / 65536.0,
                mat_b: m.b as f32 / 65536.0,
                mat_c: m.c as f32 / 65536.0,
                mat_d: m.d as f32 / 65536.0,
                tx: m.tx,
                ty: m.ty,
                bounds: None,
                edge_bounds: None,
                total_frames: 1,
                children: collect_timeline_specs(display, oi, symbols, dictionary),
            });
            continue;
        };
        let kind = match &**ch {
            Character::Sprite(_) => crate::avm2::TimelineChildKind::Sprite,
            Character::Shape(_) => crate::avm2::TimelineChildKind::Shape,
            Character::Morph(_) => crate::avm2::TimelineChildKind::Morph,
            Character::Bitmap(_) => crate::avm2::TimelineChildKind::Bitmap,
            Character::EditText(_) | Character::Text(_) => crate::avm2::TimelineChildKind::TextField,
            Character::Button(_) => crate::avm2::TimelineChildKind::Button,
            _ => crate::avm2::TimelineChildKind::Other,
        };
        if kind == crate::avm2::TimelineChildKind::Other {
            continue;
        }
        let char_id = dictionary
            .iter()
            .find(|(_, c)| Rc::ptr_eq(c, ch))
            .map(|(id, _)| *id);
        let class_name = char_id.and_then(|id| symbols.get(&id).cloned());
        let m = &so.xform.mat;
        let srect = |r: &crate::geom::SRect| -> Option<(f64, f64, f64, f64)> {
            if r.xmax <= r.xmin && r.ymax <= r.ymin { return None; }
            let x = r.xmin as f64 / 20.0;
            let y = r.ymin as f64 / 20.0;
            let w = r.xmax as f64 / 20.0 - x;
            let h = r.ymax as f64 / 20.0 - y;
            Some((x, y, w, h))
        };
        let bounds = match &**ch {
            Character::Shape(d) => srect(&d.bounds),
            Character::Morph(d) => srect(&d.start_bounds),
            Character::EditText(d) => srect(&d.bounds),
            Character::Text(d) => srect(&d.bounds),
            Character::Bitmap(d) => match &**d {
                crate::swf::BitmapDef::Lossless { width, height, .. } => {
                    Some((0.0, 0.0, *width as f64, *height as f64))
                }
                crate::swf::BitmapDef::Jpeg { data, .. } => {
                    // Parse JPEG SOF dimensions when available.
                    let dims = (|| -> Option<(u16, u16)> {
                        let mut i = 2usize;
                        while i + 9 < data.len() {
                            if data[i] != 0xFF { i += 1; continue; }
                            let marker = data[i + 1];
                            if marker == 0xD8 || marker == 0xD7 || (0xD0..=0xD6).contains(&marker) { i += 2; continue; }
                            let len = ((data[i + 2] as usize) << 8) | data[i + 3] as usize;
                            if marker == 0xC0 || marker == 0xC1 || marker == 0xC2 {
                                let h = ((data[i + 5] as u16) << 8) | data[i + 6] as u16;
                                let w = ((data[i + 7] as u16) << 8) | data[i + 8] as u16;
                                return Some((w, h));
                            }
                            i += 2 + len;
                        }
                        None
                    })();
                    dims.map(|(w, h)| (0.0, 0.0, w as f64, h as f64))
                }
            },
            Character::Button(d) => character_local_bounds_pixels(&Character::Button(d.clone()), dictionary, 0),
            _ => None,
        };
        let edge_bounds = match &**ch {
            Character::Shape(d) => srect(&d.edge_bounds),
            Character::Morph(d) => srect(&d.start_edge_bounds),
            _ => bounds,
        };
        let total_frames = match &**ch {
            Character::Sprite(sp) => sp.frame_count as i32,
            _ => 1,
        };
        let mouse_enabled = match &**ch {
            Character::EditText(text) => !text.no_select,
            _ => true,
        };
        let was_static = match &**ch {
            Character::EditText(text) => text.was_static,
            _ => false,
        };
        let initial_text = match &**ch {
            Character::EditText(text) => Some(swf_edit_text_plain_text(text)),
            _ => None,
        };
        let initial_html = match &**ch {
            Character::EditText(text) if text.html => Some(text.initial_text.clone()),
            _ => None,
        };
        let text_format = match &**ch {
            Character::EditText(text) => Some(timeline_text_format(text, dictionary)),
            _ => None,
        };
        out.push(crate::avm2::TimelineChildSpec {
            so_id: oi,
            placement_uid: so.uid,
            depth: so.depth as i32,
            clip_depth: so.clip_depth as i32,
            class_name,
            character_id: char_id,
            shape_edges: shape_fill_edges(ch),
            kind,
            name: walk_name(&so.name),
            visible: so.visible,
            filters: so.filters.clone(),
            mouse_enabled,
            was_static,
            initial_text,
            initial_html,
            text_format,
            mat_a: m.a as f32 / 65536.0,
            mat_b: m.b as f32 / 65536.0,
            mat_c: m.c as f32 / 65536.0,
            mat_d: m.d as f32 / 65536.0,
            tx: m.tx,
            ty: m.ty,
            bounds,
            edge_bounds,
            total_frames,
            children: collect_timeline_specs(display, oi, symbols, dictionary),
        });
    }
    out
}

/// Build per-frame placement templates for every Sprite character in the
/// SWF dictionary, plus a map of SymbolClass names to character ids. These
/// let the VM run timelines of MovieClips constructed from ActionScript.
fn build_symbol_timelines(
    tags: &[Tag],
    dictionary: &HashMap<u16, Rc<Character>>,
) -> (
    HashMap<u16, Rc<crate::avm2::SymbolTimelineDef>>,
    HashMap<String, u16>,
) {
    const VM_SO_BASE: usize = 1 << 30;
    let symbols = symbol_class_map(tags);
    let mut symbols_by_name: HashMap<String, u16> = HashMap::new();
    for (id, name) in &symbols {
        symbols_by_name.entry(name.clone()).or_insert(*id);
        if let Some(p) = name.rfind('.') {
            symbols_by_name.entry(name[p + 1..].to_string()).or_insert(*id);
        }
    }
    let srect = |r: &crate::geom::SRect| -> Option<(f64, f64, f64, f64)> {
        if r.xmax <= r.xmin && r.ymax <= r.ymin {
            return None;
        }
        let x = r.xmin as f64 / 20.0;
        let y = r.ymin as f64 / 20.0;
        Some((x, y, r.xmax as f64 / 20.0 - x, r.ymax as f64 / 20.0 - y))
    };
    #[derive(Clone)]
    struct Placed {
        so_id: usize,
        uid: u64,
        char_id: Option<u16>,
        name: Option<String>,
        matrix: crate::geom::Matrix,
        visible: bool,
        clip_depth: u16,
        filters: Vec<crate::swf::Filter>,
    }
    let mut next_id = VM_SO_BASE;
    let mut timelines: HashMap<u16, Rc<crate::avm2::SymbolTimelineDef>> = HashMap::new();
    let mut class_ids: HashMap<String, u16> = HashMap::new();
    // Keep every SymbolClass binding, including bindings whose character is
    // absent from the dictionary. Allocators need to see those bindings to
    // reject invalid data instead of silently constructing an empty object.
    for (char_id, name) in &symbols {
        class_ids.entry(name.clone()).or_insert(*char_id);
        for separator in [".", "::"] {
            if let Some(pos) = name.rfind(separator) {
                let local = &name[pos + separator.len()..];
                class_ids.entry(local.to_string()).or_insert(*char_id);
            }
        }
    }
    let mut sprite_ids: Vec<u16> = dictionary
        .iter()
        .filter(|(_, c)| matches!(&***c, Character::Sprite(_)))
        .map(|(id, _)| *id)
        .collect();
    sprite_ids.sort_unstable();
    for (char_id, name) in &symbols {
        if matches!(dictionary.get(char_id).map(|c| &**c), Some(Character::Bitmap(_))) {
            class_ids.entry(name.clone()).or_insert(*char_id);
            if let Some(p) = name.rfind('.') {
                class_ids.entry(name[p + 1..].to_string()).or_insert(*char_id);
            }
        }
    }
    for tag in tags {
        if let Tag::BinaryData { id, .. } = tag {
            if let Some(name) = symbols.get(id) {
                class_ids.entry(name.clone()).or_insert(*id);
                if let Some(p) = name.rfind('.') {
                    class_ids.entry(name[p + 1..].to_string()).or_insert(*id);
                }
            }
        }
    }
    for char_id in sprite_ids {
        let Some(ch) = dictionary.get(&char_id) else { continue };
        let Character::Sprite(spr) = &**ch else { continue };
        let symbol_name = symbols.get(&char_id).cloned();
        if let Some(name) = &symbol_name {
            class_ids.entry(name.clone()).or_insert(char_id);
            if let Some(p) = name.rfind('.') {
                class_ids.entry(name[p + 1..].to_string()).or_insert(char_id);
            }
        }
        let mut state: std::collections::BTreeMap<u16, Placed> =
            std::collections::BTreeMap::new();
        let mut frames: Vec<Vec<crate::avm2::TimelineChildSpec>> = Vec::new();
        let mut labels: Vec<(i32, String)> = Vec::new();
        // DefineSceneAndFrameLabelData supersedes plain FrameLabel tags for
        // scene/label metadata, but only when scenes exist: with an empty
        // scene list FrameLabel tags still name frames (Ruffle `frame_label`).
        // Scene starts and label frames are 0-based here.
        let mut scenes: Vec<(i32, String)> = Vec::new();
        for tag in spr.tags.iter() {
            match tag {
                Tag::SceneAndFrameLabelData {
                    scenes: s,
                    frame_labels: l,
                } => {
                    scenes = s.iter().map(|(f, n)| (*f as i32, n.clone())).collect();
                    labels = l.iter().map(|(f, n)| (*f as i32, n.clone())).collect();
                }
                _ => {}
            }
        }
        let make_specs = |state: &std::collections::BTreeMap<u16, Placed>,
                          next_id: &mut usize,
                          dictionary: &HashMap<u16, Rc<Character>>,
                          symbols: &HashMap<u16, String>,
                          symbols_by_name: &HashMap<String, u16>|
         -> Vec<crate::avm2::TimelineChildSpec> {
            let mut out = Vec::new();
            for (&depth, p) in state.iter() {
                let ch = p
                    .char_id
                    .and_then(|cid| dictionary.get(&cid))
                    .cloned();
                let (kind, bounds, edge_bounds, total_frames) = match ch.as_deref() {
                    Some(Character::Sprite(sp)) => (
                        crate::avm2::TimelineChildKind::Sprite,
                        None,
                        None,
                        sp.frame_count as i32,
                    ),
                    Some(Character::Shape(d)) => (
                        crate::avm2::TimelineChildKind::Shape,
                        srect(&d.bounds),
                        srect(&d.edge_bounds),
                        1,
                    ),
                    Some(Character::Morph(d)) => (
                        crate::avm2::TimelineChildKind::Morph,
                        srect(&d.start_bounds),
                        srect(&d.start_edge_bounds),
                        1,
                    ),
                    Some(Character::Bitmap(d)) => {
                        let b = match &**d {
                            crate::swf::BitmapDef::Lossless { width, height, .. } => {
                                Some((0.0, 0.0, *width as f64, *height as f64))
                            }
                            crate::swf::BitmapDef::Jpeg { .. } => None,
                        };
                        (crate::avm2::TimelineChildKind::Bitmap, b, b, 1)
                    }
                    Some(Character::EditText(d)) => (
                        crate::avm2::TimelineChildKind::TextField,
                        srect(&d.bounds),
                        srect(&d.bounds),
                        1,
                    ),
                    Some(Character::Text(d)) => (
                        crate::avm2::TimelineChildKind::TextField,
                        srect(&d.bounds),
                        srect(&d.bounds),
                        1,
                    ),
                    Some(Character::Button(d)) => {
                        let b = character_local_bounds_pixels(
                            &Character::Button(d.clone()),
                            dictionary,
                            0,
                        );
                        (crate::avm2::TimelineChildKind::Button, b, b, 1)
                    }
                    _ => (crate::avm2::TimelineChildKind::Other, None, None, 1),
                };
                let class_name = p.char_id.and_then(|cid| symbols.get(&cid).cloned());
                let m = &p.matrix;
                let shape_edges = match ch.as_deref() {
                    Some(c) => shape_fill_edges(c),
                    None => Rc::new(Vec::new()),
                };
                let mouse_enabled = match ch.as_deref() {
                    Some(Character::EditText(text)) => !text.no_select,
                    _ => true,
                };
                let was_static = match ch.as_deref() {
                    Some(Character::EditText(text)) => text.was_static,
                    _ => false,
                };
                let initial_text = match ch.as_deref() {
                    Some(Character::EditText(text)) => Some(swf_edit_text_plain_text(text)),
                    _ => None,
                };
                let initial_html = match ch.as_deref() {
                    Some(Character::EditText(text)) if text.html => Some(text.initial_text.clone()),
                    _ => None,
                };
                let text_format = match ch.as_deref() {
                    Some(Character::EditText(text)) => Some(timeline_text_format(text, dictionary)),
                    _ => None,
                };
                out.push(crate::avm2::TimelineChildSpec {
                    so_id: p.so_id,
                    placement_uid: p.uid,
                    depth: depth as i32,
                    clip_depth: p.clip_depth as i32,
                    class_name,
                    character_id: p.char_id,
                    shape_edges,
                    kind,
                    name: p.name.clone(),
                    visible: p.visible,
                    filters: p.filters.clone(),
                    mouse_enabled,
                    was_static,
                    initial_text,
                    initial_html,
                    text_format,
                    mat_a: m.a as f32 / 65536.0,
                    mat_b: m.b as f32 / 65536.0,
                    mat_c: m.c as f32 / 65536.0,
                    mat_d: m.d as f32 / 65536.0,
                    tx: m.tx,
                    ty: m.ty,
                    bounds,
                    edge_bounds,
                    total_frames,
                    children: Vec::new(),
                });
            }
            let _ = (next_id, dictionary, symbols, symbols_by_name);
            out
        };
        for tag in spr.tags.iter() {
            match tag {
                Tag::Place(pt) => {
                    use crate::swf::*;
                    let is_move = pt.flags & PLACE_MOVE != 0;
                    let resolved_char: Option<u16> = if pt.flags & PLACE_CHARACTER != 0 {
                        pt.character_id.or_else(|| {
                            pt.class_name
                                .as_ref()
                                .and_then(|n| symbols_by_name.get(n).copied())
                        })
                    } else {
                        None
                    };
                    if is_move {
                        if let Some(existing) = state.get_mut(&pt.depth) {
                            if let Some(cid) = resolved_char {
                                if existing.char_id != Some(cid) {
                                    let fresh = (next_id as u64) | (1u64 << 62);
                                    next_id += 1;
                                    existing.uid = fresh;
                                }
                                existing.char_id = Some(cid);
                            }
                            if let Some(n) = &pt.name {
                                existing.name = Some(n.clone());
                            }
                            if let Some(m) = pt.matrix {
                                existing.matrix = m;
                            }
                            if let Some(v) = pt.visible {
                                existing.visible = v;
                            }
                            if let Some(f) = &pt.filters {
                                existing.filters = f.clone();
                            }
                            if let Some(clip_depth) = pt.clip_depth {
                                existing.clip_depth = clip_depth;
                            }
                        } else {
                            let id = next_id;
                            next_id += 1;
                            state.insert(
                                pt.depth,
                                Placed {
                                    so_id: id,
                                    uid: (id as u64) | (1u64 << 62),
                                    char_id: resolved_char,
                                    name: pt.name.clone(),
                                    matrix: pt.matrix.unwrap_or(crate::geom::Matrix::identity()),
                                    visible: pt.visible.unwrap_or(true),
                                    clip_depth: pt.clip_depth.unwrap_or(0),
                                    filters: pt.filters.clone().unwrap_or_default(),
                                },
                            );
                        }
                    } else {
                        let id = next_id;
                        next_id += 1;
                        state.insert(
                            pt.depth,
                            Placed {
                                so_id: id,
                                uid: (id as u64) | (1u64 << 62),
                                char_id: resolved_char,
                                name: pt.name.clone(),
                                matrix: pt.matrix.unwrap_or(crate::geom::Matrix::identity()),
                                visible: pt.visible.unwrap_or(true),
                                clip_depth: pt.clip_depth.unwrap_or(0),
                                filters: pt.filters.clone().unwrap_or_default(),
                            },
                        );
                    }
                }
                Tag::RemoveObject { depth } => {
                    state.remove(depth);
                }
                Tag::FrameLabel(label) => {
                    if scenes.is_empty() {
                        labels.push((frames.len() as i32, label.clone()));
                    }
                }
                Tag::ShowFrame => {
                    let specs = make_specs(
                        &state,
                        &mut next_id,
                        dictionary,
                        &symbols,
                        &symbols_by_name,
                    );
                    frames.push(specs);
                }
                _ => {}
            }
        }
        // Zero-frame symbols stay empty (their totalFrames is 0); only
        // timelines with at least one frame get a synthetic spec frame.
        if frames.is_empty() && spr.frame_count > 0 {
            frames.push(make_specs(
                &state,
                &mut next_id,
                dictionary,
                &symbols,
                &symbols_by_name,
            ));
        }
        let want = spr.frame_count as usize;
        while frames.len() < want {
            let last = make_specs(
                &state,
                &mut next_id,
                dictionary,
                &symbols,
                &symbols_by_name,
            );
            frames.push(last);
        }
        timelines.insert(
            char_id,
            Rc::new(crate::avm2::SymbolTimelineDef {
                frames,
                labels,
                scenes,
            }),
        );
    }
    (timelines, class_ids)
}

fn symbol_class_map(tags: &[Tag]) -> HashMap<u16, String> {
    let mut symbols = HashMap::new();
    for tag in tags {
        if let Tag::SymbolClass(classes) = tag {
            for (id, n) in classes {
                if !n.is_empty() {
                    symbols.entry(*id).or_insert_with(|| n.clone());
                }
            }
        }
    }
    symbols
}

/// Snapshot the root timeline's current placed children as AVM2 specs.
/// Resolve a MovieClip gotoAndStop/gotoAndPlay frame argument (1-based frame
/// number or frame label) to a 0-based frame index on the given thread.
fn resolve_goto_frame(
    display: &DisplayList,
    tid: usize,
    arg: &crate::avm2::Value,
    scene_arg: Option<&crate::avm2::Value>,
) -> i32 {
    use crate::avm2::Value;
    let Some(t) = display.threads.get(tid).and_then(|x| x.as_ref()) else {
        return 0;
    };
    let total = t.num_frames.max(1) as i32;
    // DefineSceneAndFrameLabelData carries scenes and labels with 0-based
    // frame numbers. Plain FrameLabel tags are ignored only when a scene list
    // exists (Ruffle `frame_label`); their labels name the frame being built
    // when the tag is reached (1-based frame = frames seen + 1).
    let mut scenes: Vec<(i32, String)> = Vec::new();
    let mut labels: Vec<(i32, String)> = Vec::new();
    for tag in t.tags.iter() {
        match tag {
            Tag::SceneAndFrameLabelData {
                scenes: s,
                frame_labels: l,
            } => {
                scenes = s.iter().map(|(f, n)| (*f as i32, n.clone())).collect();
                // Label frames map to 1-based goto targets (Ruffle stores
                // frame_num + 1).
                labels = l.iter().map(|(f, n)| (*f as i32 + 1, n.clone())).collect();
            }
            _ => {}
        }
    }
    if scenes.is_empty() {
        let mut frame = 0i32;
        for tag in t.tags.iter() {
            match tag {
                Tag::FrameLabel(l) => labels.push((frame + 1, l.clone())),
                Tag::ShowFrame => frame += 1,
                _ => {}
            }
        }
    }
    scenes.sort_by_key(|(f, _)| *f);
    // Scene offset: the named scene's start, or the current scene's start
    // when no scene is given (Ruffle `goto_frame`).
    let cur = t.cur_frame.max(0) as i32;
    let scene_start = match scene_arg {
        Some(v) => {
            let name = match v {
                Value::String(s) => s.to_string(),
                _ => String::new(),
            };
            scenes.iter().find(|(_, n)| *n == name).map(|(f, _)| *f)
        }
        None => scenes
            .iter()
            .filter(|(f, _)| *f <= cur)
            .map(|(f, _)| *f)
            .next_back(),
    }
    .unwrap_or(0);
    let requested: i32 = match arg {
        Value::Number(n) if n.fract() == 0.0 && n.abs() < 2147483648.0 => {
            (*n as i32).saturating_add(scene_start)
        }
        other => {
            let s = match other {
                Value::String(s) => s.to_string(),
                Value::Number(n) => format!("{n}"),
                Value::Bool(b) => b.to_string(),
                _ => String::new(),
            };
            let strict_int = {
                let t = s.trim();
                let t = t
                    .strip_prefix('-')
                    .or_else(|| t.strip_prefix('+'))
                    .unwrap_or(t);
                !t.is_empty() && t.bytes().all(|b| b.is_ascii_digit())
            };
            if strict_int {
                s.trim()
                    .parse::<i32>()
                    .unwrap_or(1)
                    .saturating_add(scene_start)
            } else {
                // Frame label: first occurrence wins; the label's own frame
                // number is used as-is (labels map to 1-based frames).
                match labels.iter().find(|(_, n)| *n == s) {
                    Some((f, _)) => *f,
                    None => 0,
                }
            }
        }
    };
    requested
        .saturating_sub(1)
        .max(0)
        .min(total.saturating_sub(1))
}

fn root_timeline_specs(display: &DisplayList, root_tid: usize, tags: &[Tag], dictionary: &HashMap<u16, Rc<Character>>) -> Vec<crate::avm2::TimelineChildSpec> {
    let symbols = symbol_class_map(tags);
    display
        .threads
        .get(root_tid)
        .and_then(|t| t.as_ref())
        .and_then(|t| t.root_object)
        .map(|root_so| collect_timeline_specs(display, root_so, &symbols, dictionary))
        .unwrap_or_default()
}

fn run_avm2_tags(
    vm: &mut Avm2,
    tags: &[Tag],
    dictionary: &std::collections::HashMap<u16, Rc<crate::swf::Character>>,
    jpeg_tables: &[u8],
    display: &DisplayList,
    root_tid: usize,
    logs: &mut Vec<String>,
    error: &mut Option<String>,
) {
    vm.register_font_metrics(dictionary);
    // Keep parsed ABCs until after all DoABC tags run so the SymbolClass
    // document class can be constructed with its defining ABC still alive
    // (cross-ABC class references need every script installed first).
    let mut parsed: Vec<(String, Rc<AbcFile>)> = Vec::new();
    // Root scene/label metadata: DefineSceneAndFrameLabelData supersedes
    // plain FrameLabel tags (0-based scene starts and label frames).
    {
        let mut scenes: Vec<(i32, String)> = Vec::new();
        let mut labels: Vec<(i32, String)> = Vec::new();
        let mut frame = 0i32;
        for tag in tags {
            match tag {
                Tag::SceneAndFrameLabelData {
                    scenes: s,
                    frame_labels: l,
                } => {
                    scenes = s.iter().map(|(f, n)| (*f as i32, n.clone())).collect();
                    labels = l.iter().map(|(f, n)| (*f as i32, n.clone())).collect();
                }
                Tag::FrameLabel(l) if scenes.is_empty() => {
                    labels.push((frame, l.clone()));
                }
                Tag::ShowFrame => frame += 1,
                _ => {}
            }
        }
        vm.set_root_timeline_meta(scenes, labels);
    }
    let mut tag_frame = 0i32;
    for tag in tags {
        if matches!(tag, Tag::ShowFrame) {
            tag_frame += 1;
            continue;
        }
        let Tag::DoAbc { name, data, flags } = tag else { continue };
        let label = if name.is_empty() { "<unnamed>" } else { name.as_str() };
        // DoABC2 flag bit 0 marks lazy initialization: no eager final script.
        let lazy = (flags & 1) != 0;
        match AbcFile::parse_lossy(data) {
            Ok(abc) => {
                let stored = match vm.load_abc_for_frame(&abc, tag_frame, lazy) {
                    Ok(Some(stored)) => stored,
                    Ok(None) => Rc::new(abc),
                    Err(e) => {
                        if error.is_none() {
                            *error = Some(format!("AVM2 {label}: {e:?}"));
                        }
                        Rc::new(abc.clone())
                    }
                };
                logs.extend(vm.take_trace());
                parsed.push((label.to_string(), stored));
            }
            Err(e) => {
                if error.is_none() {
                    *error = Some(format!("ABC {label}: {e:?}"));
                }
                logs.extend(vm.take_trace());
            }
        }
    }
    // Flash loads every DoABC before running any eager final-script
    // initializer, so cross-ABC embedded asset classes are already present
    // when the document class's static initializer resolves them.
    if let Err(e) = vm.run_pending_eager_scripts() {
        if error.is_none() {
            *error = Some(format!("AVM2 <eager>: {e:?}"));
        }
        logs.extend(vm.take_trace());
        if let Some(t) = vm.format_uncaught_error(&e) {
            logs.push(t);
        }
    }
    logs.extend(vm.take_trace());

    let (symbol_timelines, class_symbol_ids) = build_symbol_timelines(tags, dictionary);
    // The root timeline gets the same per-frame spec templates as symbol
    // timelines so gotos on the root can run their nested frame inside the
    // VM. A reserved character id keeps it out of the symbol dictionary.
    {
        const ROOT_DEF_ID: u16 = 0xFFFF;
        let root_frame_count = tags
            .iter()
            .filter(|t| matches!(t, Tag::ShowFrame))
            .count() as u16;
        let mut root_dict = dictionary.clone();
        root_dict.insert(
            ROOT_DEF_ID,
            Rc::new(crate::swf::Character::Sprite(Rc::new(
                crate::swf::SpriteDef {
                    id: ROOT_DEF_ID,
                    frame_count: root_frame_count,
                    tags: tags.to_vec(),
                },
            ))),
        );
        let (root_defs, _) = build_symbol_timelines(tags, &root_dict);
        if let Some(def) = root_defs.get(&ROOT_DEF_ID) {
            vm.set_root_timeline_def(Rc::clone(def));
        }
    }
    vm.register_symbol_timelines(symbol_timelines, class_symbol_ids);
    // SymbolClass tags that appear after a ShowFrame link classes used on
    // later frames; Flash triggers their class lookup/initializer when that
    // frame executes, not at load time.
    {
        let mut frame = 0i32;
        for tag in tags {
            match tag {
                Tag::ShowFrame => frame += 1,
                Tag::SymbolClass(classes) => {
                    for (_, n) in classes {
                        if !n.is_empty() {
                            vm.register_frame_symbol_class(frame, n);
                        }
                    }
                }
                _ => {}
            }
        }
    }
    // Decode embedded bitmap characters so `new <LinkedClass>()`,
    // `new Bitmap(linkedData)`, and timeline Bitmaps can expose their pixels.
    let mut bitmap_assets = std::collections::HashMap::new();
    for (id, ch) in dictionary {
        if let crate::swf::Character::Bitmap(def) = &**ch {
            match crate::bitmap::decode_bitmap(def, jpeg_tables) {
                Ok(decoded) => {
                    bitmap_assets.insert(*id, decoded);
                }
                Err(e) => {
                    if std::env::var("TMP_BM").is_ok() {
                        eprintln!("TMP_BM decode fail id={id}: {e}");
                    }
                }
            }
        }
    }
    vm.register_bitmap_assets(bitmap_assets);
    let mut bytearray_assets = std::collections::HashMap::new();
    for tag in tags {
        if let Tag::BinaryData { id, data } = tag {
            bytearray_assets.insert(*id, Rc::clone(data));
        }
    }
    vm.register_bytearray_assets(bytearray_assets);
    // Mirror PlaceObject3 filter lists into the AVM2 display tree so
    // `DisplayObject.filters` exposes them before script code runs (the
    // document-class constructor may read them).
    let mut placement_filters = std::collections::HashMap::new();
    for (i, o) in display.objects.iter().enumerate() {
        if !o.filters.is_empty() {
            placement_filters.insert(i, o.filters.clone());
        }
    }
    vm.register_placement_filters(placement_filters);
    // Tag 76 SymbolClass: an entry with character id 0, or (matching Flash's
    // playerglobal preload quirk) the first entry whose character id is not
    // defined in the SWF dictionary, becomes the root timeline's document
    // class. Flash instantiates it once after scripts initialize frame 0;
    // constructors commonly contain trace() output and UI setup.
    let doc_name = {
        let mut entries: Vec<(u16, &str)> = Vec::new();
        for tag in tags {
            if let Tag::SymbolClass(classes) = tag {
                for (id, n) in classes {
                    if !n.is_empty() {
                        entries.push((*id, n.as_str()));
                    }
                }
            }
        }
        // character id 0 is always the document class when present, even when
        // exported/embedded asset entries appear before it in SymbolClass.
        entries
            .iter()
            .find(|(id, _)| *id == 0)
            .or_else(|| {
                entries.iter().find(|(id, _)| {
                    !dictionary.contains_key(id)
                        && !tags
                            .iter()
                            .any(|t| matches!(t, Tag::BinaryData { id: bid, .. } if *bid == *id))
                })
            })
            .map(|(_, n)| n.to_string())
    };
    let root_frames = display
        .threads
        .get(root_tid)
        .and_then(|t| t.as_ref())
        .map(|t| t.num_frames as i32)
        .unwrap_or(1);
    vm.set_root_total_frames(root_frames);
    let mut not_sprite_line: Option<String> = None;
    if let Some(doc_name) = doc_name {
        let timeline = root_timeline_specs(display, root_tid, tags, dictionary);
        for (label, abc) in &parsed {
            match vm.instantiate_root_with_timeline(abc, &doc_name, &timeline) {
                Ok(crate::avm2::RootInstantiation::Instantiated) => break,
                Ok(crate::avm2::RootInstantiation::NotFound) => continue,
                Ok(crate::avm2::RootInstantiation::NotSprite(line)) => {
                    not_sprite_line = Some(line);
                    break;
                }
                Err(e) => {
                    let formatted = vm.format_uncaught_error(&e);
                    // A script exception is reported to the trace, not as a
                    // host/loader failure.  Internal VM errors still use the
                    // diagnostic avm2_error channel.
                    if formatted.is_none() && error.is_none() {
                        *error = Some(format!("AVM2 {label}: {e:?}"));
                    }
                    logs.extend(vm.take_trace());
                    if let Some(t) = formatted {
                        logs.push(t);
                    }
                    break;
                }
            }
        }
        logs.extend(vm.take_trace());
        if let Some(line) = not_sprite_line {
            logs.push(line);
        }
    } else if !parsed.is_empty() {
        // A SWF may link a SymbolClass to a character placed on its root
        // timeline without declaring a separate document class (id 0).
        // Instantiate a generic root so those timeline children and their
        // constructors are not skipped.
        let timeline = root_timeline_specs(display, root_tid, tags, dictionary);
        if let Err(e) = vm.instantiate_root_without_document_class(&parsed[0].1, &timeline) {
            if error.is_none() {
                *error = Some(format!("AVM2 <root>: {e:?}"));
            }
            logs.extend(vm.take_trace());
            if let Some(t) = vm.format_uncaught_error(&e) {
                logs.push(t);
            }
        }
        logs.extend(vm.take_trace());
    }
}

include!("player_loader.rs");

impl Player {
    pub fn load(data: &[u8], width: usize, height: usize, antialias: bool, scale_mode: u8) -> Result<Self, String> {
        Self::load_with_base(data, width, height, antialias, scale_mode, None)
    }

    pub fn load_with_base(
        data: &[u8],
        width: usize,
        height: usize,
        antialias: bool,
        scale_mode: u8,
        base_dir: Option<String>,
    ) -> Result<Self, String> {
        Self::load_with_base_and_scale(
            data,
            width,
            height,
            antialias,
            scale_mode,
            base_dir,
            1.0,
        )
    }

    /// Load with an explicit viewport scale factor. Input coordinates are
    /// viewport pixels; AVM2 stage coordinates are viewport pixels divided by
    /// this factor.
    pub fn load_with_viewport(
        data: &[u8],
        width: usize,
        height: usize,
        antialias: bool,
        scale_mode: u8,
        base_dir: Option<String>,
        contents_scale_factor: f64,
    ) -> Result<Self, String> {
        Self::load_with_base_and_scale(
            data,
            width,
            height,
            antialias,
            scale_mode,
            base_dir,
            contents_scale_factor,
        )
    }

    fn load_with_base_and_scale(
        data: &[u8],
        width: usize,
        height: usize,
        antialias: bool,
        scale_mode: u8,
        base_dir: Option<String>,
        contents_scale_factor: f64,
    ) -> Result<Self, String> {
        let swf = parse_swf(data)?;
        let w = width.max(1);
        let h = height.max(1);
        let fps = swf.frame_rate as f32 / 256.0;
        let fps = if fps <= 0.0 { 12.0 } else { fps };
        let frame_delay_ms = 1000.0 / (fps as f64 * 1.1);
        let frame = swf.frame_size;
        let bg = swf.background;
        let tags = Rc::new(swf.tags.clone());
        let num_frames = swf.frame_count.max(1);
        let mut display = DisplayList::new(swf.dictionary.clone(), swf.jpeg_tables.clone(), frame, bg, w, h);
        display.antialias = antialias;
        display.scale_mode = scale_mode;
        display.compute_camera();
        let root_tid = display.create_root_thread(tags, num_frames);
        let mut raster = Raster::new(w, h, antialias);
        display.draw_frame(root_tid, 0, true);
        // AS3 movies initialize AVM2 scripts (cross-ABC order preserved) and
        // leave AVM1 idle.
        let mut avm = AvmState::new();
        avm.swf_version = swf.version;
        avm.bytes_total = data.len();
        let mut avm2 = None;
        let mut avm2_error = None;
        if is_as3_swf(&swf) {
            // Root looping is driven by the SWF's End tag (Ruffle
            // `determine_next_frame`: has_end_tag => NextFrame::First),
            // including AVM2 roots — do not disable it here.
            let mut vm = Avm2::new();
            vm.set_swf_version(swf.version);
            vm.set_stage_size(
                (swf.frame_size.xmax - swf.frame_size.xmin) as f64 / 20.0,
                (swf.frame_size.ymax - swf.frame_size.ymin) as f64 / 20.0,
            );
            vm.set_stage_scale_mode(scale_mode);
            vm.set_contents_scale_factor(contents_scale_factor);
            vm.set_stage_frame_rate(swf.frame_rate as f64 / 256.0);
            vm.set_loader_base_dir(base_dir.clone());
            vm.set_root_loader_bytes(data.to_vec());
            let mut logs = Vec::new();
            run_avm2_tags(&mut vm, &swf.tags, &swf.dictionary, &swf.jpeg_tables, &display, root_tid, &mut logs, &mut avm2_error);
            // Ruffle's test runner runs `num_ticks` timer updates after the
            // initial preload/construction; our load covers that first frame,
            // so its virtual time elapses here.
            if let Err(e) = vm.tick_timers(1000.0 / f64::from(fps)) {
                if avm2_error.is_none() {
                    avm2_error = Some(format!("AVM2 timer: {e:?}"));
                }
            }
            avm.logs = logs;
            avm2 = Some(vm);
        }
        let mut p = Self {
            swf,
            swf_bytes_len: data.len(),
            raw_swf: data.to_vec(),
            display,
            raster,
            avm,
            avm2,
            avm2_error,
            frame_rate: fps,
            frame_delay_ms,
            num_frames,
            root_tid,
            playing: true,
            auto_advance: true,
            next_frame_time: 0.0,
            now_ms: 0.0,
            started_ms: 0.0,
            mouse: None,
            mouse_down: false,
            rgba: Vec::new(),
            log_cursor: 0,
            error: None,
            dirty_px: Vec::new(),
            dirty_raw: Vec::new(),
            next_blink_ms: 0.0,
            sound_cache: HashMap::new(),
            gpu: gpu_enabled(),
            gpu_scene: crate::gpu::GpuScene::new(),
            base_dir,
            clipboard_text: String::new(),
        };
        p.sync_avm2_frame_info();
        p.process_actions();
        p.flush_avm2_timeline_cmds();
        p.process_pending_loaders(true);
        p.flush_avm2_timeline_cmds();
        if let Some(vm) = p.avm2.as_mut() {
            if let Err(e) = vm.process_pending_url_loads() {
                if p.avm2_error.is_none() {
                    p.avm2_error = Some(format!("AVM2 URLLoader: {e:?}"));
                }
            }
        }
        if let Some(vm) = p.avm2.as_mut() {
            if let Err(e) = vm.process_local_connection_events() {
                if p.avm2_error.is_none() {
                    p.avm2_error = Some(format!("AVM2 LocalConnection: {e:?}"));
                }
            }
        }
        p.flush_avm2_timeline_cmds();
        p.render();
        Ok(p)
    }

    /// Apply MovieClip stop()/play()/stopAllMovieClips() requests queued by
    /// AVM2 scripts to the DisplayList timeline threads.
    fn flush_avm2_timeline_cmds(&mut self) {
        // Push DisplayObject.filters assignments down to the display layer
        // so the render path (SObject.filters -> filter_engine) sees them.
        let filter_updates = match self.avm2.as_mut() {
            Some(vm) => vm.take_filter_updates(),
            None => Vec::new(),
        };
        for (so, filters) in filter_updates {
            if let Some(o) = self.display.objects.get_mut(so) {
                o.filters = filters;
            }
        }
        loop {
        let cmds = match self.avm2.as_mut() {
            Some(vm) => std::mem::take(&mut vm.timeline_cmds),
            None => return,
        };
        if cmds.is_empty() {
            break;
        }
        let root_obj = self.avm2.as_ref().and_then(|vm| vm.root_object());
        let root_so = self
            .display
            .threads
            .get(self.root_tid)
            .and_then(|t| t.as_ref())
            .and_then(|t| t.root_object);
        let mut needs_frame_sync = false;
        for cmd in cmds {
            match cmd {
                crate::avm2::TimelineCmd::StopAll(receiver) => {
                    // Flash's stopAllMovieClips stops the receiver's playhead
                    // and every descendant MovieClip recursively (Ruffle
                    // `stop_recursive` stops the container itself first).
                    let recv_so = if Some(receiver) == root_obj {
                        root_so
                    } else {
                        self.avm2.as_ref().and_then(|vm| vm.timeline_so_id(receiver))
                    };
                    let mut stack: Vec<usize> = Vec::new();
                    if let Some(so) = recv_so {
                        stack.push(so);
                    }
                    let mut stopped = Vec::new();
                    while let Some(so) = stack.pop() {
                        if let Some(tid) = self.display.objects.get(so).and_then(|o| o.thread) {
                            if let Some(t) = self.display.threads.get_mut(tid).and_then(|x| x.as_mut()) {
                                t.playing = false;
                            }
                        }
                        if let Some(obj) = self.avm2.as_ref().and_then(|vm| vm.timeline_obj_for_so(so)) {
                            stopped.push(obj);
                        }
                        stack.extend(self.display.child_indices(so));
                    }
                    if let Some(vm) = self.avm2.as_mut() {
                        for obj in stopped {
                            vm.set_timeline_playing(obj, false);
                        }
                    }
                }
                crate::avm2::TimelineCmd::SetPlaying(obj, playing) => {
                    let so = self.avm2.as_ref().and_then(|vm| vm.timeline_so_id(obj));
                    let is_root = Some(obj) == root_obj || (so.is_some() && so == root_so);
                    if is_root {
                        if let Some(t) = self.display.threads[self.root_tid].as_mut() {
                            t.playing = playing;
                        }
                    } else if let Some(so) = so {
                        let tid = self.display.objects.get(so).and_then(|o| o.thread);
                        if let Some(tid) = tid {
                            if let Some(t) = self.display.threads.get_mut(tid).and_then(|x| x.as_mut()) {
                                t.playing = playing;
                            }
                        }
                    }
                }
                crate::avm2::TimelineCmd::Goto(obj, frame_arg, scene_arg, play) => {
                    let is_root = Some(obj) == root_obj;
                    let so = if is_root {
                        root_so
                    } else {
                        self.avm2.as_ref().and_then(|vm| vm.timeline_so_id(obj))
                    };
                    let tid = if is_root {
                        Some(self.root_tid)
                    } else {
                        so.and_then(|s| self.display.objects.get(s).and_then(|o| o.thread))
                    };
                    let Some(tid) = tid else { continue };
                    let frame =
                        resolve_goto_frame(&self.display, tid, &frame_arg, scene_arg.as_ref());
                    let (cur, total) = self
                        .display
                        .threads
                        .get(tid)
                        .and_then(|x| x.as_ref())
                        .map(|t| (t.cur_frame, t.num_frames.max(1) as i32))
                        .unwrap_or((-1, 1));
                    let frame = frame.max(0).min(total.saturating_sub(1));
                    if let Some(t) = self.display.threads.get_mut(tid).and_then(|x| x.as_mut()) {
                        t.playing = play;
                    }
                    if let Some(vm) = self.avm2.as_mut() {
                        vm.set_timeline_playing(obj, play);
                    }
                    // In SWFv9 a queued goto to the current frame is a
                    // complete no-op (no nested frame); SWFv10+ runs the
                    // nested frame even for a same-frame goto.
                    if self.swf.version <= 9 && frame == cur {
                        continue;
                    }
                    if frame != cur {
                        // A goto replays the target frame's script.
                        if let Some(vm) = self.avm2.as_mut() {
                            vm.replay_frame_script(obj, frame);
                        }
                    }
                    self.display.draw_frame(tid, frame, true);
                    needs_frame_sync = true;
                }
                crate::avm2::TimelineCmd::Seek(obj, frame, play) => {
                    // The AVM2 nested frame already ran in the VM; only
                    // reposition the display tag stream for rendering.
                    let is_root = Some(obj) == root_obj;
                    let so = if is_root {
                        root_so
                    } else {
                        self.avm2.as_ref().and_then(|vm| vm.timeline_so_id(obj))
                    };
                    let tid = if is_root {
                        Some(self.root_tid)
                    } else {
                        so.and_then(|s| self.display.objects.get(s).and_then(|o| o.thread))
                    };
                    let Some(tid) = tid else { continue };
                    self.display.draw_frame(tid, frame, true);
                    if let Some(t) = self.display.threads.get_mut(tid).and_then(|x| x.as_mut()) {
                        t.playing = play;
                    }
                    if let Some(vm) = self.avm2.as_mut() {
                        vm.set_timeline_playing(obj, play);
                    }
                }
                crate::avm2::TimelineCmd::GotoAbs(obj, frame, play) => {
                    let is_root = Some(obj) == root_obj;
                    let so = if is_root {
                        root_so
                    } else {
                        self.avm2.as_ref().and_then(|vm| vm.timeline_so_id(obj))
                    };
                    let tid = if is_root {
                        Some(self.root_tid)
                    } else {
                        so.and_then(|s| self.display.objects.get(s).and_then(|o| o.thread))
                    };
                    let Some(tid) = tid else { continue };
                    let (cur, total) = self
                        .display
                        .threads
                        .get(tid)
                        .and_then(|x| x.as_ref())
                        .map(|t| (t.cur_frame, t.num_frames.max(1) as i32))
                        .unwrap_or((-1, 1));
                    let frame = frame.max(0).min(total.saturating_sub(1));
                    // nextFrame/prevFrame are no-ops at the ends of the
                    // timeline (Ruffle guards both).
                    if frame == cur {
                        continue;
                    }
                    if let Some(vm) = self.avm2.as_mut() {
                        vm.replay_frame_script(obj, frame);
                    }
                    self.display.draw_frame(tid, frame, true);
                    if let Some(t) = self.display.threads.get_mut(tid).and_then(|x| x.as_mut()) {
                        t.playing = play;
                    }
                    if let Some(vm) = self.avm2.as_mut() {
                        vm.set_timeline_playing(obj, play);
                    }
                    needs_frame_sync = true;
                }
            }
        }
        if needs_frame_sync {
            // The seek changed the DisplayList's frame tree: run the nested
            // frame's construction and frame scripts before any further
            // queued timeline commands (a frame script may chain gotos).
            self.sync_avm2_frame_info();
            let timeline = root_timeline_specs(
                &self.display,
                self.root_tid,
                &self.swf.tags,
                &self.swf.dictionary,
            );
            if let Some(vm) = self.avm2.as_mut() {
                if let Err(e) = vm.goto_display_frame(&timeline) {
                    if self.avm2_error.is_none() {
                        self.avm2_error = Some(format!("AVM2 goto: {e:?}"));
                    }
                }
            }
        }
        }
    }

    fn process_actions(&mut self) {
        // AS3 movies execute on AVM2 only.
        if self.avm2.is_some() {
            return;
        }
        self.sync_edit_vars();
        // Run pending actions, including any queued by goto actions
        let mut guard = 0;
        loop {
            if self.display.pending_actions.is_empty() || guard > 100 {
                break;
            }
            guard += 1;
            let actions = std::mem::take(&mut self.display.pending_actions);
            let t = (self.now_ms - self.started_ms) / 1000.0;
            for (tid, code) in actions {
                crate::avm1::execute(&mut self.display, &mut self.avm, tid, &code, t);
            }
            self.sync_edit_vars();
        }
    }

    /// Bind EditText fields to their ActionScript variables (once per object):
    /// if the variable exists it overrides the initial text, otherwise the
    /// initial text is published into the variable.
    fn sync_edit_vars(&mut self) {
        if self.avm2.is_some() {
            return;
        }
        let n = self.display.objects.len();
        for idx in 0..n {
            if !self.display.objects[idx].alive {
                continue;
            }
            let info = match (&self.display.objects[idx].character, self.display.objects[idx].edit.as_ref()) {
                (Some(c), Some(st)) => match &**c {
                    crate::swf::Character::EditText(def) => Some((def.clone(), st.var_synced)),
                    _ => None,
                },
                _ => None,
            };
            let Some((def, synced)) = info else { continue };
            if synced {
                continue;
            }
            let tid = self.display.objects[idx].owner_thread.unwrap_or(self.root_tid);
            if !def.variable_name.is_empty() {
                let v = crate::avm1::get_var(&self.display, &self.avm, tid, &def.variable_name);
                if !matches!(v, Value::Undefined) {
                    let units = crate::textedit::string_to_text(&v.as_str());
                    let changed = match self.display.objects[idx].edit.as_mut() {
                        Some(st) => {
                            if st.text != units {
                                st.set_text(units);
                                true
                            } else {
                                false
                            }
                        }
                        None => false,
                    };
                    if changed {
                        self.display.invalidate_object(idx);
                    }
                } else if def.has_text {
                    if let Some(st) = self.display.objects[idx].edit.as_mut() {
                        st.var_synced = true;
                    }
                    let init = def.initial_text.clone();
                    crate::avm1::set_var(&mut self.display, &mut self.avm, tid, &def.variable_name, Value::Str(init));
                    continue;
                }
            }
            if let Some(st) = self.display.objects[idx].edit.as_mut() {
                st.var_synced = true;
            }
        }
    }

    fn reset_blink(&mut self) {
        if !self.display.cursor_on {
            self.display.cursor_on = true;
            if let Some(f) = self.display.focus_edit {
                self.display.invalidate_object(f);
            }
        }
        // C++ `SPlayer::Run` uses CursorBlinkTime = 400 ms.
        self.next_blink_ms = self.now_ms + 400.0;
    }

    /// If the focused field is bound to a variable and its text changed,
    /// publish the new text back to ActionScript.
    fn after_edit(&mut self, old: Option<(usize, String, String)>) {
        if let Some((idx, var, new_text)) = self.display.edit_focused_info() {
            if !var.is_empty() {
                let old_text = old.as_ref().filter(|(i, _, _)| *i == idx).map(|(_, _, t)| t.as_str());
                if old_text != Some(new_text.as_str()) {
                    let tid = self.display.objects[idx].owner_thread.unwrap_or(self.root_tid);
                    crate::avm1::set_var(&mut self.display, &mut self.avm, tid, &var, Value::Str(new_text));
                    // C++ Flash 4 behaviour: invoke the `<variable>_changed`
                    // frame handler (without moving the timeline) whenever the
                    // bound value actually changed.
                    let acts = crate::avm1::changed_handler_actions(&self.display, tid, &var);
                    if !acts.is_empty() {
                        self.display.pending_actions.extend(acts);
                        self.process_actions();
                    }
                }
            }
        }
    }

    /// Repaint only the dirty rectangles. Returns true if anything was painted.
    pub fn render(&mut self) -> bool {
        if let Some(vm) = self.avm2.as_mut() {
            if let Err(e) = vm.dispatch_render_event_if_invalidated() {
                if self.avm2_error.is_none() {
                    self.avm2_error = Some(format!("AVM2 <unnamed>: {e:?}"));
                }
                let t = vm.format_uncaught_error(&e);
                let tr = vm.take_trace();
                self.avm.logs.extend(tr);
                if let Some(t) = t {
                    self.avm.logs.push(t);
                }
            }
        }
        let mut rects = if self.gpu {
            if self.avm2.is_some() {
                // AVM2 dynamic objects are appended to the GPU scene every
                // frame, so the legacy timeline scene must be rebuilt too.
                self.display.force_full = true;
            }
            let mut rects = self.display.render_gpu(&mut self.gpu_scene);
            if let Some(vm) = self.avm2.as_ref() {
                let w = self.gpu_scene.view_w;
                let h = self.gpu_scene.view_h;
                let drew = vm.render_display_tree_gpu(&mut self.gpu_scene, w, h);
                if drew && rects.is_empty() {
                    rects.push(crate::geom::SRect::new(0, 0, w as i32, h as i32));
                }
            }
            rects
        } else {
            if self.avm2.is_some() {
                // AVM2 display objects are composited over the legacy frame;
                // repaint the background first so semi-transparent overlays do
                // not accumulate across frames.
                self.display.force_full = true;
            }
            self.display.render_dirty(&mut self.raster, &mut self.rgba)
        };
        if !self.gpu {
            let w = self.raster.width;
            let h = self.raster.height;
            let drew = self
                .avm2
                .as_ref()
                .map(|vm| vm.render_display_tree(&mut self.rgba, w, h))
                .unwrap_or(false);
            if drew && rects.is_empty() {
                rects.push(crate::geom::SRect::new(0, 0, w as i32, h as i32));
            }
        }
        self.dirty_px = rects;
        self.dirty_raw.clear();
        for r in &self.dirty_px {
            self.dirty_raw.push(r.xmin);
            self.dirty_raw.push(r.ymin);
            self.dirty_raw.push(r.xmax);
            self.dirty_raw.push(r.ymax);
        }
        !self.dirty_px.is_empty()
    }

    /// Publish DisplayList thread frame numbers/playing state into the AVM2
    /// MovieClip frame-info map.
    fn sync_avm2_frame_info(&mut self) {
        let Some(vm) = self.avm2.as_mut() else { return };
        let root_obj = vm.root_object();
        if let Some(obj) = root_obj {
            if let Some(t) = self.display.threads.get(self.root_tid).and_then(|t| t.as_ref()) {
                vm.set_timeline_frame_info(
                    obj,
                    crate::avm2::TimelineFrameInfo {
                        current_frame: t.cur_frame + 1,
                        total_frames: t.num_frames as i32,
                        playing: t.playing,
                    },
                );
            }
        }
        let pairs = vm.timeline_object_pairs();
        let owned: Vec<crate::avm2::ObjId> = pairs.iter().map(|(o, _)| *o).filter(|o| vm.vm_timeline_owned(*o)).collect();
        for (obj, so) in pairs {
            // VM-owned timelines own their frame state and placements
            // (including per-frame PlaceObject3 filters); mirroring the
            // shadow DisplayList thread here would resurrect stopped clips,
            // clobber goto targets, and wipe template filters.
            if owned.contains(&obj) {
                continue;
            }
            // Mirror timeline placement filters (PlaceObject3 lists) into
            // the AVM2 object unless script code assigned its own.
            if let Some(o) = self.display.objects.get(so) {
                let f = o.filters.clone();
                vm.set_timeline_filters(obj, f);
            }
            if let Some(tid) = self.display.objects.get(so).and_then(|o| o.thread) {
                if let Some(t) = self.display.threads.get(tid).and_then(|t| t.as_ref()) {
                    vm.set_timeline_frame_info(
                        obj,
                        crate::avm2::TimelineFrameInfo {
                            current_frame: t.cur_frame + 1,
                            total_frames: t.num_frames as i32,
                            playing: t.playing,
                        },
                    );
                }
            }
        }
    }

    /// Advance every timeline by one frame and process actions.
    pub fn advance(&mut self) {
        if self
            .avm2
            .as_ref()
            .map(|vm| vm.fscommand_quit_complete())
            .unwrap_or(false)
        {
            return;
        }
        self.display.advance_all();
        // Apply queued AVM2 timeline seeks (from input-time gotos) before
        // mirroring frame info / walking, so the DisplayList snapshot the
        // VM reconciles against agrees with the VM's goto state.
        self.flush_avm2_timeline_cmds();
        // A goto issued during enterFrame suppresses the next tick's
        // enterFrame and holds the playhead on the goto frame; seek
        // the DisplayList thread back to the held frame before
        // mirroring frame info.
        if let Some(hold) = self.avm2.as_ref().and_then(|vm| vm.root_skip_hold_frame()) {
            let already_held = self
                .display
                .threads
                .get(self.root_tid)
                .and_then(|t| t.as_ref())
                .map(|t| t.cur_frame == (hold - 1).max(0))
                .unwrap_or(false);
            if !already_held {
                self.display.draw_frame(self.root_tid, (hold - 1).max(0), true);
            }
        }
        self.sync_avm2_frame_info();
        let timeline = root_timeline_specs(&self.display, self.root_tid, &self.swf.tags, &self.swf.dictionary);
        if let Some(vm) = &mut self.avm2 {
            let frame = self
                .display
                .threads[self.root_tid]
                .as_ref()
                .map(|t| t.cur_frame)
                .unwrap_or(-1);
            if frame >= 0 {
                if let Err(e) = vm.advance_root_timeline(frame, &timeline) {
                    if self.avm2_error.is_none() {
                        self.avm2_error = Some(format!("AVM2 <unnamed>: {e:?}"));
                    }
                    let t = vm.format_uncaught_error(&e);
                    let tr = vm.take_trace();
                    self.avm.logs.extend(tr);
                    if let Some(t) = t {
                        self.avm.logs.push(t);
                    }
                }
            }
        }
        self.flush_avm2_timeline_cmds();
        self.process_pending_loaders(false);
        if let Some(vm) = self.avm2.as_mut() {
            if let Err(e) = vm.process_pending_url_loads() {
                if self.avm2_error.is_none() {
                    self.avm2_error = Some(format!("AVM2 URLLoader: {e:?}"));
                }
            }
        }
        if let Some(vm) = self.avm2.as_mut() {
            vm.apply_pending_scroll_rects();
            // AVM2 virtual time advances one full frame (1/fps) per tick;
            // frame_delay_ms is deliberately 10% shorter for pacing and must
            // not skew timers or getTimer().
            let dt = if self.frame_rate > 0.0 {
                1000.0 / f64::from(self.frame_rate)
            } else {
                self.frame_delay_ms
            };
            if let Err(e) = vm.tick_timers(dt) {
                if self.avm2_error.is_none() {
                    let detail = vm
                        .format_uncaught_error(&e)
                        .map(|t| format!("{t}"))
                        .unwrap_or_else(|| vm.stack_trace_string());
                    self.avm2_error = Some(format!("AVM2 timer: {e:?}{detail}"));
                }
            }
        }
        self.flush_avm2_timeline_cmds();
        self.process_actions();
        if let Some(vm) = self.avm2.as_mut() {
            if let Err(e) = vm.process_local_connection_events() {
                if self.avm2_error.is_none() {
                    self.avm2_error = Some(format!("AVM2 LocalConnection: {e:?}"));
                }
            }
            if let Err(e) = vm.process_worker_events() {
                if self.avm2_error.is_none() {
                    self.avm2_error = Some(format!("AVM2 Worker: {e:?}"));
                }
            }
        }
    }

    /// Start new Loader requests and complete requests prepared on earlier
    /// updates. SWF instantiation is deliberately deferred by one host update;
    /// image loads can finish immediately and chain from their callbacks.
    fn process_pending_loaders(&mut self, initial_tick: bool) {
        let base = self.base_dir.clone();
        let mut first_err: Option<String> = None;
        let initial = match self.avm2.as_mut() {
            Some(vm) => vm.take_pending_loader_requests(),
            None => return,
        };
        let (mut ready, mut new_requests): (Vec<_>, Vec<_>) = initial
            .into_iter()
            .partition(|req| {
                req.started && !(initial_tick && req.from_bytes && !req.init_event)
            });
        // Publish already-instantiated loadBytes content before constructing
        // a nested request queued by its constructor.
        ready.sort_by_key(|req| req.content.is_none());
        for req in ready {
            if let Err(e) = complete_loader_for_player(self, &req) {
                if first_err.is_none() {
                    first_err = Some(e);
                }
            }
        }
        let mut deferred = Vec::new();
        for _ in 0..64 {
            if let Some(vm) = self.avm2.as_mut() {
                new_requests.extend(vm.take_pending_loader_requests());
            }
            if new_requests.is_empty() {
                break;
            }
            let batch = std::mem::take(&mut new_requests);
            let defer_from_bytes_batch = batch.iter().any(|req| {
                req.from_bytes && req.started && req.content.is_some()
            });
            for req in batch {
                // A publication request defers the whole loadBytes batch so a
                // nested constructor cannot overtake LoaderInfo init. Requests
                // queued by a publication callback may still start in this
                // update; only their own publication is deferred.
                if req.from_bytes
                    && req.started
                    && ((initial_tick && !req.init_event)
                        || req.content.is_some()
                        || defer_from_bytes_batch)
                {
                    deferred.push(req);
                    continue;
                }
                if initial_tick && req.started && req.init_event && req.defer_completion {
                    deferred.push(req);
                    continue;
                }
                if req.started {
                    if let Err(e) = complete_loader_for_player(self, &req) {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                    }
                    continue;
                }
                let prepared = match self.avm2.as_mut() {
                    Some(vm) => prepare_loader_request(vm, &base, &req, !initial_tick),
                    None => return,
                };
                let mut prepared = match prepared {
                    Ok(prepared) => prepared,
                    Err(e) => {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                        continue;
                    }
                };
                if initial_tick && prepared.init_event && prepared.defer_completion {
                    // The initial tick must not emit open/progress for a SWF
                    // before the root's first frame. Keep it unprepared and
                    // preserve its original completion deferral.
                    deferred.push(prepared);
                } else {
                    if !prepared.started {
                        if let Some(vm) = self.avm2.as_mut() {
                            if let Err(e) = vm.begin_loader_request(&prepared) {
                                if first_err.is_none() {
                                    first_err = Some(format!("AVM2 Loader start: {e:?}"));
                                }
                                continue;
                            }
                        }
                        prepared.started = true;
                    }
                    if let Err(e) = complete_loader_for_player(self, &prepared) {
                        if first_err.is_none() {
                            first_err = Some(e);
                        }
                    }
                }
            }
        }
        if let Some(vm) = self.avm2.as_mut() {
            for req in deferred {
                vm.queue_loader_request(req);
            }
            if let Err(e) = vm.run_pending_reattach_frames() {
                if first_err.is_none() {
                    first_err = Some(format!("AVM2 Loader reattach: {e:?}"));
                }
            }
        }
        if let Some(e) = first_err {
            if self.avm2_error.is_none() {
                self.avm2_error = Some(e);
            }
        }
    }

    /// Called from the animation loop. Returns true if pixels were repainted.
    pub fn tick(&mut self, now_ms: f64) -> bool {
        self.now_ms = now_ms;
        if self.started_ms == 0.0 {
            self.started_ms = now_ms;
            self.next_frame_time = now_ms;
        }
        // Caret blinking runs even while the timeline is paused.
        if let Some(f) = self.display.focus_edit {
            if self.display.edit_is_read_only(f) {
                if !self.display.cursor_on {
                    self.display.cursor_on = true;
                    self.display.invalidate_object(f);
                }
            } else if now_ms >= self.next_blink_ms {
                self.display.cursor_on = !self.display.cursor_on;
                self.next_blink_ms = now_ms + 400.0;
                self.display.invalidate_object(f);
            }
        }
        let mut advanced = false;
        if self.playing && self.auto_advance && now_ms >= self.next_frame_time {
            // Maintain the frame delay; if we fell far behind, resync instead
            // of trying to catch up indefinitely.
            self.next_frame_time = now_ms + self.frame_delay_ms;
            self.advance();
            advanced = true;
        }
        let painted = self.render();
        painted || advanced
    }

    pub fn root_is_playing(&self) -> bool {
        self.display.threads[self.root_tid].as_ref().map(|t| t.playing).unwrap_or(false)
    }

    pub fn root_frame(&self) -> i32 {
        self.display.threads[self.root_tid].as_ref().map(|t| t.cur_frame).unwrap_or(-1)
    }

    /// Switch between the GPU (WebGL2 scene) and CPU scanline renderers.
    pub fn set_gpu_mode(&mut self, on: bool) {
        if self.gpu != on {
            self.gpu = on;
            self.display.force_full = true;
            self.display.needs_prepass = true;
            self.render();
        }
    }

    pub fn set_quality(&mut self, antialias: bool) {
        if self.display.antialias != antialias {
            self.display.set_quality(antialias);
            if let Some(p) = &mut self.mouse {
                let _ = p;
            }
            self.render();
        }
    }

    pub fn set_scale_mode(&mut self, mode: u8) {
        let m = mode.min(3);
        self.display.set_scale_mode(m);
        if let Some(vm) = self.avm2.as_mut() {
            vm.set_stage_scale_mode(m);
        }
        self.render();
    }

    pub fn resize(&mut self, w: usize, h: usize) {
        self.display.resize(w.max(1), h.max(1));
        self.render();
    }

    pub fn restart(&mut self) {
        // Recreate the root thread and clear all display state
        let tags = self.display.threads[self.root_tid]
            .as_ref()
            .map(|t| t.tags.clone())
            .unwrap_or_else(|| Rc::new(self.swf.tags.clone()));
        let num_frames = self.num_frames;
        // Free all children of display root
        let root = self.display.root;
        self.display.remove_all_children(root);
        self.avm = AvmState::new();
        self.avm.swf_version = self.swf.version;
        self.avm.bytes_total = self.swf_bytes_len;
        self.avm2 = None;
        self.avm2_error = None;
        self.display.pending_actions.clear();
        // Streaming audio: drop accumulated stream bytes; the head tag is
        // re-processed when frame 0 replays, and consumers rebuild on epoch.
        self.display.stream.clear_data();
        // Reset root thread state
        if let Some(t) = self.display.threads[self.root_tid].as_mut() {
            t.tags = tags;
            t.root_object = None;
            t.pos = 0;
            t.cur_frame = -1;
            t.at_end = false;
            t.current_label = None;
            t.playing = true;
            t.num_frames = num_frames;
        }
        self.display.draw_frame(self.root_tid, 0, true);
        if is_as3_swf(&self.swf) {
            let mut vm = Avm2::new();
            vm.set_swf_version(self.swf.version);
            vm.set_stage_size(
                (self.swf.frame_size.xmax - self.swf.frame_size.xmin) as f64 / 20.0,
                (self.swf.frame_size.ymax - self.swf.frame_size.ymin) as f64 / 20.0,
            );
            vm.set_stage_frame_rate(self.swf.frame_rate as f64 / 256.0);
            vm.set_loader_base_dir(self.base_dir.clone());
            vm.set_root_loader_bytes(self.raw_swf.clone());
            let mut logs = Vec::new();
            let mut err = None;
            run_avm2_tags(
                &mut vm,
                &self.swf.tags,
                &self.swf.dictionary,
                &self.swf.jpeg_tables,
                &self.display,
                self.root_tid,
                &mut logs,
                &mut err,
            );
            self.avm.logs = logs;
            self.avm2 = Some(vm);
            self.avm2_error = err;
        }
        self.process_actions();
        self.flush_avm2_timeline_cmds();
        self.next_frame_time = 0.0;
        self.started_ms = 0.0;
        self.next_blink_ms = 0.0;
        self.display.cursor_on = false;
        self.sound_cache.clear();
        self.display.sound_events.insert(0, SoundEvent::StopAll);
        self.render();
    }

    pub fn mouse_move(&mut self, x: i32, y: i32, pressed: bool) -> bool {
        self.mouse_move_precise(x as f64, y as f64, pressed)
    }

    pub fn mouse_move_precise(&mut self, stage_x: f64, stage_y: f64, pressed: bool) -> bool {
        let x = stage_x as i32;
        let y = stage_y as i32;
        self.mouse = Some(SPoint::new(x, y));
        self.mouse_down = pressed;
        self.avm.mouse = SPoint::new(x, y);
        self.avm.mouse_down = pressed;
        // AVM2 owns focus/hover/text editing for AVM2 movies via its single
        // display tree (src/avm2/input.rs). The legacy display-list input
        // path is only used by standalone legacy (non-AVM2) playback.
        let legacy = self.avm2.is_none();
        let mut changed = if legacy {
            self.display.update_buttons(self.mouse, self.mouse_down)
        } else {
            false
        };
        if legacy && !self.display.pending_actions.is_empty() {
            self.process_actions();
            changed = true;
        }
        if legacy {
            if pressed {
                if self.display.edit_mouse_drag(x, y) {
                    changed = true;
                    self.reset_blink();
                }
            } else if self.display.edit_mouse_up() {
                changed = true;
            }
        }
        if let Some(vm) = self.avm2.as_mut() {
            if let Err(e) = vm.handle_mouse_move(stage_x, stage_y) {
                self.avm2_error = Some(format!("AVM2 mouse: {e:?}"));
            }
            self.flush_avm2_timeline_cmds();
            changed = true;
        }
        changed
    }

    pub fn mouse_wheel(&mut self, lines: f64, pixels: f64) -> bool {
        let delta = if lines != 0.0 { lines } else { pixels };
        if let Some(vm) = self.avm2.as_mut() {
            let result = vm.handle_mouse_wheel(delta);
            if let Err(e) = result {
                self.avm2_error = Some(format!("AVM2 mouse wheel: {e:?}"));
            }
            self.flush_avm2_timeline_cmds();
            return true;
        }
        false
    }

    pub fn mouse_press(&mut self, x: i32, y: i32, down: bool) -> bool {
        self.mouse_press_button(x, y, down, 0)
    }

    pub fn mouse_press_button(&mut self, x: i32, y: i32, down: bool, button: u8) -> bool {
        self.mouse_press_button_index(x, y, down, button, None)
    }

    pub fn mouse_press_button_index(
        &mut self,
        x: i32,
        y: i32,
        down: bool,
        button: u8,
        click_index: Option<u32>,
    ) -> bool {
        self.mouse_press_button_index_precise(
            x as f64,
            y as f64,
            down,
            button,
            click_index,
        )
    }

    pub fn mouse_press_button_index_precise(
        &mut self,
        stage_x: f64,
        stage_y: f64,
        down: bool,
        button: u8,
        click_index: Option<u32>,
    ) -> bool {
        let x = stage_x as i32;
        let y = stage_y as i32;
        self.mouse = Some(SPoint::new(x, y));
        self.mouse_down = down;
        self.avm.mouse = SPoint::new(x, y);
        self.avm.mouse_down = down;
        let legacy = self.avm2.is_none();
        let mut changed = if legacy {
            self.display.update_buttons(self.mouse, self.mouse_down)
        } else {
            false
        };
        if legacy && !self.display.pending_actions.is_empty() {
            self.process_actions();
            changed = true;
        }
        if legacy {
            if down {
                if self.display.edit_mouse_press(x, y, true, self.now_ms) {
                    changed = true;
                    self.reset_blink();
                }
            } else if self.display.edit_mouse_press(x, y, false, self.now_ms) {
                changed = true;
            }
        }
        if let Some(vm) = self.avm2.as_mut() {
            let result = if down {
                vm.handle_mouse_down_index(stage_x, stage_y, button, click_index)
            } else {
                vm.handle_mouse_up_index(stage_x, stage_y, button, click_index)
            };
            if let Err(e) = result {
                self.avm2_error = Some(format!("AVM2 mouse: {e:?}"));
            }
            self.flush_avm2_timeline_cmds();
            changed = true;
        }
        changed
    }

    /// Cursor name used by automated input assertions. This describes the
    /// actual UI cursor, which can differ from the `Mouse.cursor` property
    /// when automatic button/text-field hover is active.
    pub fn mouse_cursor(&self) -> &str {
        self.avm2
            .as_ref()
            .map(|vm| vm.mouse_ui_cursor_name())
            .unwrap_or("Arrow")
    }

    /// Keyboard input bridge. Key locations use Flash's values: 0 standard,
    /// 1 left, 2 right, 3 numpad.
    fn key_event(&mut self, down: bool, key_code: i32, char_code: i32, location: u32) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        let result = vm.handle_key_event(down, key_code, char_code, location);
        match result {
            Ok(handled) => {
                self.flush_avm2_timeline_cmds();
                handled
            }
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 keyboard: {e:?}"));
                false
            }
        }
    }

    pub fn key_down(&mut self, key_code: i32, char_code: i32, location: u32) -> bool {
        // Tab and arrow focus navigation are handled by the AVM2 display
        // tree's single FocusTracker (src/avm2/input.rs).
        self.key_event(true, key_code, char_code, location)
    }

    pub fn key_up(&mut self, key_code: i32, char_code: i32, location: u32) -> bool {
        self.key_event(false, key_code, char_code, location)
    }

    pub fn text_input(&mut self, text: &str) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        match vm.handle_text_input(text) {
            Ok(handled) => {
                self.flush_avm2_timeline_cmds();
                handled
            }
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 text input: {e:?}"));
                false
            }
        }
    }

    /// Commit a non-empty IME preedit as text input. Empty preedit updates
    /// only the IME composition state and must not erase the field's text.
    pub fn ime_preedit(&mut self, text: &str) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        match vm.handle_ime_preedit(text) {
            Ok(handled) => {
                self.flush_avm2_timeline_cmds();
                handled
            }
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 IME: {e:?}"));
                false
            }
        }
    }

    pub fn ime_commit(&mut self, text: &str) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        match vm.handle_ime_commit(text) {
            Ok(handled) => {
                self.flush_avm2_timeline_cmds();
                handled
            }
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 IME: {e:?}"));
                false
            }
        }
    }

    pub fn set_clipboard_text(&mut self, text: &str) {
        self.clipboard_text = text.to_string();
    }

    pub fn text_control(&mut self, code: &str) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        let mut clipboard = std::mem::take(&mut self.clipboard_text);
        let result = vm.handle_text_control(code, &mut clipboard);
        self.clipboard_text = clipboard;
        match result {
            Ok(handled) => {
                self.flush_avm2_timeline_cmds();
                handled
            }
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 text control: {e:?}"));
                false
            }
        }
    }

    pub fn focus_lost(&mut self) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        match vm.handle_focus_lost() {
            Ok(()) => {
                self.flush_avm2_timeline_cmds();
                true
            }
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 focus: {e:?}"));
                false
            }
        }
    }

    pub fn focus_gained(&mut self) -> bool {
        let Some(vm) = self.avm2.as_mut() else { return false };
        match vm.handle_focus_gained() {
            Ok(()) => true,
            Err(e) => {
                self.avm2_error = Some(format!("AVM2 focus: {e:?}"));
                false
            }
        }
    }

    // ------------------------------------------------------------------
    // EditText input API (called from the JS keyboard/clipboard glue)
    // ------------------------------------------------------------------
    pub fn edit_key(&mut self, code: i32, ctrl: bool, shift: bool) -> bool {
        if self.display.focus_edit.is_none() {
            return false;
        }
        let key = match code {
            0 => EditKey::Left,
            1 => EditKey::Right,
            2 => EditKey::Up,
            3 => EditKey::Down,
            4 => EditKey::Home,
            5 => EditKey::End,
            6 => EditKey::PageUp,
            7 => EditKey::PageDown,
            8 => EditKey::Backspace,
            9 => EditKey::Delete,
            10 => EditKey::Enter,
            11 => EditKey::Insert,
            12 => EditKey::SelectAll,
            13 => EditKey::Clear,
            _ => return false,
        };
        let old = self.display.edit_focused_info();
        let changed = self.display.edit_handle_key(key, ctrl, shift);
        self.after_edit(old);
        self.reset_blink();
        changed
    }

    pub fn edit_insert(&mut self, s: &str) -> bool {
        let old = self.display.edit_focused_info();
        let changed = self.display.edit_insert_text(s);
        self.after_edit(old);
        if self.display.focus_edit.is_some() {
            self.reset_blink();
        }
        changed
    }

    pub fn edit_copy(&mut self) -> Option<String> {
        if self.display.focus_edit.is_none() {
            return None;
        }
        self.reset_blink();
        self.display.edit_copy()
    }

    pub fn edit_cut(&mut self) -> Option<String> {
        let old = self.display.edit_focused_info();
        let r = self.display.edit_cut();
        self.after_edit(old);
        if self.display.focus_edit.is_some() {
            self.reset_blink();
        }
        r
    }

    /// Drop EditText focus (host UI control took focus away from the player).
    pub fn edit_blur(&mut self) -> bool {
        let changed = self.display.edit_blur();
        if changed {
            self.next_blink_ms = self.now_ms + 400.0;
        }
        changed
    }

    pub fn edit_focused_text(&self) -> Option<String> {
        let f = self.display.focus_edit?;
        self.display.edit_text(f)
    }

    pub fn edit_focused(&self) -> bool {
        self.display.focus_edit.is_some()
    }

    pub fn edit_focused_multiline(&self) -> bool {
        match self.display.focus_edit.and_then(|f| self.display.edit_def(f)) {
            Some(def) => def.multiline,
            None => false,
        }
    }

    pub fn edit_focused_read_only(&self) -> bool {
        match self.display.focus_edit.and_then(|f| self.display.edit_def(f)) {
            Some(def) => def.read_only,
            None => true,
        }
    }

    // ------------------------------------------------------------------
    // Sound
    // ------------------------------------------------------------------
    pub fn prepare_sound(&mut self, id: u16) -> bool {
        if self.sound_cache.contains_key(&id) {
            return true;
        }
        let def = match self.display.dictionary.get(&id) {
            Some(c) => match &**c {
                Character::Sound(d) => d.clone(),
                _ => return false,
            },
            None => return false,
        };
        match decode_sound(&def) {
            Some(d) => {
                self.sound_cache.insert(id, d);
                true
            }
            None => {
                self.sound_cache.insert(
                    id,
                    DecodedSound { kind: -1, rate: 0, channels: 0, delay: 0, data: Vec::new() },
                );
                false
            }
        }
    }

    pub fn drain_sound_events_json(&mut self) -> String {
        let evs = std::mem::take(&mut self.display.sound_events);
        let mut s = String::from("[");
        for (i, e) in evs.iter().enumerate() {
            if i > 0 {
                s.push(',');
            }
            match e {
                SoundEvent::Play { id, info } => {
                    let sync = (if info.sync_stop { 2 } else { 0 }) | (if info.sync_no_multiple { 1 } else { 0 });
                    let _ = write!(
                        s,
                        "{{\"t\":\"play\",\"id\":{},\"sync\":{},\"loops\":{},\"in\":{},\"out\":{},\"env\":[",
                        id, sync, info.loops, info.in_point44, info.out_point44
                    );
                    for (j, p) in info.envelope.iter().enumerate() {
                        if j > 0 {
                            s.push(',');
                        }
                        let _ = write!(s, "[{},{},{}]", p.mark44, p.level0, p.level1);
                    }
                    s.push_str("]}");
                }
                SoundEvent::StopAll => s.push_str("{\"t\":\"stopall\"}"),
            }
        }
        s.push(']');
        s
    }

    pub fn sound_entry(&self, id: u16) -> Option<&DecodedSound> {
        self.sound_cache.get(&id)
    }

    pub fn hit_test(&mut self, x: i32, y: i32) -> Option<usize> {
        self.display.hit_test(x, y)
    }

    pub fn debug_render_clip(&mut self, x0: i32, y0: i32, x1: i32, y1: i32) {
        let hr = self.display.hr();
        let c = crate::geom::SRect::new(x0 * hr, y0 * hr, x1 * hr, y1 * hr);
        self.display.render_clip_only(&mut self.raster, &mut self.rgba, c);
    }

    /// Drain new trace() output since the last call.
    pub fn drain_logs(&mut self) -> String {
        if let Some(vm) = &mut self.avm2 {
            let more = vm.take_trace();
            if !more.is_empty() {
                self.avm.logs.extend(more);
            }
        }
        if self.log_cursor >= self.avm.logs.len() {
            self.log_cursor = self.avm.logs.len();
            return String::new();
        }
        let mut out = String::new();
        for l in &self.avm.logs[self.log_cursor..] {
            out.push_str(l);
            out.push('\n');
        }
        self.log_cursor = self.avm.logs.len();
        out
    }

    pub fn default_scale_mode() -> u8 {
        SCALE_SHOW_ALL
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn mdi_sample_initializes_avm2_not_avm1() {
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/flexlib/examples/MDI/MDI_Sample.swf");
        let data = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let mut p = Player::load(&data, 640, 480, true, 0).expect("MDI_Sample.swf loads");
        assert!(p.avm2.is_some(), "AS3 movie must create an AVM2 runtime");
        assert!(p.avm2.as_ref().unwrap().heap_len() > 1);
        // Restarting must reload the AVM2 runtime too. The exact heap length
        // can differ because load and restart perform different deferred
        // initialization steps, so check for a live runtime instead.
        p.restart();
        assert!(p.avm2.is_some());
        assert!(p.avm2.as_ref().unwrap().heap_len() > 1);
    }
}
