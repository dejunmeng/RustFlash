// GPU scene builder for AVM2 dynamic display objects (Sprites drawn with
// Graphics, Bitmaps, TextFields, FTE TextLines, and their children).
//
// The legacy timeline renderer emits its geometry into the same GpuScene; this
// module appends AVM2 objects in tree order. Vector fills/strokes are
// tessellated with lyon into solid-colour triangles, Bitmaps become textured
// quads cached by BitmapData identity + content hash, and scrollRect/text
// clipping uses the stencil clip bracket commands.

impl Avm2 {
    /// Append the AVM2 stage tree into the GPU scene.
    /// Returns true when at least one display object emitted draw geometry.
    pub fn render_display_tree_gpu(
        &self,
        scene: &mut crate::gpu::GpuScene,
        width: usize,
        height: usize,
    ) -> bool {
        let Some(stage) = self.stage_obj else {
            return false;
        };
        if width == 0 || height == 0 {
            return false;
        }
        let view = self.avm2_stage_view(width, height);
        let mut ctx = AvmGpuCtx {
            vm: self,
            scene,
            painted: false,
            view,
            clip_depth: 0,
            glyph_cache: HashMap::new(),
            fill_tess: lyon_tessellation::FillTessellator::new(),
            stroke_tess: lyon_tessellation::StrokeTessellator::new(),
        };
        ctx.render_node(stage, 1.0, 0);
        ctx.painted
    }
}

struct AvmGpuCtx<'a> {
    vm: &'a Avm2,
    scene: &'a mut crate::gpu::GpuScene,
    painted: bool,
    view: DispMat,
    clip_depth: u32,
    glyph_cache: HashMap<(usize, u16), Rc<Vec<GfxEdge>>>,
    fill_tess: lyon_tessellation::FillTessellator,
    stroke_tess: lyon_tessellation::StrokeTessellator,
}

fn avm2_gpu_transform(m: &DispMat, x: f64, y: f64) -> (f64, f64) {
    (
        f64::from(m.a) * x + f64::from(m.c) * y + f64::from(m.tx) / 20.0,
        f64::from(m.b) * x + f64::from(m.d) * y + f64::from(m.ty) / 20.0,
    )
}

fn avm2_gpu_premult_color(color: u32, alpha: f64) -> [u8; 4] {
    let a = (alpha.clamp(0.0, 1.0) * 255.0).round() as u32;
    let r = (color >> 16) & 0xff;
    let g = (color >> 8) & 0xff;
    let b = color & 0xff;
    let premul = |c: u32| ((c * a + 127) / 255) as u8;
    [premul(r), premul(g), premul(b), a as u8]
}

/// Reconstruct closed contours from AVM2 flattened fill lines (local pixel
/// coordinates), transform them by m, and build a lyon path.
fn avm2_gpu_fill_path(edges: &[GfxEdge], m: &DispMat) -> Option<lyon_tessellation::path::Path> {
    use lyon_tessellation::math::point;
    let mut pb = lyon_tessellation::path::Path::builder();
    let mut has = false;
    let mut start = (0.0f32, 0.0f32);
    let mut cur = (0.0f32, 0.0f32);
    const EPS: f32 = 0.02;
    for e in edges {
        let GfxEdge::Line { x0, y0, x1, y1 } = *e;
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            continue;
        }
        let (sx0, sy0) = avm2_gpu_transform(m, x0, y0);
        let (sx1, sy1) = avm2_gpu_transform(m, x1, y1);
        if !sx0.is_finite() || !sy0.is_finite() || !sx1.is_finite() || !sy1.is_finite() {
            continue;
        }
        let (sx0, sy0, sx1, sy1) = (sx0 as f32, sy0 as f32, sx1 as f32, sy1 as f32);
        if !has {
            pb.begin(point(sx0, sy0));
            has = true;
            start = (sx0, sy0);
            cur = (sx0, sy0);
        } else if (sx0 - cur.0).abs() > EPS || (sy0 - cur.1).abs() > EPS {
            if (cur.0 - start.0).abs() > EPS || (cur.1 - start.1).abs() > EPS {
                pb.line_to(point(start.0, start.1));
            }
            pb.end(true);
            pb.begin(point(sx0, sy0));
            start = (sx0, sy0);
            cur = (sx0, sy0);
        }
        pb.line_to(point(sx1, sy1));
        cur = (sx1, sy1);
    }
    if !has {
        return None;
    }
    if (cur.0 - start.0).abs() > EPS || (cur.1 - start.1).abs() > EPS {
        pb.line_to(point(start.0, start.1));
    }
    pb.end(true);
    Some(pb.build())
}

