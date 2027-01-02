//! Scanline rasterizer: a port of the C# `CRaster` / `RColor` / `REdge` /
//! `RActiveEdge` pipeline (4x4 sub-pixel anti-aliasing, winding / even-odd /
//! edge fill rules, alpha compositing, gradients, bitmaps, clipping).

use crate::geom::SRect;
use crate::shapes::{
    BmInfo, ColorDef, EdgeDef, GradInfo, ObjectCache, FILL_EDGE, FILL_EVEN_ODD, FILL_WINDING,
};
use std::rc::Rc;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ClipRef {
    One,
    Color(usize),
}

/// A pre-rendered device-resolution RGBA layer (used by display filters).
/// `pixels` hold `0xAARRGGBB` with premultiplied RGB channels.
pub struct RasterImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u32>,
}

struct RColorState {
    order: u32,
    next_active: Option<usize>,
    clipped_by: Option<ClipRef>,
    transparent: bool,
    visible: i32,
    color_type: u8,
    argb: u32,
    sa: u8,
    pat1: u32,
    pat2: u32,
    grad: Option<Rc<GradInfo>>,
    bm: Option<Rc<BmInfo>>,
    img: Option<Rc<RasterImage>>,
    /// SWF blend mode byte (0 = normal, 2 = layer, 3..=14 as in Ruffle).
    blend_mode: u8,
}

#[inline]
fn is_normal_blend(mode: u8) -> bool {
    matches!(mode, 0 | 1 | 2)
}

/// Per-channel blend function matching Ruffle's `render/wgpu/shaders/blend`.
#[inline]
fn blend_channel(mode: u8, s: i32, d: i32) -> i32 {
    let s = s.clamp(0, 255);
    let d = d.clamp(0, 255);
    let v = match mode {
        3 => (s * d + 127) / 255,
        4 => s + d - (s * d + 127) / 255,
        5 => s.max(d),
        6 => s.min(d),
        7 => (d - s).abs(),
        10 => 255 - d,
        13 => {
            if d * 2 <= 255 {
                (2 * s * d + 127) / 255
            } else {
                255 - (2 * (255 - d) * (255 - s) + 127) / 255
            }
        }
        14 => {
            if s * 2 <= 255 {
                (2 * s * d + 127) / 255
            } else {
                255 - (2 * (255 - d) * (255 - s) + 127) / 255
            }
        }
        _ => (s * d + 127) / 255,
    };
    v.clamp(0, 255)
}

/// Apply a non-normal blend layer (`q1/q2` premultiplied source, `sa = 255 - alpha`)
/// over an opaque premultiplied destination (`p1/p2`). Returns saturated
/// premultiplied channels packed as (red/blue, green).
#[inline]
fn blend_layer(mode: u8, q1: u32, q2: u32, sa: u8, p1: u32, p2: u32) -> (u32, u32) {
    let alpha = 255 - sa as i32;
    if alpha == 0 {
        return (p1, p2);
    }
    let d = [
        ((p1 >> 16) & 0xFF) as i32,
        ((p1 & 0xFF) as i32),
        (p2 & 0xFF) as i32,
    ];
    let q = [
        ((q1 >> 16) & 0xFF) as i32,
        ((q1 & 0xFF) as i32),
        (q2 & 0xFF) as i32,
    ];
    let mut out = [0i32; 3];
    match mode {
        // Add / subtract operate on premultiplied source over the backdrop.
        8 => {
            for c in 0..3 {
                out[c] = (d[c] + q[c]).clamp(0, 255);
            }
        }
        9 => {
            for c in 0..3 {
                out[c] = (d[c] - q[c]).clamp(0, 255);
            }
        }
        // Alpha / erase scale the backdrop by the source alpha (Ruffle wgsl).
        11 => {
            for c in 0..3 {
                out[c] = (d[c] * alpha + 127) / 255;
            }
        }
        12 => {
            for c in 0..3 {
                out[c] = (d[c] * (255 - alpha) + 127) / 255;
            }
        }
        _ => {
            let back = 255 - alpha;
            for c in 0..3 {
                let s = ((q[c] * 255 + alpha / 2) / alpha).clamp(0, 255);
                let b = blend_channel(mode, s, d[c]);
                out[c] = (d[c] * back + alpha * b + 127) / 255;
            }
        }
    }
    let p1 = ((out[0] as u32) << 16) | (out[1] as u32);
    let p2 = out[2] as u32;
    (p1, p2)
}

impl RColorState {
    /// Returns the premultiplied (red/blue, green) pattern and the inverse
    /// alpha complement (`sa` = 255 - alpha) at device pixel (x, y).
    /// Gradients carry per-pixel alpha in their color ramp, so `sa` must be
    /// sampled per pixel for correct source-over compositing.
    fn calc_color_sa(&self, x: i32, y: i32) -> (u32, u32, u8) {
        match self.color_type {
            0 => (self.pat1, self.pat2, self.sa),
            1 => {
                if let Some(g) = &self.grad {
                    let mut pt = crate::geom::SPoint::new(x.wrapping_shl(8), y.wrapping_shl(8));
                    pt = g.inv_mat.transform_point(pt);
                    let mut intensity: i32;
                    if g.grad_style == 16 {
                        intensity = (pt.x >> 15) + 128;
                    } else {
                        intensity = pt.length() >> 14;
                    }
                    if intensity > 256 { intensity = 256; } else if intensity < 0 { intensity = 0; }
                    let a = g.ramp[intensity as usize];
                    return ((((a.r as u32) << 16) | (a.b as u32)), a.g as u32, 255u8.wrapping_sub(a.a));
                }
                (0, 0, 255)
            }
            2 => {
                if let Some(b) = &self.bm {
                    let mut pt = crate::geom::SPoint::new(x.wrapping_shl(16), y.wrapping_shl(16));
                    pt = b.inv_mat.transform_point(pt);
                    let (q1, q2, a) = b.get_pixel_alpha(pt.x >> 16, pt.y >> 16);
                    let sa = (((255u32 - a as u32) * self.sa as u32 + 127) / 255) as u8;
                    if a < 255 {
                        // 与 ColorDef::solid 一致：低 alpha 颜色以预乘形式存入光栅栈。
                        let f = a as u32 + 1;
                        let pr = ((((q1 >> 16) & 0xFF) * f) >> 8) & 0xFF;
                        let pb = ((q1 & 0xFF) * f >> 8) & 0xFF;
                        let pg = ((q2 & 0xFF) * f >> 8) & 0xFF;
                        return (((pr << 16) | pb), pg, sa);
                    }
                    return (q1, q2, sa);
                }
                (0, 0, 255)
            }
            4 => {
                if let Some(im) = &self.img {
                    if x >= 0 && y >= 0 && (x as u32) < im.width && (y as u32) < im.height {
                        let px = im.pixels[(y as u32 * im.width + x as u32) as usize];
                        let r = (px >> 16) & 0xFF;
                        let g = (px >> 8) & 0xFF;
                        let b = px & 0xFF;
                        let a = (px >> 24) & 0xFF;
                        return (((r << 16) | b), g, 255u8.wrapping_sub(a as u8));
                    }
                }
                (0, 0, 255)
            }
            _ => (0, 0, 255),
        }
    }
    fn calc_color(&self, x: i32, y: i32) -> (u32, u32) {
        let (p1, p2, _) = self.calc_color_sa(x, y);
        (p1, p2)
    }
}

