// Software rasterizer for the AVM2 display tree. Used by the host Player to
// composite ActionScript-created display objects (Flex UI, Sprites drawn with
// Graphics, Bitmaps, etc.) over the legacy timeline renderer.

impl Avm2 {
    /// Stage-to-view transform (scale + letterbox offset) shared by the CPU
    /// rasterizer and the GPU scene builder.
    pub(crate) fn avm2_stage_view(&self, width: usize, height: usize) -> DispMat {
        let stage_w = if self.stage_w > 0.0 { self.stage_w } else { width as f64 };
        let stage_h = if self.stage_h > 0.0 { self.stage_h } else { height as f64 };
        let sx = width as f64 / stage_w;
        let sy = height as f64 / stage_h;
        let (ax, ay) = match self.stage_scale_mode {
            1 => (sx.max(sy), sx.max(sy)),
            2 => (sx, sy),
            3 => (1.0, 1.0),
            _ => (sx.min(sy), sx.min(sy)),
        };
        let ox = width as f64 * 0.5 - stage_w * 0.5 * ax;
        let oy = height as f64 * 0.5 - stage_h * 0.5 * ay;
        DispMat {
            a: ax as f32,
            b: 0.0,
            c: 0.0,
            d: ay as f32,
            tx: rf_twips_from_pixels(ox),
            ty: rf_twips_from_pixels(oy),
        }
    }

    /// Rasterize the AVM2 stage tree into an RGBA8888 buffer.
    /// Returns true when at least one display object drew something.
    pub fn render_display_tree(&self, rgba: &mut [u8], width: usize, height: usize) -> bool {
        let Some(stage) = self.stage_obj else {
            return false;
        };
        if width == 0 || height == 0 || rgba.len() < width * height * 4 {
            return false;
        }
        let debug = std::env::var("RF_DEBUG_RENDER").is_ok();
        if debug {
            let children = self.heap.display_object(stage)
                .map(|d| d.children.clone())
                .unwrap_or_default();
            let mut draws = 0usize;
            for id in self.heap.ids() {
                if let Some(d) = self.heap.display_object(id) {
                    draws += d.gfx_draws.len();
                }
            }
            eprintln!(
                "RF_RENDER stage={} obj={} children={:?} total_draws={}",
                stage.0,
                self.heap.get(stage).is_some(),
                children,
                draws
            );
        }
        let view = self.avm2_stage_view(width, height);
        let mut ctx = AvmRenderCtx {
            vm: self,
            rgba,
            width,
            height,
            painted: false,
            clip_rect: None,
            text_clip_stack: Vec::new(),
            glyph_cache: HashMap::new(),
            view,
        };
        ctx.render_node(stage, 1.0, 0);
        ctx.painted
    }
}

struct AvmRenderCtx<'a> {
    vm: &'a Avm2,
    rgba: &'a mut [u8],
    width: usize,
    height: usize,
    painted: bool,
    /// Screen-space clip used while drawing a TextField.  It is restored
    /// before children are rendered.
    clip_rect: Option<(i64, i64, i64, i64)>,
    /// Saved clip stack for nested text field clipping.
    text_clip_stack: Vec<Option<(i64, i64, i64, i64)>>,
    /// Unflattened font-unit glyph edges, keyed by font allocation and glyph.
    glyph_cache: HashMap<(usize, u16), Rc<Vec<GfxEdge>>>,
    /// Stage-to-view transform (scale + letterbox offset).
    view: DispMat,
}

impl<'a> AvmRenderCtx<'a> {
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
            if !self.vm.display_visible_of(id) {
                if std::env::var("RF_DEBUG_RENDER").is_ok() && depth <= 8 {
                    eprintln!("RF_RENDER skip invisible depth={} id={}", depth, id.0);
                }
                return;
            }
            if self.vm.display_is_mask_object(id) {
                if std::env::var("RF_DEBUG_RENDER").is_ok() && depth <= 8 {
                    eprintln!("RF_RENDER skip mask depth={} id={}", depth, id.0);
                }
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
            if std::env::var("RF_DEBUG_RENDER").is_ok() && depth <= 8 {
                eprintln!("RF_RENDER skip alpha depth={} id={} alpha={}", depth, id.0, alpha);
            }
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
        let old_clip = self.clip_rect;
        if let Some((rx, ry, rw, rh)) = scroll_rect_active {
            // `scrollRect` fixes the visible viewport at the object's own
            // position while the content matrix shifts by (-rx, -ry).  The
            // global matrix already includes that content shift, so transforming
            // the scroll rect through it yields the fixed screen-space viewport.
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
                min_x.floor() as i64,
                min_y.floor() as i64,
                max_x.ceil() as i64,
                max_y.ceil() as i64,
            );
            self.clip_rect = Some(match old_clip {
                Some(old) => (
                    old.0.max(rect.0),
                    old.1.max(rect.1),
                    old.2.min(rect.2),
                    old.3.min(rect.3),
                ),
                None => rect,
            });
        }

