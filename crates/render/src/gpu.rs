//! GPU renderer scene builder.
//!
//! Mirrors Ruffle's GPU path: vector outlines are tessellated on the CPU with
//! `lyon_tessellation` into triangles and submitted to WebGL2 (one draw call
//! per material / clip bracket, solid fills batched, gradients evaluated by a
//! fragment shader from their 257-entry ramp texture, bitmaps as textures,
//! clips as stencil masks).
//!
//! This module only builds the scene buffers; `web/app.js` owns the WebGL
//! context and replays the command stream. When WebGL2 is not available the
//! browser never enables GPU mode and the CPU scanline renderer is used.

use crate::display::DisplayList;
use crate::geom::{Matrix, SPoint, SRect, STransform};
use crate::shapes::{ColorDef, EdgeDef, ObjectCache, StrokeOutline, FILL_WINDING};
use lyon_tessellation::math::point;
use lyon_tessellation::path::Path;
use lyon_tessellation::{
    BuffersBuilder, FillOptions, FillRule, FillTessellator, FillVertex, LineCap, LineJoin,
    StrokeOptions, StrokeTessellator, StrokeVertex, VertexBuffers,
};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};

/// Monotonic scene id source so separate renderers/frontends (SWF player,
/// FlexDemo, rebuilt scenes) never collide in the JS upload cache.
static NEXT_SCENE_ID: AtomicU32 = AtomicU32::new(1);

/// Interleaved vertex uploaded to WebGL: position in canvas pixels plus
/// premultiplied RGBA (only used by solid fills).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GpuVertex {
    pub x: f32,
    pub y: f32,
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

/// Bitmap material entry (48 bytes, 12 x i32).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GpuBitmap {
    /// Stable key for the JS texture cache: address of the `BitmapData`.
    pub id: u32,
    pub width: u32,
    pub height: u32,
    pub clamp: u32,
    /// Pointer to `BitmapData::pixels` (packed 0xAARRGGBB u32).
    pub pixels: u32,
    /// Inverse fixed-point matrix (16.16): a, b, c, d, tx, ty.
    pub mat: [i32; 6],
    /// Bit 0: pixels are premultiplied ARGB (AVM2 BitmapData). Bits 1..:
    /// content hash used by the JS texture cache to detect pixel updates.
    pub flags: u32,
}

/// CPU-filtered display-object layer (16 bytes, 4 x u32): width, height,
/// pointer to premultiplied RGBA8 bytes, byte length.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct GpuLayer {
    pub width: u32,
    pub height: u32,
    pub ptr: u32,
    pub len: u32,
}

pub const CMD_STRIDE: usize = 8;
pub const CMD_SOLID: u32 = 0;
pub const CMD_GRADIENT: u32 = 1;
pub const CMD_BITMAP: u32 = 2;
pub const CMD_CLIP_PUSH: u32 = 3;
pub const CMD_CLIP_POP: u32 = 4;
/// Full-view textured quad drawing a CPU-filtered layer (`mat` = layer index).
pub const CMD_LAYER: u32 = 5;

/// Stride of the per-gradient parameter block (i32 words).
pub const GRAD_STRIDE: usize = 8;
/// Bytes per ramp: 257 RGBA entries.
pub const RAMP_BYTES: usize = 257 * 4;

pub struct GpuScene {
    pub view_w: usize,
    pub view_h: usize,
    pub bg: u32,
    pub scene_id: u32,
    pub vertices: Vec<GpuVertex>,
    pub indices: Vec<u32>,
    pub commands: Vec<u32>,
    /// Per gradient: [a, b, c, d, tx, ty, linear, 0].
    pub grad_params: Vec<i32>,
    /// Per gradient: 257 * RGBA premultiplied ramp bytes.
    pub ramps: Vec<u8>,
    pub bitmaps: Vec<GpuBitmap>,
    pub grad_count: usize,
    pub bitmap_count: usize,
    pub layers: Vec<GpuLayer>,
    pub layer_count: usize,
    layer_bytes: Vec<Vec<u8>>,
    /// Nested rectangular clip depth, used to allocate stencil bits.
    clip_depth: u32,
}