struct RasterEdge {
    a1x: i32,
    a1y: i32,
    cx: i32,
    cy: i32,
    a2x: i32,
    a2y: i32,
    is_line: bool,
    fill_rule: u8,
    dir: i8,
    color1: usize,
    color2: Option<usize>,
    next_active: Option<usize>,
}

#[derive(Clone, Copy)]
struct ActiveEdge {
    x: i32,
    ymax: i32,
    dx: i32,
    dy: i32,
    d2x: i32,
    d2y: i32,
    xl: i32,
    yl: i32,
    step_limit: i32,
    color1: usize,
    color2: Option<usize>,
    dir: i32,
    is_line: bool,
    fill: u8,
}

impl ActiveEdge {
    fn init(e: &RasterEdge, y: i32) -> ActiveEdge {
        let mut a = ActiveEdge {
            x: 0,
            ymax: e.a2y,
            dx: 0,
            dy: 0,
            d2x: 0,
            d2y: 0,
            xl: 0,
            yl: 0,
            step_limit: 0,
            color1: e.color1,
            color2: e.color2,
            dir: e.dir as i32,
            is_line: e.is_line,
            fill: e.fill_rule,
        };
        if e.is_line {
            let dx = e.a2x.wrapping_sub(e.a1x);
            let dy = e.a2y.wrapping_sub(e.a1y);
            if dy == 0 {
                a.dx = 0;
                a.xl = e.a1x.wrapping_shl(16);
                a.x = (a.xl.wrapping_add(0x8000)) >> 16;
                a.ymax = e.a2y;
                return a;
            }
            a.dx = (((dx as i64) << 16) / (dy as i64)) as i32;
            a.xl = e.a1x.wrapping_shl(16);
            let dy_off = y.wrapping_sub(e.a1y);
            if dy_off != 0 {
                a.xl = a.xl.wrapping_add(a.dx.wrapping_mul(dy_off));
            }
            a.x = (a.xl.wrapping_add(0x8000)) >> 16;
        } else {
            let ax = e.a1x.wrapping_sub(e.cx.wrapping_shl(1)).wrapping_add(e.a2x);
            let bx = e.cx.wrapping_sub(e.a1x).wrapping_shl(1);
            let ay = e.a1y.wrapping_sub(e.cy.wrapping_shl(1)).wrapping_add(e.a2y);
            let by = e.cy.wrapping_sub(e.a1y).wrapping_shl(1);
            a.step_limit = e.a2y.wrapping_sub(e.a1y).wrapping_shl(1);
            let dt = if a.step_limit > 0 { ((1i64 << 24) / a.step_limit as i64) as i32 } else { 0 };
            let d2t = (((dt as i64) * (dt as i64)) >> 24) as i32;
            a.dx = bx.wrapping_mul(dt);
            a.d2x = (ax.wrapping_shl(1)).wrapping_mul(d2t);
            a.dy = by.wrapping_mul(dt);
            a.d2y = (ay.wrapping_shl(1)).wrapping_mul(d2t);
            a.xl = e.a1x.wrapping_shl(16);
            a.yl = e.a1y.wrapping_shl(16);
            a.x = e.a1x;
            if y > e.a1y {
                // Replay the row-by-row stepping the full-frame path would
                // have done, so a clipped repaint produces identical sub-pixel
                // positions for curved edges.
                if e.a1y < 0 {
                    a.step_proc(0);
                    let mut r = 1;
                    while r <= y {
                        a.step_proc(r);
                        r += 1;
                    }
                } else {
                    let mut r = e.a1y + 1;
                    while r <= y {
                        a.step_proc(r);
                        r += 1;
                    }
                }
            }
        }
        a
    }

    fn step_proc(&mut self, y: i32) {
        if self.is_line {
            self.xl = self.xl.wrapping_add(self.dx);
            self.x = (self.xl.wrapping_add(0x8000)) >> 16;
        } else {
            let prev_x = self.xl;
            let prev_y = self.yl;
            let ymin = y.wrapping_shl(16);
            while self.yl < ymin && self.step_limit >= 0 {
                self.yl = self.yl.wrapping_add(self.dy >> 8);
                self.dy = self.dy.wrapping_add(self.d2y);
                self.xl = self.xl.wrapping_add(self.dx >> 8);
                self.dx = self.dx.wrapping_add(self.d2x);
                self.step_limit -= 1;
            }
            let dy = self.yl.wrapping_sub(prev_y);
            if dy != 0 {
                let dx = self.xl.wrapping_sub(prev_x);
                let ky = ymin.wrapping_sub(self.yl);
                let v = (self.xl as i64)
                    .wrapping_add(((ky as i64) * (dx as i64)) / (dy as i64))
                    .wrapping_add(0x8000);
                self.x = (v >> 16) as i32;
            } else {
                self.x = (self.xl.wrapping_add(0x8000)) >> 16;
            }
        }
    }
}