/// Transform AVM2 stroke segments into screen space. Each edge is emitted as
/// its own subpath so lyon applies round caps matching the CPU rasterizer.
fn avm2_gpu_stroke_path(
    edges: &[GfxEdge],
    m: &DispMat,
) -> Option<lyon_tessellation::path::Path> {
    use lyon_tessellation::math::point;
    let mut pb = lyon_tessellation::path::Path::builder();
    let mut any = false;
    for e in edges {
        let GfxEdge::Line { x0, y0, x1, y1 } = *e;
        if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
            continue;
        }
        let (sx0, sy0) = avm2_gpu_transform(m, x0, y0);
        let (sx1, sy1) = avm2_gpu_transform(m, x1, y1);
        if !sx0.is_finite() || !sy0.is_finite() || !sx1.is_finite() || !sy1.is_finite() {
            continue;
        }
        let (sx0, sy0, sx1, sy1) = (sx0 as f32, sy0 as f32, sx1 as f32, sy1 as f32);
        if (sx0 - sx1).abs() < 0.001 && (sy0 - sy1).abs() < 0.001 {
            continue;
        }
        pb.begin(point(sx0, sy0));
        pb.line_to(point(sx1, sy1));
        pb.end(false);
        any = true;
    }
    if !any {
        return None;
    }
    Some(pb.build())
}

fn avm2_gpu_matrix_scale(m: &DispMat) -> f64 {
    let a = f64::from(m.a);
    let b = f64::from(m.b);
    let c = f64::from(m.c);
    let d = f64::from(m.d);
    ((a * a + b * b).sqrt() + (c * c + d * d).sqrt()) * 0.5
}

fn avm2_gpu_fixed(v: f64) -> i32 {
    if !v.is_finite() {
        0
    } else {
        (v * 65536.0)
            .round()
            .clamp(i32::MIN as f64, i32::MAX as f64) as i32
    }
}