impl GpuScene {
    pub fn new() -> Self {
        Self {
            view_w: 0,
            view_h: 0,
            bg: 0xFF00_0000,
            scene_id: NEXT_SCENE_ID.fetch_add(1, Ordering::Relaxed),
            vertices: Vec::new(),
            indices: Vec::new(),
            commands: Vec::new(),
            grad_params: Vec::new(),
            ramps: Vec::new(),
            bitmaps: Vec::new(),
            grad_count: 0,
            bitmap_count: 0,
            layers: Vec::new(),
            layer_count: 0,
            layer_bytes: Vec::new(),
            clip_depth: 0,
        }
    }

    /// Begin building a new scene. Exposed so other frontends (e.g. Flex) can
    /// reuse the same GPU command buffers and WebGL2 shaders as the SWF player.
    pub fn begin_scene(&mut self, w: usize, h: usize, bg: u32) {
        self.reset(w, h, bg);
    }

    fn reset(&mut self, w: usize, h: usize, bg: u32) {
        self.view_w = w;
        self.view_h = h;
        self.bg = bg;
        self.scene_id = self.scene_id.wrapping_add(1);
        self.vertices.clear();
        self.indices.clear();
        self.commands.clear();
        self.grad_params.clear();
        self.ramps.clear();
        self.bitmaps.clear();
        self.grad_count = 0;
        self.bitmap_count = 0;
        self.layers.clear();
        self.layer_bytes.clear();
        self.layer_count = 0;
        self.clip_depth = 0;
    }

    fn push_cmd(&mut self, kind: u32, start: usize, count: usize, mat: u32, blend: u32) {
        if count == 0 && kind <= CMD_BITMAP {
            return;
        }
        if kind == CMD_SOLID {
            // Coalesce consecutive solid draws with the same blend mode.
            if let Some(last) = self.commands.len().checked_sub(CMD_STRIDE) {
                if self.commands[last] == CMD_SOLID && self.commands[last + 4] == blend {
                    let ls = self.commands[last + 1] as usize;
                    let lc = self.commands[last + 2] as usize;
                    if ls + lc == start {
                        self.commands[last + 2] = (lc + count) as u32;
                        return;
                    }
                }
            }
        }
        let base = self.commands.len();
        self.commands.resize(base + CMD_STRIDE, 0);
        self.commands[base] = kind;
        self.commands[base + 1] = start as u32;
        self.commands[base + 2] = count as u32;
        self.commands[base + 3] = mat;
        self.commands[base + 4] = blend;
    }

    fn add_gradient(&mut self, g: &crate::shapes::GradInfo) -> u32 {
        let idx = self.grad_count;
        self.grad_count += 1;
        let m = &g.inv_mat;
        self.grad_params.extend_from_slice(&[
            m.a, m.b, m.c, m.d, m.tx, m.ty, if g.grad_style == 16 { 1 } else { 0 }, 0,
        ]);
        for c in &g.ramp {
            self.ramps.extend_from_slice(&[c.r, c.g, c.b, c.a]);
        }
        // Guard against short ramps (should always be 257 entries).
        while self.ramps.len() < (idx + 1) * RAMP_BYTES {
            self.ramps.push(0);
        }
        idx as u32
    }

    fn add_layer(&mut self, width: u32, height: u32, data: Vec<u8>) -> u32 {
        let idx = self.layers.len() as u32;
        let ptr = data.as_ptr() as usize as u32;
        let len = data.len() as u32;
        self.layer_bytes.push(data);
        self.layers.push(GpuLayer { width, height, ptr, len });
        self.layer_count = self.layers.len();
        idx
    }

    /// Emit a full-view textured quad for a filtered layer with blend mode.
    fn add_layer_quad(&mut self, w: f32, h: f32, layer: u32, blend: u32) {
        let start = self.vertices.len();
        for &(x, y) in &[
            (0.0, 0.0),
            (w, 0.0),
            (w, h),
            (0.0, 0.0),
            (w, h),
            (0.0, h),
        ] {
            self.vertices.push(GpuVertex { x, y, r: 255, g: 255, b: 255, a: 255 });
        }
        self.push_cmd(CMD_LAYER, start, 6, layer, blend);
    }