/// Stable merge sort for active edges using two caller-owned buffers.
/// Small lists use insertion sort; larger lists alternate merge passes
/// between `a` and `scratch`, so per-row sorting allocates nothing.
fn stable_sort_edges(a: &mut Vec<ActiveEdge>, scratch: &mut Vec<ActiveEdge>) {
    let n = a.len();
    if n <= 1 {
        return;
    }
    if n <= 64 {
        for i in 1..n {
            let v = a[i];
            let mut j = i;
            while j > 0 && a[j - 1].x > v.x {
                a[j] = a[j - 1];
                j -= 1;
            }
            a[j] = v;
        }
        return;
    }
    scratch.clear();
    scratch.resize(n, a[0]);
    let mut width = 1usize;
    let mut in_a = true;
    while width < n {
        if in_a {
            merge_edges(a, scratch, n, width);
        } else {
            merge_edges(scratch, a, n, width);
        }
        in_a = !in_a;
        width <<= 1;
    }
    if !in_a {
        a.copy_from_slice(scratch);
    }
}

fn merge_edges(src: &[ActiveEdge], dst: &mut [ActiveEdge], n: usize, width: usize) {
    let mut start = 0;
    while start < n {
        let mid = (start + width).min(n);
        let end = (start + 2 * width).min(n);
        let (mut i, mut j, mut k) = (start, mid, start);
        while i < mid && j < end {
            if src[i].x <= src[j].x {
                dst[k] = src[i];
                i += 1;
            } else {
                dst[k] = src[j];
                j += 1;
            }
            k += 1;
        }
        while i < mid {
            dst[k] = src[i];
            i += 1;
            k += 1;
        }
        while j < end {
            dst[k] = src[j];
            j += 1;
            k += 1;
        }
        start = end;
    }
}

pub struct Raster {
    pub antialias: bool,
    pub width: usize,
    pub height: usize,
    pub edge_clip: SRect,
    pub bit_clip: SRect,
    pub img: Vec<u32>,
    red_blue: Vec<u32>,
    green: Vec<u32>,
    /// Alpha accumulator (same layout as `red_blue`) and device-resolution
    /// coverage buffer, used when painting transparent offscreen layers.
    alpha_acc: Vec<u32>,
    pub alpha_img: Vec<u8>,
    transparent_bg: bool,
    edges: Vec<RasterEdge>,
    colors: Vec<RColorState>,
    yindex: Vec<Option<usize>>,
    active: Vec<ActiveEdge>,
    active_scratch: Vec<ActiveEdge>,
    sort_scratch: Vec<ActiveEdge>,
    top_color: Option<usize>,
    top_color_xleft: i32,
    color_stack: [usize; 256],
    color_stack_top: usize,
    layer_depth: u32,
    cur_y: i32,
    ylines: usize,
}

impl Raster {
    pub fn new(width: usize, height: usize, antialias: bool) -> Self {
        let mut r = Self {
            antialias,
            width,
            height,
            edge_clip: SRect::default(),
            bit_clip: SRect::default(),
            img: vec![0; width * height],
            red_blue: vec![0; width],
            green: vec![0; width],
            alpha_acc: vec![0; width],
            alpha_img: vec![0; width * height],
            transparent_bg: false,
            edges: Vec::new(),
            colors: Vec::new(),
            yindex: Vec::new(),
            active: Vec::new(),
            active_scratch: Vec::new(),
            sort_scratch: Vec::new(),
            top_color: None,
            top_color_xleft: 0,
            color_stack: [0; 256],
            color_stack_top: 0,
            layer_depth: 0,
            cur_y: 0,
            ylines: 0,
        };
        r.set_size(width, height, antialias);
        r
    }

    pub fn set_size(&mut self, width: usize, height: usize, antialias: bool) {
        self.width = width;
        self.height = height;
        self.antialias = antialias;
        self.img = vec![0; width * height];
        self.red_blue = vec![0; width];
        self.green = vec![0; width];
        self.alpha_acc = vec![0; width];
        self.alpha_img = vec![0; width * height];
        let mut clip = SRect::new(0, 0, width as i32, height as i32);
        if antialias {
            clip = SRect::new(0, 0, (width as i32) * 4, (height as i32) * 4);
        }
        self.bit_clip = SRect::new(0, 0, width as i32, height as i32);
        self.edge_clip = clip;
        self.ylines = (self.edge_clip.ymax - self.edge_clip.ymin + 1).max(0) as usize;
    }

    pub fn begin_paint(&mut self) {
        let clip = self.edge_clip;
        self.begin_paint_clip(clip);
        for v in self.img.iter_mut() {
            *v = 0;
        }
    }

    /// Begin a paint pass restricted to `clip` (hi-res device coords; aligned
    /// to 4 when antialiasing). The image buffer keeps its previous contents
    /// outside the clip; only the clipped area is cleared/repainted.
    pub fn begin_paint_clip(&mut self, clip: SRect) {
        self.transparent_bg = false;
        self.edge_clip = clip;
        self.ylines = (self.edge_clip.ymax - self.edge_clip.ymin + 1).max(0) as usize;
        self.edges.clear();
        self.active.clear();
        self.active_scratch.clear();
        self.colors.clear();
        // index 0 is the RColor.one sentinel
        self.colors.push(RColorState {
            order: 0,
            next_active: None,
            clipped_by: None,
            transparent: false,
            visible: 0,
            color_type: 0,
            argb: 0,
            sa: 0,
            pat1: 0,
            pat2: 0,
            grad: None,
            bm: None,
            img: None,
            blend_mode: 0,
        });
        self.yindex.clear();
        self.yindex.resize(self.ylines, None);
        self.top_color = None;
        self.top_color_xleft = self.edge_clip.xmin;
        self.color_stack_top = 0;
        self.layer_depth = 0;
        // Clear only the accumulator range that this pass touches.
        let (x0, x1) = if self.antialias {
            ((clip.xmin >> 2).max(0) as usize, ((clip.xmax + 3) >> 2).max(0) as usize)
        } else {
            (clip.xmin.max(0) as usize, clip.xmax.max(0) as usize)
        };
        let x0 = x0.min(self.red_blue.len());
        let x1 = x1.min(self.red_blue.len());
        for v in &mut self.red_blue[x0..x1] {
            *v = 0;
        }
        for v in &mut self.green[x0..x1] {
            *v = 0;
        }
        for v in &mut self.alpha_acc[x0..x1] {
            *v = 0;
        }
    }