        if std::env::var("RF_DEBUG_RENDER").is_ok() && depth <= 8 {
            let m = self.vm.display_global_matrix(id);
            eprintln!(
                "RF_RENDER node depth={} id={} visible={} mask={} alpha={} draws={} children={:?} mat=({},{},{},{},{},{})",
                depth,
                id.0,
                self.vm.display_visible_of(id),
                self.vm.display_is_mask_object(id),
                own_alpha,
                draws.len(),
                children,
                m.a,
                m.b,
                m.c,
                m.d,
                m.tx,
                m.ty
            );
            for d in &draws {
                match d {
                    GfxDraw::Fill { color, alpha, edges } => {
                        eprintln!("RF_RENDER   fill color={:06x} alpha={} edges={} first={:?}", *color, *alpha, edges.len(), edges.first());
                    }
                    GfxDraw::Stroke { color, alpha, width, edges } => {
                        eprintln!("RF_RENDER   stroke color={:06x} alpha={} width={} edges={}", *color, *alpha, *width, edges.len());
                    }
                }
            }
        }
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
                            self.draw_fill(&mat, *color, a * alpha, edges);
                        }
                        GfxDraw::Stroke {
                            color,
                            alpha: a,
                            width: w,
                            edges,
                        } => {
                            self.draw_stroke(&mat, *color, a * alpha, *w, edges);
                        }
                    }
                }
            }
            if let Some(bm) = bitmap {
                if bm.width > 0 && bm.height > 0 {
                    let mat = self.vm.display_global_matrix(id);
                    if let Some(bd) = bm
                        .bitmap_data
                        .and_then(|bid| self.vm.heap.get(bid))
                        .and_then(|o| o.bitmap_data.as_ref())
                    {
                        self.draw_bitmap(&mat, bd);
                    }
                }
            }
            self.draw_text_field(id, alpha);
            self.draw_fte_text_line(id, alpha);
        }
        for child in children {
            self.render_node(child, alpha, depth + 1);
        }
        if scroll_rect_active.is_some() {
            self.clip_rect = old_clip;
        }
    }

    fn draw_bitmap(&mut self, mat: &DispMat, bd: &crate::avm2_bitmapdata::BitmapData) {
        let mat = &self.view.mul(mat);
        let Ok(bw) = bd.width() else { return };
        let Ok(bh) = bd.height() else { return };
        if bw == 0 || bh == 0 {
            return;
        }
        let a = f64::from(mat.a);
        let b = f64::from(mat.b);
        let c = f64::from(mat.c);
        let d = f64::from(mat.d);
        let tx = mat.tx as f64 / 20.0;
        let ty = mat.ty as f64 / 20.0;
        let det = a * d - b * c;
        if !det.is_finite() || det.abs() < 1e-12 {
            return;
        }
        let corners = [
            (tx, ty),
            (a * bw as f64 + tx, b * bw as f64 + ty),
            (c * bh as f64 + tx, d * bh as f64 + ty),
            (
                a * bw as f64 + c * bh as f64 + tx,
                b * bw as f64 + d * bh as f64 + ty,
            ),
        ];
        let min_x = corners.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let max_x = corners.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let min_y = corners.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let max_y = corners.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        if !min_x.is_finite() || !min_y.is_finite() {
            return;
        }
        let x0 = (min_x.floor() as i64).max(0) as usize;
        let y0 = (min_y.floor() as i64).max(0) as usize;
        let x1 = (max_x.ceil() as i64).min(self.width as i64).max(0) as usize;
        let y1 = (max_y.ceil() as i64).min(self.height as i64).max(0) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let inv_det = 1.0 / det;
        for py in y0..y1 {
            let gy = py as f64 + 0.5 - ty;
            for px in x0..x1 {
                let gx = px as f64 + 0.5 - tx;
                let sx = (d * gx - c * gy) * inv_det;
                let sy = (-b * gx + a * gy) * inv_det;
                if sx < 0.0 || sy < 0.0 || sx >= bw as f64 || sy >= bh as f64 {
                    continue;
                }
                let sx = sx.floor() as u32;
                let sy = sy.floor() as u32;
                let Ok(pixel) = bd.get_pixel32(sx, sy) else {
                    continue;
                };
                let a_byte = ((pixel >> 24) & 0xff) as u8;
                if a_byte == 0 {
                    continue;
                }
                let r = ((pixel >> 16) & 0xff) as u8;
                let g = ((pixel >> 8) & 0xff) as u8;
                let bl = (pixel & 0xff) as u8;
                let sa = f64::from(a_byte) / 255.0;
                self.blend(px, py, r, g, bl, sa);
            }
        }
    }

    fn draw_fill(&mut self, mat: &DispMat, color: u32, alpha: f64, edges: &[GfxEdge]) {
        if alpha <= 0.0 || edges.is_empty() {
            return;
        }
        let mat = &self.view.mul(mat);
        let a = f64::from(mat.a);
        let b = f64::from(mat.b);
        let c = f64::from(mat.c);
        let d = f64::from(mat.d);
        let tx = mat.tx as f64 / 20.0;
        let ty = mat.ty as f64 / 20.0;
        let mut screen: Vec<(f64, f64, f64, f64)> = Vec::with_capacity(edges.len());
        let mut min_y = f64::INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        let mut min_x = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        for e in edges {
            let GfxEdge::Line { x0, y0, x1, y1 } = *e;
            if !x0.is_finite() || !y0.is_finite() || !x1.is_finite() || !y1.is_finite() {
                continue;
            }
            let sx0 = a * x0 + c * y0 + tx;
            let sy0 = b * x0 + d * y0 + ty;
            let sx1 = a * x1 + c * y1 + tx;
            let sy1 = b * x1 + d * y1 + ty;
            min_y = min_y.min(sy0).min(sy1);
            max_y = max_y.max(sy0).max(sy1);
            min_x = min_x.min(sx0).min(sx1);
            max_x = max_x.max(sx0).max(sx1);
            screen.push((sx0, sy0, sx1, sy1));
        }
        if !min_x.is_finite() || !min_y.is_finite() {
            return;
        }
        let x0 = (min_x.floor() as i64).max(0) as usize;
        let y0 = (min_y.floor() as i64).max(0) as usize;
        let x1 = (max_x.ceil() as i64).min(self.width as i64).max(0) as usize;
        let y1 = (max_y.ceil() as i64).min(self.height as i64).max(0) as usize;
        if x0 >= x1 || y0 >= y1 {
            return;
        }
        let r = ((color >> 16) & 0xff) as u8;
        let g = ((color >> 8) & 0xff) as u8;
        let bl = (color & 0xff) as u8;
        let subs = 4usize;
        let mut crossings: Vec<f64> = Vec::new();
        let mut cov: Vec<f64> = vec![0.0; x1 - x0];
        for py in y0..y1 {
            cov.fill(0.0);
            for sub in 0..subs {
                let fy = py as f64 + (sub as f64 + 0.5) / subs as f64;
                crossings.clear();
                for &(sx0, sy0, sx1, sy1) in &screen {
                    let (lo, hi) = if sy0 <= sy1 { (sy0, sy1) } else { (sy1, sy0) };
                    if fy < lo || fy >= hi {
                        continue;
                    }
                    let t = (fy - sy0) / (sy1 - sy0);
                    let x = sx0 + (sx1 - sx0) * t;
                    if x.is_finite() {
                        crossings.push(x);
                    }
                }
                if crossings.len() < 2 {
                    continue;
                }
                crossings.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
                let mut i = 0;
                while i + 1 < crossings.len() {
                    let xa = crossings[i].max(x0 as f64);
                    let xb = crossings[i + 1].min(x1 as f64);
                    i += 2;
                    if xb <= xa {
                        continue;
                    }
                    let p0 = (xa.floor() as usize).clamp(x0, x1);
                    let p1 = (xb.ceil() as usize).clamp(x0, x1);
                    for px in p0..p1 {
                        let l = xa.max(px as f64);
                        let r = xb.min(px as f64 + 1.0);
                        if r > l {
                            cov[px - x0] += (r - l) / subs as f64;
                        }
                    }
                }
            }
            for px in x0..x1 {
                let c = cov[px - x0];
                if c > 0.0 {
                    self.blend(px, py, r, g, bl, alpha * c.min(1.0));
                }
            }
        }
    }

    fn draw_stroke(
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
        let mat = &self.view.mul(mat);
        let a = f64::from(mat.a);
        let b = f64::from(mat.b);
        let c = f64::from(mat.c);
        let d = f64::from(mat.d);
        let tx = mat.tx as f64 / 20.0;
        let ty = mat.ty as f64 / 20.0;
        let scale = ((a * a + b * b).sqrt() + (c * c + d * d).sqrt()) * 0.5;
        let half = (width * scale * 0.5).max(0.5);
        let r = ((color >> 16) & 0xff) as u8;
        let g = ((color >> 8) & 0xff) as u8;
        let bl = (color & 0xff) as u8;
        for e in edges {
            let GfxEdge::Line { x0, y0, x1, y1 } = *e;
            let sx0 = a * x0 + c * y0 + tx;
            let sy0 = b * x0 + d * y0 + ty;
            let sx1 = a * x1 + c * y1 + tx;
            let sy1 = b * x1 + d * y1 + ty;
            let minx = (sx0.min(sx1) - half).floor() as i64;
            let maxx = (sx0.max(sx1) + half).ceil() as i64;
            let miny = (sy0.min(sy1) - half).floor() as i64;
            let maxy = (sy0.max(sy1) + half).ceil() as i64;
            let px0 = minx.max(0) as usize;
            let py0 = miny.max(0) as usize;
            let px1 = maxx.min(self.width as i64).max(0) as usize;
            let py1 = maxy.min(self.height as i64).max(0) as usize;
            let dx = sx1 - sx0;
            let dy = sy1 - sy0;
            let len2 = dx * dx + dy * dy;
            for py in py0..py1 {
                let pyf = py as f64 + 0.5;
                for px in px0..px1 {
                    let pxf = px as f64 + 0.5;
                    let dist2 = if len2 <= 1e-12 {
                        (pxf - sx0).powi(2) + (pyf - sy0).powi(2)
                    } else {
                        let t = (((pxf - sx0) * dx + (pyf - sy0) * dy) / len2).clamp(0.0, 1.0);
                        let qx = sx0 + dx * t;
                        let qy = sy0 + dy * t;
                        (pxf - qx).powi(2) + (pyf - qy).powi(2)
                    };
                    if dist2 <= half * half {
                        self.blend(px, py, r, g, bl, alpha);
                    }
                }
            }
        }
    }

    fn blend(&mut self, x: usize, y: usize, r: u8, g: u8, b: u8, alpha: f64) {
        if x >= self.width || y >= self.height {
            return;
        }
        if let Some((x0, y0, x1, y1)) = self.clip_rect {
            if (x as i64) < x0 || (y as i64) < y0 || (x as i64) >= x1 || (y as i64) >= y1 {
                return;
            }
        }
        let i = (y * self.width + x) * 4;
        if i + 3 >= self.rgba.len() {
            return;
        }
        self.painted = true;
        let sa = alpha.clamp(0.0, 1.0);
        if sa >= 0.999 {
            self.rgba[i] = r;
            self.rgba[i + 1] = g;
            self.rgba[i + 2] = b;
            self.rgba[i + 3] = 255;
            return;
        }
        let inv = 1.0 - sa;
        let dr = self.rgba[i] as f64;
        let dg = self.rgba[i + 1] as f64;
        let db = self.rgba[i + 2] as f64;
        self.rgba[i] = (r as f64 * sa + dr * inv).round().clamp(0.0, 255.0) as u8;
        self.rgba[i + 1] = (g as f64 * sa + dg * inv).round().clamp(0.0, 255.0) as u8;
        self.rgba[i + 2] = (b as f64 * sa + db * inv).round().clamp(0.0, 255.0) as u8;
        self.rgba[i + 3] = 255;
    }
}