    fn add_bitmap(&mut self, bm: &crate::shapes::BmInfo) -> u32 {
        let idx = self.bitmap_count;
        self.bitmap_count += 1;
        let m = &bm.inv_mat;
        let bd = &bm.bitmap;
        let clamp = if bm.bits_style == 0x41 || bm.bits_style == 0x43 { 1 } else { 0 };
        self.bitmaps.push(GpuBitmap {
            id: Rc::as_ptr(bd) as usize as u32,
            width: bd.width as u32,
            height: bd.height as u32,
            clamp,
            pixels: bd.pixels.as_ptr() as usize as u32,
            mat: [m.a, m.b, m.c, m.d, m.tx, m.ty],
            flags: 0,
        });
        idx as u32
    }

    /// Append a solid-colour tessellated path. Returns true when geometry was
    /// emitted. Used by the AVM2 dynamic display-object GPU renderer.
    pub fn add_solid_path(
        &mut self,
        tess: &mut FillTessellator,
        path: &Path,
        rule: FillRule,
        color: [u8; 4],
        blend: u32,
    ) -> bool {
        if path.as_slice().is_empty() {
            return false;
        }
        let (start, count) = tessellate_path(
            tess,
            path,
            rule,
            &mut self.vertices,
            &mut self.indices,
            color,
        );
        if count == 0 {
            return false;
        }
        self.push_cmd(CMD_SOLID, start, count, 0, blend);
        true
    }

    /// Append a stroked path with round caps and joins, tessellated on the CPU.
    pub fn add_stroke_path(
        &mut self,
        tess: &mut StrokeTessellator,
        path: &Path,
        width: f32,
        color: [u8; 4],
        blend: u32,
    ) -> bool {
        let mut vb: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
        let opts = StrokeOptions::tolerance(0.25)
            .with_line_width(width.max(0.01))
            .with_line_cap(LineCap::Round)
            .with_line_join(LineJoin::Round);
        let mut builder = BuffersBuilder::new(&mut vb, |v: StrokeVertex| {
            let p = v.position();
            [p.x, p.y]
        });
        if tess.tessellate_path(path, &opts, &mut builder).is_err() {
            return false;
        }
        if vb.indices.is_empty() {
            return false;
        }
        let start = self.indices.len();
        let base = self.vertices.len() as u32;
        self.vertices.reserve(vb.vertices.len());
        for p in &vb.vertices {
            self.vertices.push(GpuVertex {
                x: p[0],
                y: p[1],
                r: color[0],
                g: color[1],
                b: color[2],
                a: color[3],
            });
        }
        self.indices.reserve(vb.indices.len());
        for &i in &vb.indices {
            self.indices.push(base + i);
        }
        self.push_cmd(CMD_SOLID, start, vb.indices.len(), 0, blend);
        true
    }

    /// Append a textured quad for an AVM2 Bitmap. corners are in screen
    /// pixels (top-left, top-right, bottom-right, bottom-left). imat is the
    /// screen-pixel to bitmap-texel transform in 16.16 fixed point. flags bit
    /// 0 marks premultiplied pixels, bits 1.. carry a content hash.
    pub fn add_bitmap_quad(
        &mut self,
        bm_id: u32,
        width: u32,
        height: u32,
        flags: u32,
        pixels: *const u32,
        imat: [i32; 6],
        corners: [(f32, f32); 4],
        color: [u8; 4],
        blend: u32,
    ) -> bool {
        if width == 0 || height == 0 {
            return false;
        }
        let idx = self.bitmap_count;
        self.bitmap_count += 1;
        self.bitmaps.push(GpuBitmap {
            id: bm_id,
            width,
            height,
            clamp: 1,
            pixels: pixels as usize as u32,
            mat: imat,
            flags,
        });
        let base = self.vertices.len() as u32;
        for &(x, y) in &corners {
            self.vertices.push(GpuVertex {
                x,
                y,
                r: color[0],
                g: color[1],
                b: color[2],
                a: color[3],
            });
        }
        let start = self.indices.len();
        self.indices
            .extend_from_slice(&[base, base + 1, base + 2, base, base + 2, base + 3]);
        self.push_cmd(CMD_BITMAP, start, 6, idx as u32, blend);
        true
    }