    /// Begin painting a transparent offscreen layer (no background). The
    /// exported buffer carries premultiplied RGB plus accumulated coverage.
    pub fn begin_paint_layer(&mut self) {
        let clip = self.edge_clip;
        self.begin_paint_clip(clip);
        self.transparent_bg = true;
        for v in self.img.iter_mut() {
            *v = 0;
        }
        for v in self.alpha_img.iter_mut() {
            *v = 0;
        }
    }

    /// 透明图层 + 限制扫描行范围到 `clip`（高分辨率坐标，对齐到 4）。
    /// 文本离屏层只含少量文字行时可显著减少空行扫描开销；只清零
    /// clip 对应的设备行（paint_bits 只会写入这些行），复用同一
    /// 光栅时可省去整屏清零。
    pub fn begin_paint_layer_clip(&mut self, clip: SRect) {
        self.begin_paint_clip(clip);
        self.transparent_bg = true;
        let (x0, x1, y0, y1) = if self.antialias {
            (
                ((clip.xmin >> 2).max(0) as usize),
                (((clip.xmax + 3) >> 2).max(0) as usize),
                ((clip.ymin >> 2).max(0) as usize),
                (((clip.ymax + 3) >> 2).max(0) as usize),
            )
        } else {
            (
                clip.xmin.max(0) as usize,
                clip.xmax.max(0) as usize,
                clip.ymin.max(0) as usize,
                clip.ymax.max(0) as usize,
            )
        };
        let x0 = x0.min(self.width);
        let x1 = x1.min(self.width);
        let y0 = y0.min(self.height);
        let y1 = y1.min(self.height);
        // Clear only the rectangle being repainted. Clearing complete rows
        // would erase neighboring text when a dirty text layer is reused.
        for y in y0..y1 {
            let row = y * self.width;
            for x in x0..x1 {
                self.img[row + x] = 0;
                self.alpha_img[row + x] = 0;
            }
        }
    }

    fn push_color(&mut self, c: &ColorDef, clip: Option<ClipRef>) -> usize {
        let order = (c.order & 0xFFFF) | self.layer_depth;
        self.colors.push(RColorState {
            order,
            next_active: None,
            clipped_by: clip,
            transparent: c.transparent,
            visible: 0,
            color_type: c.color_type,
            argb: c.argb,
            sa: c.sa,
            pat1: c.pat1,
            pat2: c.pat2,
            grad: c.grad.clone(),
            bm: c.bm.clone(),
            img: None,
            blend_mode: 0,
        });
        self.colors.len() - 1
    }

    /// Composite a full-view premultiplied RGBA layer on top of the current
    /// raster at the current layer depth. `pixels` are `0xAARRGGBB`.
    pub fn add_image_layer(
        &mut self,
        width: u32,
        height: u32,
        pixels: Vec<u32>,
        clip: Option<ClipRef>,
        blend_mode: u8,
    ) {
        if width == 0 || height == 0 {
            return;
        }
        let im = Rc::new(RasterImage { width, height, pixels });
        let order = self.layer_depth;
        let ci = self.colors.len();
        self.colors.push(RColorState {
            order,
            next_active: None,
            clipped_by: clip,
            transparent: true,
            visible: 0,
            color_type: 4,
            argb: 0,
            sa: 255,
            pat1: 0,
            pat2: 0,
            grad: None,
            bm: None,
            img: Some(im),
            blend_mode,
        });
        let xmin = self.edge_clip.xmin;
        let xmax = self.edge_clip.xmax;
        let ymin = self.edge_clip.ymin;
        let ymax = self.edge_clip.ymax;
        if xmax <= xmin || ymax <= ymin {
            return;
        }
        for &x in &[xmin, xmax] {
            let idx = self.edges.len();
            self.edges.push(RasterEdge {
                a1x: x,
                a1y: ymin,
                cx: x,
                cy: (ymin + ymax) / 2,
                a2x: x,
                a2y: ymax,
                is_line: true,
                fill_rule: FILL_EVEN_ODD,
                dir: 1,
                color1: ci,
                color2: None,
                next_active: self.yindex[0],
            });
            self.yindex[0] = Some(idx);
        }
        self.layer_depth = self.layer_depth.wrapping_add(0x10000);
    }

    /// Push an object's colors into the raster arena and return their base index.
    pub fn add_colors(&mut self, cache: &ObjectCache, clip: Option<ClipRef>) -> usize {
        self.add_colors_blend(cache, clip, 0)
    }

    /// Push an object's colors and tag them with a SWF blend mode.
    pub fn add_colors_blend(&mut self, cache: &ObjectCache, clip: Option<ClipRef>, blend_mode: u8) -> usize {
        let base = self.colors.len();
        for c in &cache.colors {
            self.push_color(c, clip);
        }
        if blend_mode != 0 {
            for c in &mut self.colors[base..] {
                c.blend_mode = blend_mode;
            }
        }
        base
    }

    /// Add the edges for colors previously reserved at `base`, assigning the
    /// current layer depth to those colors.
    pub fn add_edges_for_base(&mut self, cache: &ObjectCache, base: usize) {
        let layer = self.layer_depth;
        for i in 0..cache.colors.len() {
            if base + i < self.colors.len() {
                let ord = self.colors[base + i].order & 0xFFFF;
                self.colors[base + i].order = ord | layer;
            }
        }
        for e in &cache.edges {
            let c1 = match e.color1 {
                Some(i) => base + i,
                None => continue,
            };
            if e.a1.y <= self.edge_clip.ymax && e.a2.y > self.edge_clip.ymin {
                let i = (e.a1.y - self.edge_clip.ymin).max(0) as usize;
                if i < self.yindex.len() {
                    let idx = self.edges.len();
                    self.edges.push(RasterEdge {
                        a1x: e.a1.x,
                        a1y: e.a1.y,
                        cx: e.ctrl.x,
                        cy: e.ctrl.y,
                        a2x: e.a2.x,
                        a2y: e.a2.y,
                        is_line: e.is_line,
                        fill_rule: e.fill_rule,
                        dir: e.dir,
                        color1: c1,
                        color2: e.color2.map(|i| base + i),
                        next_active: self.yindex[i],
                    });
                    self.yindex[i] = Some(idx);
                }
            }
        }
        self.layer_depth = self.layer_depth.wrapping_add(0x10000);
    }