impl<'a> AvmGpuCtx<'a> {
    fn render_node(&mut self, id: ObjId, parent_alpha: f64, depth: u32) {
        if depth > 256 || parent_alpha <= 0.0 {
            return;
        }
        let is_stage = Some(id) == self.vm.stage_obj;
        let Some(obj) = self.vm.heap.get(id) else {
            return;
        };
        let Some(state) = obj.display.as_ref() else {
            return;
        };
        if !is_stage {
            if !self.vm.display_visible_of(id) || self.vm.display_is_mask_object(id) {
                return;
            }
        }
        let own_alpha = self
            .vm
            .heap
            .lookup(id, "alpha")
            .map(|v| v.as_number())
            .unwrap_or(1.0);
        let alpha = parent_alpha * own_alpha.clamp(0.0, 1.0);
        if alpha <= 0.0 {
            return;
        }
        let draws = state.renderer_draws();
        let children = state.children.clone();
        let bitmap = obj.bitmap.clone();
        let scroll_rect_active = if is_stage {
            None
        } else {
            state.scroll_rect_active
        };
        let pushed_clip = if let Some((rx, ry, rw, rh)) = scroll_rect_active {
            let gm = self.view.mul(&self.vm.display_global_matrix(id));
            let a = f64::from(gm.a);
            let b = f64::from(gm.b);
            let c = f64::from(gm.c);
            let d = f64::from(gm.d);
            let tx = f64::from(gm.tx) / 20.0;
            let ty = f64::from(gm.ty) / 20.0;
            let xs = [rx, rx + rw];
            let ys = [ry, ry + rh];
            let mut min_x = f64::INFINITY;
            let mut min_y = f64::INFINITY;
            let mut max_x = f64::NEG_INFINITY;
            let mut max_y = f64::NEG_INFINITY;
            for lx in xs {
                for ly in ys {
                    let sx = a * lx + c * ly + tx;
                    let sy = b * lx + d * ly + ty;
                    min_x = min_x.min(sx);
                    min_y = min_y.min(sy);
                    max_x = max_x.max(sx);
                    max_y = max_y.max(sy);
                }
            }
            let rect = (
                min_x.floor() as f32,
                min_y.floor() as f32,
                max_x.ceil() as f32,
                max_y.ceil() as f32,
            );
            self.push_clip_rect(rect);
            true
        } else {
            false
        };

        if !is_stage {
            if !draws.is_empty() {
                let mat = self.vm.display_global_matrix(id);
                for draw in &draws {
                    match draw {
                        GfxDraw::Fill {
                            color,
                            alpha: a,
                            edges,
                        } => {
                            self.draw_fill_gpu(&mat, *color, a * alpha, edges);
                        }
                        GfxDraw::Stroke {
                            color,
                            alpha: a,
                            width,
                            edges,
                        } => {
                            self.draw_stroke_gpu(&mat, *color, a * alpha, *width, edges);
                        }
                    }
                }
            }
            if let Some(bm) = bitmap {
                if bm.width > 0 && bm.height > 0 {
                    let mat = self.vm.display_global_matrix(id);
                    if let Some(bid) = bm.bitmap_data {
                        if let Some(bd) = self
                            .vm
                            .heap
                            .get(bid)
                            .and_then(|o| o.bitmap_data.as_ref())
                        {
                            self.draw_bitmap_gpu(&mat, bid, bd, alpha);
                        }
                    }
                }
            }
            draw_text_field_for(self, id, alpha);
            draw_fte_text_line_for(self, id, alpha);
        }
        for child in children {
            self.render_node(child, alpha, depth + 1);
        }
        if pushed_clip {
            self.pop_clip_rect();
        }
    }

    fn push_clip_rect(&mut self, rect: (f32, f32, f32, f32)) {
        let depth = self.clip_depth;
        self.clip_depth = self.clip_depth.saturating_add(1);
        if depth < 8 {
            let bit = 1u32 << depth;
            self.scene.push_clip_rect(rect, bit);
        }
    }

    fn pop_clip_rect(&mut self) {
        if self.clip_depth == 0 {
            return;
        }
        self.clip_depth -= 1;
        if self.clip_depth < 8 {
            let bit = 1u32 << self.clip_depth;
            self.scene.pop_clip(bit);
        }
    }

    fn draw_fill_gpu(&mut self, mat: &DispMat, color: u32, alpha: f64, edges: &[GfxEdge]) {
        if alpha <= 0.0 || edges.is_empty() {
            return;
        }
        let m = self.view.mul(mat);
        let Some(path) = avm2_gpu_fill_path(edges, &m) else {
            return;
        };
        let vcolor = avm2_gpu_premult_color(color, alpha);
        let added = self.scene.add_solid_path(
            &mut self.fill_tess,
            &path,
            lyon_tessellation::FillRule::EvenOdd,
            vcolor,
            0,
        );
        if added {
            self.painted = true;
        }
    }

    fn draw_stroke_gpu(
        &mut self,
        mat: &DispMat,
        color: u32,
        alpha: f64,
        width: f64,
        edges: &[GfxEdge],
    ) {
        if alpha <= 0.0 || width <= 0.0 || edges.is_empty() {
            return;
        }
        let m = self.view.mul(mat);
        let scale = avm2_gpu_matrix_scale(&m);
        let width_px = (width * scale).max(1.0) as f32;
        let Some(path) = avm2_gpu_stroke_path(edges, &m) else {
            return;
        };
        let vcolor = avm2_gpu_premult_color(color, alpha);
        let added = self.scene.add_stroke_path(
            &mut self.stroke_tess,
            &path,
            width_px,
            vcolor,
            0,
        );
        if added {
            self.painted = true;
        }
    }