    /// Push a rectangular stencil clip using depth bit bit.
    pub fn push_clip_rect(&mut self, rect: (f32, f32, f32, f32), bit: u32) {
        if bit == 0 {
            return;
        }
        let (x0, y0, x1, y1) = rect;
        let vbase = self.vertices.len() as u32;
        for &(x, y) in &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)] {
            self.vertices.push(GpuVertex {
                x,
                y,
                r: 255,
                g: 255,
                b: 255,
                a: 255,
            });
        }
        let start = self.indices.len();
        self.indices
            .extend_from_slice(&[vbase, vbase + 1, vbase + 2, vbase, vbase + 2, vbase + 3]);
        let base = self.commands.len();
        self.commands.resize(base + CMD_STRIDE, 0);
        self.commands[base] = CMD_CLIP_PUSH;
        self.commands[base + 1] = start as u32;
        self.commands[base + 2] = 6;
        self.commands[base + 3] = bit;
    }

    /// Pop the stencil clip at depth bit bit.
    pub fn pop_clip(&mut self, bit: u32) {
        if bit == 0 {
            return;
        }
        let base = self.commands.len();
        self.commands.resize(base + CMD_STRIDE, 0);
        self.commands[base] = CMD_CLIP_POP;
        self.commands[base + 3] = bit;
    }
}

/// A directed edge ready for contour reconstruction.
#[derive(Clone, Copy)]
struct DirEdge {
    s: (i32, i32),
    c: (i32, i32),
    e: (i32, i32),
    line: bool,
}

fn directed(e: &EdgeDef) -> DirEdge {
    let (s, e2) = if e.dir >= 0 { (e.a1, e.a2) } else { (e.a2, e.a1) };
    DirEdge {
        s: (s.x, s.y),
        c: (e.ctrl.x, e.ctrl.y),
        e: (e2.x, e2.y),
        line: e.is_line,
    }
}

/// Reconstruct closed contours from a set of directed edges.
///
/// Edges are grouped by the source contour they were emitted from (fill path
/// or stroke). Within a contour, horizontal edges were dropped by `add_curve`,
/// so consecutive non-horizontal edges are bridged with a horizontal line when
/// their y coordinates match; otherwise exact endpoint equality chains them.
/// Each contour is closed independently, so unrelated contours that happen to
/// share an endpoint or a scanline are never stitched together.
fn build_path(edges: &[&EdgeDef], scale: f32) -> Path {
    let dirs: Vec<DirEdge> = edges.iter().map(|e| directed(e)).collect();
    let mut groups: Vec<Vec<usize>> = Vec::new();
    let mut gmap: HashMap<u32, usize> = HashMap::new();
    for (i, e) in edges.iter().enumerate() {
        let gi = *gmap.entry(e.contour).or_insert_with(|| {
            groups.push(Vec::new());
            groups.len() - 1
        });
        groups[gi].push(i);
    }
    let mut pb = Path::builder();
    let px = |x: i32, y: i32| point(x as f32 * scale, y as f32 * scale);

    for group in &groups {
        let m = group.len();
        let mut used = vec![false; m];
        for l0 in 0..m {
            if used[l0] {
                continue;
            }
            let first = dirs[group[l0]];
            pb.begin(px(first.s.0, first.s.1));
            let mut sub_start = first.s;
            let mut cur = first.s;
            let mut closed = false;
            let mut li = Some(l0);
            while let Some(lj) = li {
                let d = dirs[group[lj]];
                if d.s != cur {
                    if d.s.1 == cur.1 {
                        pb.line_to(px(d.s.0, d.s.1));
                    } else {
                        // Disconnected chain inside one contour: close and start
                        // a fresh subpath.
                        pb.end(true);
                        pb.begin(px(d.s.0, d.s.1));
                        sub_start = d.s;
                    }
                }
                if d.line {
                    pb.line_to(px(d.e.0, d.e.1));
                } else {
                    pb.quadratic_bezier_to(px(d.c.0, d.c.1), px(d.e.0, d.e.1));
                }
                used[lj] = true;
                cur = d.e;
                if cur == sub_start {
                    closed = true;
                    li = None;
                    continue;
                }
                // Prefer an exactly connected edge, scanning forward from the
                // current edge first (fill paths are emitted in path order).
                let mut found: Option<usize> = None;
                for step in 1..m {
                    let k = (lj + step) % m;
                    if !used[k] && dirs[group[k]].s == cur {
                        found = Some(k);
                        break;
                    }
                }
                if found.is_none() {
                    // Horizontal bridge for a dropped horizontal edge: nearest
                    // start on the same scanline within this contour.
                    let mut best: Option<(i64, usize)> = None;
                    for step in 1..=m {
                        let k = (lj + step) % m;
                        if used[k] {
                            continue;
                        }
                        let s = dirs[group[k]].s;
                        if s.1 == cur.1 {
                            let dx = (s.0 as i64 - cur.0 as i64).abs();
                            if best.map_or(true, |(bd, _)| dx < bd) {
                                best = Some((dx, k));
                            }
                        }
                    }
                    found = best.map(|(_, k)| k);
                }
                li = found;
            }
            if !closed && cur.1 != sub_start.1 {
                // Open fill contour (part of its boundary was drawn with a
                // toggling FILL_EDGE style that the rasterizer cancels out).
                // The scanline rasterizer's even-odd parity then extends to
                // +infinity on the right; emulate that by closing through a
                // far-right vertical ray outside the viewport.
                pb.line_to(point(1.0e6, cur.1 as f32 * scale));
                pb.line_to(point(1.0e6, sub_start.1 as f32 * scale));
            }
            pb.end(true);
        }
    }
    pb.build()
}