    /// Add one drawn object (its edges and colors) to the raster queue.
    /// `clip`: None for a normal unclipped object; Some(ClipRef::Color(k)) for
    /// objects clipped by clip color k; Some(ClipRef::One) for the clip color
    /// bracket itself.
    pub fn add_object(&mut self, cache: &ObjectCache, clip: Option<ClipRef>) {
        self.add_object_blend(cache, clip, 0);
    }

    /// Add one drawn object with a SWF blend mode (see [`RColorState::blend_mode`]).
    pub fn add_object_blend(&mut self, cache: &ObjectCache, clip: Option<ClipRef>, blend_mode: u8) {
        if cache.edges.is_empty() {
            return;
        }
        let base = self.add_colors_blend(cache, clip, blend_mode);
        self.add_edges_for_base(cache, base);
    }

    /// Add a full-viewport background rectangle as the bottom-most layer.
    pub fn add_background(&mut self, argb: u32) {
        let order = self.layer_depth; // order 0
        let ci = self.push_color(&ColorDef::solid(argb, 0), None);
        let _ = order;
        let ymin = self.edge_clip.ymin;
        let ymax = self.edge_clip.ymax;
        let xmin = self.edge_clip.xmin;
        let xmax = self.edge_clip.xmax;
        if xmax <= xmin || ymax <= ymin {
            return;
        }
        for &x in &[xmin, xmax] {
            let idx = self.edges.len();
            self.edges.push(RasterEdge {
                a1x: x,
                a1y: ymin,
                cx: x,
                cy: (ymin + ymax) / 2,
                a2x: x,
                a2y: ymax,
                is_line: true,
                fill_rule: FILL_EVEN_ODD,
                dir: 1,
                color1: ci,
                color2: None,
                next_active: self.yindex[0],
            });
            self.yindex[0] = Some(idx);
        }
        self.layer_depth = self.layer_depth.wrapping_add(0x10000);
    }

    pub fn paint_bits(&mut self) {
        let ymin = self.edge_clip.ymin;
        let ymax = self.edge_clip.ymax;
        if self.antialias {
            let mut y = ymin;
            while y < ymax {
                self.cur_y = y;
                self.add_active(y);
                self.sort_active();
                self.paint_active(y);
                if (y & 3) == 3 {
                    self.paint_aa_runs(y);
                }
                y += 1;
            }
        } else {
            let mut y = ymin;
            while y < ymax {
                self.cur_y = y;
                self.add_active(y);
                self.sort_active();
                self.paint_active(y);
                y += 1;
            }
        }
    }

    fn add_active(&mut self, y: i32) {
        let index = (y - self.edge_clip.ymin) as usize;
        if index >= self.yindex.len() {
            return;
        }
        let mut e = self.yindex[index];
        while let Some(ei) = e {
            let edge = &self.edges[ei];
            let a = ActiveEdge::init(edge, y);
            self.active.push(a);
            e = self.edges[ei].next_active;
        }
    }

    fn sort_active(&mut self) {
        let n = self.active.len();
        if n <= 1 {
            return;
        }
        // Move the buffers out, sort without touching self, then put them
        // back so both allocations are retained across rows.
        let mut active = std::mem::take(&mut self.active);
        let mut scratch = std::mem::take(&mut self.sort_scratch);
        stable_sort_edges(&mut active, &mut scratch);
        self.active = active;
        self.sort_scratch = scratch;
    }

    fn paint_active(&mut self, y: i32) {
        self.active_scratch.clear();
        let ynext = y.wrapping_add(1);
        let len = self.active.len();
        for i in 0..len {
            let mut a = self.active[i];
            self.edge_do_proc(&a);
            if a.ymax > ynext {
                a.step_proc(ynext);
                self.active_scratch.push(a);
            }
        }
        std::mem::swap(&mut self.active, &mut self.active_scratch);
    }

    fn edge_do_proc(&mut self, a: &ActiveEdge) {
        match a.fill {
            FILL_EDGE => {
                self.toggle_even_odd(a.color1, a.x);
                if let Some(c2) = a.color2 {
                    self.toggle_even_odd(c2, a.x);
                }
            }
            FILL_EVEN_ODD => {
                self.toggle_even_odd(a.color1, a.x);
            }
            FILL_WINDING => {
                let c = a.color1;
                if self.colors[c].visible == 0 {
                    self.show_color(c, a.x);
                    self.colors[c].visible += a.dir;
                } else {
                    let vis = self.colors[c].visible + a.dir;
                    if vis == 0 {
                        self.hide_color(c, a.x);
                    }
                    self.colors[c].visible = vis;
                }
            }
            _ => {}
        }
    }

    fn toggle_even_odd(&mut self, c: usize, x: i32) {
        if self.colors[c].visible != 0 {
            self.hide_color(c, x);
            self.colors[c].visible = 0;
        } else {
            self.show_color(c, x);
            self.colors[c].visible = 1;
        }
    }

    fn hide_color(&mut self, c: usize, x: i32) {
        let mut paint = true;
        let mut link = self.top_color;
        let mut last: Option<usize> = None;
        let mut found = false;
        while let Some(tc) = link {
            if tc == c {
                found = true;
                break;
            }
            if !self.colors[tc].transparent
                && self.colors[tc].clipped_by.is_none()
                && is_normal_blend(self.colors[tc].blend_mode)
            {
                paint = false;
            }
            last = Some(tc);
            link = self.colors[tc].next_active;
        }
        if !found {
            return;
        }
        if paint {
            self.paint_slab(x);
        }
        let next = self.colors[c].next_active;
        if let Some(l) = last {
            self.colors[l].next_active = next;
        } else {
            self.top_color = next;
        }
    }