    fn draw_bitmap_gpu(
        &mut self,
        mat: &DispMat,
        bdid: ObjId,
        bd: &crate::avm2_bitmapdata::BitmapData,
        alpha: f64,
    ) {
        if alpha <= 0.0 {
            return;
        }
        let Ok(bw) = bd.width() else { return };
        let Ok(bh) = bd.height() else { return };
        if bw == 0 || bh == 0 {
            return;
        }
        let Some(pixels) = bd.gpu_premultiplied_pixels() else {
            return;
        };
        let pixel_count = bw as usize * bh as usize;
        if pixels.len() < pixel_count {
            return;
        }
        let m = self.view.mul(mat);
        let a = f64::from(m.a);
        let b = f64::from(m.b);
        let c = f64::from(m.c);
        let d = f64::from(m.d);
        let tx = f64::from(m.tx) / 20.0;
        let ty = f64::from(m.ty) / 20.0;
        if !a.is_finite() || !b.is_finite() || !c.is_finite() || !d.is_finite() {
            return;
        }
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-12 {
            return;
        }
        let inv = 1.0 / det;
        let ia = d * inv;
        let ib = -b * inv;
        let ic = -c * inv;
        let id = a * inv;
        let itx = -(ia * tx + ic * ty);
        let ity = -(ib * tx + id * ty);
        let imat = [
            avm2_gpu_fixed(ia),
            avm2_gpu_fixed(ib),
            avm2_gpu_fixed(ic),
            avm2_gpu_fixed(id),
            avm2_gpu_fixed(itx),
            avm2_gpu_fixed(ity),
        ];
        let w = bw as f64;
        let h = bh as f64;
        let corners = [
            (tx, ty),
            (a * w + tx, b * w + ty),
            (a * w + c * h + tx, b * w + d * h + ty),
            (c * h + tx, d * h + ty),
        ];
        if corners
            .iter()
            .any(|p| !p.0.is_finite() || !p.1.is_finite())
        {
            return;
        }
        let corners = [
            (corners[0].0 as f32, corners[0].1 as f32),
            (corners[1].0 as f32, corners[1].1 as f32),
            (corners[2].0 as f32, corners[2].1 as f32),
            (corners[3].0 as f32, corners[3].1 as f32),
        ];
        let mut hash = 2166136261u32;
        for &p in &pixels[..pixel_count] {
            hash = (hash ^ p).wrapping_mul(16777619);
        }
        hash = (hash ^ bw).wrapping_mul(16777619);
        hash = (hash ^ bh).wrapping_mul(16777619);
        let flags = (hash << 1) | 1;
        let a8 = (alpha.clamp(0.0, 1.0) * 255.0).round() as u8;
        let id = 0x8000_0000 | bdid.0;
        let added = self.scene.add_bitmap_quad(
            id,
            bw,
            bh,
            flags,
            pixels.as_ptr(),
            imat,
            corners,
            [255, 255, 255, a8],
            0,
        );
        if added {
            self.painted = true;
        }
    }
}

impl<'a> AvmTextRenderSink for AvmGpuCtx<'a> {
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
        let rect = (
            own_clip.0 as f32,
            own_clip.1 as f32,
            own_clip.2 as f32,
            own_clip.3 as f32,
        );
        self.push_clip_rect(rect);
    }

    fn text_clip_leave(&mut self) {
        self.pop_clip_rect();
    }

    fn draw_text_fill(&mut self, mat: &DispMat, color: u32, alpha: f64, edges: &[GfxEdge]) {
        self.draw_fill_gpu(mat, color, alpha, edges);
    }
}