fn solid_rgba(c: &ColorDef) -> [u8; 4] {
    let r = ((c.pat1 >> 16) & 0xFF) as u8;
    let g = (c.pat2 & 0xFF) as u8;
    let b = (c.pat1 & 0xFF) as u8;
    let a = ((c.argb >> 24) & 0xFF) as u8;
    [r, g, b, a]
}

/// Build the fill path from a list of stroke outline polygons. Every outline
/// is a closed directed polygon recorded by `Stroker` (including horizontal
/// segments), so segments chain by exact endpoint.
fn build_stroke_path(outlines: &[&StrokeOutline], scale: f32) -> Path {
    let mut pb = Path::builder();
    let px = |p: SPoint| point(p.x as f32 * scale, p.y as f32 * scale);
    for o in outlines {
        let segs = &o.segs;
        let m = segs.len();
        if m == 0 {
            continue;
        }
        let mut used = vec![false; m];
        for i0 in 0..m {
            if used[i0] {
                continue;
            }
            pb.begin(px(segs[i0].s));
            let mut cur = segs[i0].s;
            let mut li = Some(i0);
            while let Some(i) = li {
                let sgm = segs[i];
                if sgm.s != cur {
                    if sgm.s.y == cur.y {
                        pb.line_to(px(sgm.s));
                    } else {
                        pb.end(true);
                        pb.begin(px(sgm.s));
                    }
                }
                if sgm.is_line {
                    pb.line_to(px(sgm.e));
                } else {
                    pb.quadratic_bezier_to(px(sgm.ctrl), px(sgm.e));
                }
                used[i] = true;
                cur = sgm.e;
                if cur == segs[i0].s {
                    li = None;
                    continue;
                }
                let mut found = None;
                for step in 1..m {
                    let k = (i + step) % m;
                    if !used[k] && segs[k].s == cur {
                        found = Some(k);
                        break;
                    }
                }
                if found.is_none() {
                    // Tolerate tiny rounding gaps: nearest same-scanline start.
                    let mut best: Option<(i64, usize)> = None;
                    for step in 1..m {
                        let k = (i + step) % m;
                        if used[k] {
                            continue;
                        }
                        let s = segs[k].s;
                        if s.y == cur.y {
                            let dx = (s.x as i64 - cur.x as i64).abs();
                            if best.map_or(true, |(bd, _)| dx < bd) {
                                best = Some((dx, k));
                            }
                        }
                    }
                    found = best.map(|(_, k)| k);
                }
                li = found;
            }
            pb.end(true);
        }
    }
    pb.build()
}