    fn show_color(&mut self, c: usize, x: i32) {
        let order = self.colors[c].order;
        let mut paint = true;
        let mut link = self.top_color;
        let mut last: Option<usize> = None;
        while let Some(tc) = link {
            if order > self.colors[tc].order {
                break;
            }
            if !self.colors[tc].transparent
                && self.colors[tc].clipped_by.is_none()
                && is_normal_blend(self.colors[tc].blend_mode)
            {
                paint = false;
            }
            last = Some(tc);
            link = self.colors[tc].next_active;
        }
        if paint {
            self.paint_slab(x);
        }
        self.colors[c].next_active = link;
        if let Some(l) = last {
            self.colors[l].next_active = Some(c);
        } else {
            self.top_color = Some(c);
        }
    }

    fn paint_slab(&mut self, xright: i32) {
        let mut xleft = self.top_color_xleft;
        self.top_color_xleft = xright;
        if self.top_color.is_none() {
            return;
        }
        if xleft < self.edge_clip.xmin {
            xleft = self.edge_clip.xmin;
        }
        if xright > self.edge_clip.xmax {
            // note: xright variable shadowed copy
        }
        let mut xr = xright;
        if xr > self.edge_clip.xmax {
            xr = self.edge_clip.xmax;
        }
        if xr > xleft {
            if self.stack_color() {
                if self.color_stack_top > 0 {
                    let (p1, p2, keep) = self.composite_solid();
                    self.draw_solid_slab(xleft, xr, p1, p2, keep);
                }
            } else {
                self.draw_slab(xleft, xr);
            }
        }
    }

    fn stack_color(&mut self) -> bool {
        self.color_stack_top = 0;
        let mut pure = true;
        let mut c = self.top_color;
        while let Some(ci) = c {
            let color_type = self.colors[ci].color_type;
            let clipped_by = self.colors[ci].clipped_by;
            let transparent = self.colors[ci].transparent;
            let blend_mode = self.colors[ci].blend_mode;
            let next = self.colors[ci].next_active;
            if color_type != 0 || !is_normal_blend(blend_mode) {
                pure = false;
            }
            let mut skip = false;
            if let Some(cb) = clipped_by {
                if color_type == 3 {
                    skip = true;
                } else {
                    match cb {
                        ClipRef::One => skip = true,
                        ClipRef::Color(mut k) => loop {
                            if self.colors[k].visible == 0 {
                                skip = true;
                                break;
                            }
                            match self.colors[k].clipped_by {
                                Some(ClipRef::Color(n)) => k = n,
                                _ => break,
                            }
                        },
                    }
                }
            }
            if !skip {
                if self.color_stack_top < 255 {
                    self.color_stack_top += 1;
                }
                let idx = self.color_stack_top - 1;
                self.color_stack[idx] = ci;
                // An opaque normal layer hides everything below it; an opaque
                // non-normal blend needs the backdrop layers to stay in the stack.
                if !transparent && is_normal_blend(blend_mode) {
                    break;
                }
            }
            c = next;
        }
        pure
    }

    fn composite_solid(&self) -> (u32, u32, u8) {
        let top = self.color_stack[self.color_stack_top - 1];
        let mut p1 = self.colors[top].pat1;
        let mut p2 = self.colors[top].pat2;
        let mut keep = self.colors[top].sa;
        let mut i = self.color_stack_top as isize - 2;
        while i >= 0 {
            let b2 = &self.colors[self.color_stack[i as usize]];
            if b2.sa == 255 && b2.pat1 == 0 && b2.pat2 == 0 {
                i -= 1;
                continue;
            }
            let a1 = b2.sa as u32;
            p1 = b2.pat1.wrapping_add(p1.wrapping_mul(a1) >> 8) & 0xFF00FF;
            p2 = b2.pat2.wrapping_add(p2.wrapping_mul(a1) >> 8);
            if self.transparent_bg {
                keep = (((a1 * keep as u32) + 127) / 255).min(255) as u8;
            }
            i -= 1;
        }
        (p1, p2, keep)
    }

    fn composite_pixel(&self, x: i32, y: i32) -> (u32, u32, u8) {
        let top = self.color_stack[self.color_stack_top - 1];
        let (mut p1, mut p2, mut keep) = self.colors[top].calc_color_sa(x, y);
        let mut i = self.color_stack_top as isize - 2;
        while i >= 0 {
            let b2 = &self.colors[self.color_stack[i as usize]];
            let (q1, q2, sa) = b2.calc_color_sa(x, y);
            let mode = b2.blend_mode;
            if q1 == 0 && q2 == 0 && sa == 255 {
                i -= 1;
                continue;
            }
            if is_normal_blend(mode) {
                let a1 = sa as u32;
                p1 = q1.wrapping_add(p1.wrapping_mul(a1) >> 8) & 0xFF00FF;
                p2 = q2.wrapping_add(p2.wrapping_mul(a1) >> 8);
            } else {
                let (n1, n2) = blend_layer(mode, q1, q2, sa, p1, p2);
                p1 = n1 & 0xFF00FF;
                p2 = n2;
            }
            if self.transparent_bg {
                keep = (((sa as u32 * keep as u32) + 127) / 255).min(255) as u8;
            }
            i -= 1;
        }
        (p1, p2, keep)
    }

    fn draw_solid_slab(&mut self, xmin: i32, xmax: i32, p1: u32, p2: u32, keep: u8) {
        let alpha_out = 255u8.wrapping_sub(keep);
        if self.antialias {
            // Accumulate one device pixel at a time: every hi-res subpixel in
            // the run receives the same color, so multiply instead of adding
            // up to four times.
            let mut x = xmin;
            while x < xmax {
                let xd = x >> 2;
                if xd < 0 {
                    let next = (xd + 1) * 4;
                    x = if next > x { next.min(xmax) } else { x + 1 };
                    continue;
                }
                let boundary = (xd + 1) * 4;
                let end = boundary.min(xmax);
                let count = (end - x) as u32;
                let xdu = xd as usize;
                if xdu < self.red_blue.len() {
                    self.red_blue[xdu] = self.red_blue[xdu].wrapping_add(p1.wrapping_mul(count));
                    self.green[xdu] = self.green[xdu].wrapping_add(p2.wrapping_mul(count));
                    if self.transparent_bg {
                        self.alpha_acc[xdu] = self.alpha_acc[xdu].wrapping_add(alpha_out as u32 * count);
                    }
                }
                x = end;
            }
        } else {
            let row = self.cur_y as usize * self.width;
            let v = (p1 & 0xFF00FF) | ((p2.wrapping_shl(8)) & 0x00FF00);
            let mut x = xmin;
            while x < xmax {
                let xi = x as usize;
                if row + xi < self.img.len() {
                    self.img[row + xi] = v;
                    if self.transparent_bg {
                        self.alpha_img[row + xi] = alpha_out;
                    }
                }
                x += 1;
            }
        }
    }

    fn draw_slab(&mut self, xmin: i32, xmax: i32) {
        if xmax <= xmin {
            return;
        }
        if self.antialias {
            let yd = self.cur_y >> 2;
            let mut x = xmin;
            while x < xmax {
                let xd = x >> 2;
                if xd < 0 {
                    let next = (xd + 1) * 4;
                    x = if next > x { next.min(xmax) } else { x + 1 };
                    continue;
                }
                let boundary = (xd + 1) * 4;
                let end = boundary.min(xmax);
                let count = (end - x) as u32;
                let xdu = xd as usize;
                if xdu < self.red_blue.len() {
                    let (p1, p2, keep) = self.composite_pixel(xd, yd);
                    self.red_blue[xdu] = self.red_blue[xdu].wrapping_add(p1.wrapping_mul(count));
                    self.green[xdu] = self.green[xdu].wrapping_add(p2.wrapping_mul(count));
                    if self.transparent_bg {
                        let alpha_out = 255u32.wrapping_sub(keep as u32);
                        self.alpha_acc[xdu] = self.alpha_acc[xdu].wrapping_add(alpha_out * count);
                    }
                }
                x = end;
            }
        } else {
            let row = self.cur_y as usize * self.width;
            let y = self.cur_y;
            let mut x = xmin;
            while x < xmax {
                let (p1, p2, keep) = self.composite_pixel(x, y);
                let v = (p1 & 0xFF00FF) | ((p2.wrapping_shl(8)) & 0x00FF00);
                let xi = x as usize;
                if row + xi < self.img.len() {
                    self.img[row + xi] = v;
                    if self.transparent_bg {
                        self.alpha_img[row + xi] = 255u8.wrapping_sub(keep);
                    }
                }
                x += 1;
            }
        }
    }

    fn paint_aa_runs(&mut self, y: i32) {
        // 直接按 4×4 盒式抗锯齿的覆盖率输出，不做伽马压暗：8×
        // 超采样的文字覆盖率已足够准确，伽马只会把细笔画染成
        // 墨团（发黑发糊），反而降低清晰度。
        let yd = (y >> 2) as usize;
        let n = ((self.edge_clip.xmax - self.edge_clip.xmin) >> 2) as i32;
        if n < 0 {
            return;
        }
        let xd = (self.edge_clip.xmin >> 2) as usize;
        let n = n as usize;
        for i in 0..n {
            let idx = xd + i;
            if idx >= self.red_blue.len() {
                break;
            }
            let p_red = self.red_blue[idx] >> 4;
            let p_red = p_red & 0xFF00FF;
            let p_green = self.green[idx].wrapping_shl(4);
            let p_green = p_green & 0xFF00;
            self.red_blue[idx] = 0;
            self.green[idx] = 0;
            let mut alpha_avg = 0u8;
            if self.transparent_bg {
                alpha_avg = (self.alpha_acc[idx] >> 4).min(255) as u8;
                self.alpha_acc[idx] = 0;
            }
            let di = yd * self.width + idx;
            if di < self.img.len() {
                self.img[di] = p_red | p_green;
                if self.transparent_bg {
                    self.alpha_img[di] = alpha_avg;
                }
            }
        }
    }

    /// Export a pixel rectangle (xmin,ymin)-(xmax,ymax) into the RGBA
    /// framebuffer, leaving pixels outside it untouched.
    pub fn export_rgba_rect(&self, out: &mut Vec<u8>, r: SRect) {
        let total = self.width * self.height * 4;
        if out.len() != total {
            let mut tmp = Vec::new();
            self.export_rgba(&mut tmp);
            *out = tmp;
        }
        let x0 = r.xmin.clamp(0, self.width as i32) as usize;
        let x1 = r.xmax.clamp(0, self.width as i32) as usize;
        let y0 = r.ymin.clamp(0, self.height as i32) as usize;
        let y1 = r.ymax.clamp(0, self.height as i32) as usize;
        for y in y0..y1 {
            let base = y * self.width;
            for x in x0..x1 {
                let v = self.img[base + x];
                let o = (base + x) * 4;
                out[o] = (v >> 16) as u8;
                out[o + 1] = (v >> 8) as u8;
                out[o + 2] = v as u8;
                out[o + 3] = 0xFF;
            }
        }
    }

    /// Convert the internal 0x00RRGGBB buffer to RGBA8 bytes for the browser.
    pub fn export_rgba(&self, out: &mut Vec<u8>) {
        out.clear();
        out.reserve(self.width * self.height * 4);
        for &v in &self.img {
            out.push((v >> 16) as u8);
            out.push((v >> 8) as u8);
            out.push(v as u8);
            out.push(0xFF);
        }
    }

    /// Export a layer buffer as premultiplied RGBA8 (used by display filters).
    pub fn export_premultiplied_rgba(&self, out: &mut Vec<u8>) {
        out.clear();
        out.reserve(self.width * self.height * 4);
        for (i, &v) in self.img.iter().enumerate() {
            out.push((v >> 16) as u8);
            out.push((v >> 8) as u8);
            out.push(v as u8);
            out.push(if self.transparent_bg { self.alpha_img[i] } else { 0xFF });
        }
    }
}

#[cfg(test)]
mod blend_tests {
    use super::*;

    fn pack(r: i32, g: i32, b: i32) -> (u32, u32) {
        (((r as u32) << 16) | (b as u32), g as u32)
    }

    fn rgb(p1: u32, p2: u32) -> (i32, i32, i32) {
        (((p1 >> 16) & 0xFF) as i32, (p2 & 0xFF) as i32, (p1 & 0xFF) as i32)
    }