fn tessellate_path(
    tess: &mut FillTessellator,
    path: &Path,
    rule: FillRule,
    verts: &mut Vec<GpuVertex>,
    indices: &mut Vec<u32>,
    color: [u8; 4],
) -> (usize, usize) {
    let mut vb: VertexBuffers<[f32; 2], u32> = VertexBuffers::new();
    let opts = FillOptions::tolerance(0.25).with_fill_rule(rule);
    let mut builder = BuffersBuilder::new(&mut vb, |v: FillVertex| {
        let p = v.position();
        [p.x, p.y]
    });
    if tess.tessellate_path(path, &opts, &mut builder).is_err() {
        return (0, 0);
    }
    let start_index = indices.len();
    let base = verts.len() as u32;
    verts.reserve(vb.vertices.len());
    for p in &vb.vertices {
        verts.push(GpuVertex { x: p[0], y: p[1], r: color[0], g: color[1], b: color[2], a: color[3] });
    }
    indices.reserve(vb.indices.len());
    for &i in &vb.indices {
        indices.push(base + i);
    }
    (start_index, indices.len() - start_index)
}

fn tessellate(
    tess: &mut FillTessellator,
    edges: &[&EdgeDef],
    scale: f32,
    rule: FillRule,
    verts: &mut Vec<GpuVertex>,
    indices: &mut Vec<u32>,
    color: [u8; 4],
) -> (usize, usize) {
    if edges.is_empty() {
        return (0, 0);
    }
    let path = build_path(edges, scale);
    tessellate_path(tess, &path, rule, verts, indices, color)
}

fn add_cache_to_scene(
    scene: &mut GpuScene,
    tess: &mut FillTessellator,
    cache: &ObjectCache,
    hr: i32,
    blend_mode: u32,
) {
    if cache.edges.is_empty() || cache.colors.is_empty() {
        return;
    }
    let scale = 1.0 / hr.max(1) as f32;
    let mut order: Vec<usize> = (0..cache.colors.len())
        .filter(|&i| cache.colors[i].color_type != 3)
        .collect();
    order.sort_by_key(|&i| cache.colors[i].order);

    for ci in order {
        let c = &cache.colors[ci];
        // Fully transparent solid fills have no visible effect.
        if c.color_type == 0 && (c.argb >> 24) == 0 {
            continue;
        }
        let mut edges: Vec<&EdgeDef> = Vec::new();
        let mut winding = false;
        for e in &cache.edges {
            // Stroke edges are tessellated from the recorded outline polygons
            // below; only fill edges are reconstructed here.
            if e.is_stroke {
                continue;
            }
            let hit = e.color1 == Some(ci) || e.color2 == Some(ci);
            if hit {
                // FILL_EDGE toggles both colors on every edge. When both colors
                // resolve to the same ColorDef the two toggles cancel out in
                // the CPU rasterizer (the shape's fill is invisible); skip it.
                if e.fill_rule == crate::shapes::FILL_EDGE && e.color1 == e.color2 {
                    continue;
                }
                if e.fill_rule == FILL_WINDING {
                    winding = true;
                }
                edges.push(e);
            }
        }
        let vcolor = if c.color_type == 0 { solid_rgba(c) } else { [255, 255, 255, 255] };
        let mut any = false;
        if !edges.is_empty() {
            let rule = if winding { FillRule::NonZero } else { FillRule::EvenOdd };
            let (start, count) = tessellate(
                tess,
                &edges,
                scale,
                rule,
                &mut scene.vertices,
                &mut scene.indices,
                vcolor,
            );
            if count != 0 {
                any = true;
                match c.color_type {
                    0 => scene.push_cmd(CMD_SOLID, start, count, 0, blend_mode),
                    1 => {
                        if let Some(g) = &c.grad {
                            let mat = scene.add_gradient(g);
                            scene.push_cmd(CMD_GRADIENT, start, count, mat, blend_mode);
                        }
                    }
                    2 => {
                        if let Some(bm) = &c.bm {
                            let mat = scene.add_bitmap(bm);
                            scene.push_cmd(CMD_BITMAP, start, count, mat, blend_mode);
                        }
                    }
                    _ => {}
                }
            }
        }
        // Solid strokes of this color from their full outline polygons.
        if c.color_type == 0 {
            let outlines: Vec<&StrokeOutline> = cache
                .strokes
                .iter()
                .filter(|o| o.color == Some(ci) && !o.segs.is_empty())
                .collect();
            if !outlines.is_empty() {
                let path = build_stroke_path(&outlines, scale);
                let (start, count) = tessellate_path(
                    tess,
                    &path,
                    FillRule::NonZero,
                    &mut scene.vertices,
                    &mut scene.indices,
                    vcolor,
                );
                if count != 0 {
                    any = true;
                    scene.push_cmd(CMD_SOLID, start, count, 0, blend_mode);
                }
            }
        }
        let _ = any;
    }
}