    fn blend(mode: u8, src: (i32, i32, i32), alpha: u8, dst: (i32, i32, i32)) -> (i32, i32, i32) {
        let a = alpha as i32;
        let prem = |c: i32| if a < 255 { ((a + 1) * c) >> 8 } else { c };
        let (q1, q2) = pack(prem(src.0), prem(src.1), prem(src.2));
        let (p1, p2) = pack(dst.0, dst.1, dst.2);
        let (o1, o2) = blend_layer(mode, q1, q2, 255 - alpha, p1, p2);
        rgb(o1, o2)
    }

    #[test]
    fn opaque_blend_modes_match_formulas() {
        let dst = (128, 64, 32);
        assert_eq!(blend(3, (255, 0, 0), 255, dst), (128, 0, 0));
        assert_eq!(blend(4, (128, 0, 0), 255, dst), (192, 64, 32));
        assert_eq!(blend(5, (200, 10, 100), 255, dst), (200, 64, 100));
        assert_eq!(blend(6, (200, 10, 100), 255, dst), (128, 10, 32));
        assert_eq!(blend(7, (200, 100, 50), 255, (50, 150, 250)), (150, 50, 200));
        assert_eq!(blend(10, (10, 10, 10), 255, dst), (127, 191, 223));
        assert_eq!(blend(8, (100, 50, 25), 255, (200, 220, 250)), (255, 255, 255));
        assert_eq!(blend(9, (100, 50, 25), 255, (200, 220, 250)), (100, 170, 225));
        let ol = blend(13, (200, 50, 50), 255, (64, 200, 128));
        assert_eq!(ol, (100, 167, 51));
        let hl = blend(14, (200, 50, 50), 255, (64, 200, 128));
        assert_eq!(hl, (173, 78, 50));
    }

    #[test]
    fn partial_alpha_and_special_modes() {
        let dst = (100, 100, 100);
        // Complex-mode compositing with 50% alpha (screen of white -> dst/2 + 255/2).
        assert_eq!(blend(4, (255, 255, 255), 128, dst), (178, 178, 178));
        // Add / subtract are premultiplied and saturated.
        assert_eq!(blend(8, (200, 200, 200), 128, (180, 180, 180)), (255, 255, 255));
        assert_eq!(blend(9, (200, 200, 200), 128, (120, 120, 120)), (20, 20, 20));
        // Alpha/erase scale the backdrop by source alpha.
        assert_eq!(blend(11, (255, 255, 255), 128, dst), (50, 50, 50));
        assert_eq!(blend(12, (255, 255, 255), 128, dst), (50, 50, 50));
        // Fully transparent source leaves the backdrop untouched.
        assert_eq!(blend(3, (0, 0, 0), 0, dst), dst);
    }

    fn solid_rect(x0: i32, x1: i32, y0: i32, y1: i32, argb: u32) -> ObjectCache {
        let mut c = ObjectCache::new();
        c.colors.push(ColorDef::solid(argb, 0));
        for (x, dir) in [(x0, 1i8), (x1, -1i8)] {
            c.edges.push(EdgeDef {
                a1: crate::geom::SPoint::new(x, y0),
                ctrl: crate::geom::SPoint::new(x, (y0 + y1) / 2),
                a2: crate::geom::SPoint::new(x, y1),
                is_line: true,
                fill_rule: FILL_EVEN_ODD,
                dir,
                color1: Some(0),
                color2: None,
                contour: 0,
                is_stroke: false,
            });
        }
        c
    }

    #[test]
    fn raster_applies_blend_mode_over_background() {
        let mut r = Raster::new(4, 1, false);
        r.begin_paint();
        r.add_background(0xFF64_6464);
        r.add_object_blend(&solid_rect(1, 3, 0, 1, 0xFFFF_0080), None, 3);
        r.paint_bits();
        assert_eq!(r.img[0], 0x0064_6464);
        assert_eq!(r.img[1], 0x0064_0032);
        assert_eq!(r.img[2], 0x0064_0032);
        assert_eq!(r.img[3], 0x0064_6464);

        let mut r = Raster::new(4, 1, false);
        r.begin_paint();
        r.add_background(0xFF64_6464);
        r.add_object_blend(&solid_rect(1, 3, 0, 1, 0xFFC8_3219), None, 8);
        r.paint_bits();
        assert_eq!(r.img[1], 0x00FF_967D);
    }

    #[test]
    fn raster_normal_blend_matches_add_object() {
        let cache = solid_rect(1, 3, 0, 1, 0x8033_6699);
        let mut a = Raster::new(4, 1, false);
        a.begin_paint();
        a.add_background(0xFF10_1010);
        a.add_object(&cache, None);
        a.paint_bits();
        let mut b = Raster::new(4, 1, false);
        b.begin_paint();
        b.add_background(0xFF10_1010);
        b.add_object_blend(&cache, None, 0);
        b.paint_bits();
        assert_eq!(a.img, b.img);
    }

    #[test]
    fn transparent_image_layers_leave_backdrop_untouched() {
        // Fully transparent layers (e.g. empty areas of filtered objects) must
        // be a no-op, including their packed red/blue channel layout.
        let mut r = Raster::new(4, 2, false);
        r.begin_paint();
        r.add_background(0xFFC8_C8D2);
        for _ in 0..12 {
            r.add_image_layer(4, 2, vec![0u32; 8], None, 0);
        }
        r.add_image_layer(4, 2, vec![0u32; 8], None, 3);
        r.paint_bits();
        let mut out = Vec::new();
        r.export_rgba(&mut out);
        assert_eq!(&out[0..4], &[200, 200, 210, 255]);
    }

    #[test]
    fn semi_transparent_image_layer_keeps_red_green_blue_separate() {
        let mut r = Raster::new(2, 1, false);
        r.begin_paint();
        r.add_background(0xFFC8_C8D2);
        // Premultiplied RGBA (100, 50, 25, 128): 0xAA_RRGGBB -> 0x80_643219.
        r.add_image_layer(2, 1, vec![0x8064_3219; 2], None, 0);
        r.paint_bits();
        let mut out = Vec::new();
        r.export_rgba(&mut out);
        let o = &out[0..4];
        assert!((197..=201).contains(&o[0]), "red {}", o[0]);
        assert!((147..=151).contains(&o[1]), "green {}", o[1]);
        assert!((127..=131).contains(&o[2]), "blue {}", o[2]);
    }
}