fn clip_mask_edges(cache: &ObjectCache) -> Vec<&EdgeDef> {
    let mut clip_colors: Vec<usize> = (0..cache.colors.len())
        .filter(|&i| cache.colors[i].color_type == 3)
        .collect();
    if clip_colors.is_empty() {
        // Fall back to all edges if the clipper cache was not marked as clip.
        return cache.edges.iter().collect();
    }
    clip_colors.clear();
    let mut out = Vec::new();
    for e in &cache.edges {
        let hit = e
            .color1
            .map_or(false, |i| i < cache.colors.len() && cache.colors[i].color_type == 3)
            || e.color2
                .map_or(false, |i| i < cache.colors.len() && cache.colors[i].color_type == 3);
        if hit {
            out.push(e);
        }
    }
    out
}

fn rect_intersects(a: &SRect, b: &SRect) -> bool {
    !a.is_empty() && !b.is_empty() && a.xmin < b.xmax && b.xmin < a.xmax && a.ymin < b.ymax && b.ymin < a.ymax
}

fn skip_clip_bracket(d: &DisplayList, idx: usize) -> Option<usize> {
    let cd = d.objects[idx].clip_depth;
    let mut c = d.objects[idx].above;
    while let Some(ci) = c {
        if !d.objects[ci].alive {
            c = d.objects[ci].above;
            continue;
        }
        if d.objects[ci].depth > cd {
            return Some(ci);
        }
        c = d.objects[ci].above;
    }
    None
}

struct Builder {
    hr: i32,
    view: SRect,
    tess: FillTessellator,
}

impl Builder {
    fn paint_object(&mut self, d: &mut DisplayList, scene: &mut GpuScene, idx: usize, x: &STransform) {
        if !d.objects[idx].alive || !d.objects[idx].visible {
            return;
        }
        if !d.objects[idx].filters.is_empty() {
            let blend = match d.objects[idx].blend_mode {
                1 => 0u32,
                b => b as u32,
            };
            if let Some((w, h, data)) =
                d.render_filtered_layer(idx, x, d.view_w, d.view_h, d.antialias)
            {
                let layer = scene.add_layer(w, h, data);
                scene.add_layer_quad(d.view_w as f32, d.view_h as f32, layer, blend);
            }
            return;
        }
        let mut xx = *x;
        xx.concat(&d.objects[idx].xform);
        d.build_edges(idx, &xx);
        {
            let obj = &d.objects[idx];
            if let Some(cache) = &obj.cache {
                if rect_intersects(&obj.dev_bounds, &self.view) {
                    let blend = match obj.blend_mode {
                        1 => 0,
                        b => b as u32,
                    };
                    add_cache_to_scene(scene, &mut self.tess, cache, self.hr, blend);
                }
            }
        }
        let mut child = d.objects[idx].bottom_child;
        while let Some(ci) = child {
            if !d.objects[ci].alive {
                child = d.objects[ci].above;
                continue;
            }
            if d.objects[ci].clip_depth > 0 {
                let mut cx = xx;
                cx.concat(&d.objects[ci].xform);
                d.build_edges(ci, &cx);
                if !rect_intersects(&d.objects[ci].dev_bounds, &self.view) {
                    child = skip_clip_bracket(d, ci);
                } else {
                    child = self.paint_clip_bracket(d, scene, ci, &xx, 0);
                }
            } else {
                self.paint_object(d, scene, ci, &xx);
                child = d.objects[ci].above;
            }
        }
    }

    fn paint_clip_bracket(
        &mut self,
        d: &mut DisplayList,
        scene: &mut GpuScene,
        idx: usize,
        parent_x: &STransform,
        depth: usize,
    ) -> Option<usize> {
        let mut xx = *parent_x;
        xx.concat(&d.objects[idx].xform);
        d.build_edges(idx, &xx);
        let clip_depth = d.objects[idx].clip_depth;

        let bit: u32 = if depth < 8 { 1u32 << depth } else { 0 };
        if bit != 0 {
            let scale = 1.0 / self.hr.max(1) as f32;
            let (start, count) = {
                let cache = d.objects[idx].cache.as_ref();
                if let Some(cache) = cache {
                    let edges = clip_mask_edges(cache);
                    tessellate(
                        &mut self.tess,
                        &edges,
                        scale,
                        FillRule::NonZero,
                        &mut scene.vertices,
                        &mut scene.indices,
                        [255, 255, 255, 255],
                    )
                } else {
                    (0, 0)
                }
            };
            // Always emit the push, even with empty geometry: an empty mask
            // means the clipped children must not be drawn.
            let base = scene.commands.len();
            scene.commands.resize(base + CMD_STRIDE, 0);
            scene.commands[base] = CMD_CLIP_PUSH;
            scene.commands[base + 1] = start as u32;
            scene.commands[base + 2] = count as u32;
            scene.commands[base + 3] = bit;
        }

        let mut child = d.objects[idx].above;
        while let Some(ci) = child {
            if !d.objects[ci].alive {
                child = d.objects[ci].above;
                continue;
            }
            if d.objects[ci].depth > clip_depth {
                break;
            }
            if d.objects[ci].clip_depth > 0 {
                let mut cx = xx;
                cx.concat(&d.objects[ci].xform);
                d.build_edges(ci, &cx);
                if !rect_intersects(&d.objects[ci].dev_bounds, &self.view) {
                    child = skip_clip_bracket(d, ci);
                } else {
                    child = self.paint_clip_bracket(d, scene, ci, &xx, depth + 1);
                }
            } else {
                self.paint_object(d, scene, ci, &xx);
                child = d.objects[ci].above;
            }
        }

        if bit != 0 {
            let base = scene.commands.len();
            scene.commands.resize(base + CMD_STRIDE, 0);
            scene.commands[base] = CMD_CLIP_POP;
            scene.commands[base + 3] = bit;
        }
        child
    }
}

/// Append a prebuilt object cache (shapes/text) to a scene using the same
/// tessellation and batching rules as the SWF GPU renderer. Used by the Flex
/// GPU backend to reuse `rustflash-render`'s WebGL2 command stream.
pub fn append_cache_to_scene(scene: &mut GpuScene, cache: &ObjectCache, hr: i32, blend_mode: u32) {
    if cache.edges.is_empty() || cache.colors.is_empty() {
        return;
    }
    let clip = cache.clip_rect.map(|(x0, y0, x1, y1)| {
        let scale = 1.0 / hr.max(1) as f32;
        (x0 * scale, y0 * scale, x1 * scale, y1 * scale)
    });
    let clip_bit = if let Some(rect) = clip {
        let bit = 1u32 << (scene.clip_depth & 7);
        scene.clip_depth += 1;
        scene.push_clip_rect(rect, bit);
        bit
    } else {
        0
    };
    let mut tess = FillTessellator::new();
    add_cache_to_scene(scene, &mut tess, cache, hr, blend_mode);
    if clip_bit != 0 {
        scene.pop_clip(clip_bit);
        scene.clip_depth -= 1;
    }
}

/// Build the GPU scene for the current display list state.
pub fn build_scene(d: &mut DisplayList, scene: &mut GpuScene) {
    scene.reset(d.view_w, d.view_h, d.bg);
    let hr = d.hr();
    let view = SRect::new(0, 0, d.view_w as i32 * hr, d.view_h as i32 * hr);
    let cam = d.camera;
    let mut b = Builder { hr, view, tess: FillTessellator::new() };
    b.paint_object(d, scene, d.root, &cam);
}

// Keep Matrix referenced so the fixed-point conversion stays documented in
// one place (the shader reconstructs `Matrix::transform_point` directly from
// the raw fixed-point fields exported in `GpuBitmap::mat` / grad_params).
#[allow(dead_code)]
fn matrix_fields(m: &Matrix) -> [i32; 6] {
    [m.a, m.b, m.c, m.d, m.tx, m.ty]
}
