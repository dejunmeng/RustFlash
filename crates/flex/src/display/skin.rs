//! Flex/Halo 皮肤外观构建器（CPU 与 GPU 渲染共用）。
//!
//! 根据节点类名与状态（selected / background_color / styleOverrides）生成
//! Flex 3 Halo 风格的渐变、圆角、边框、图标与文本布局。`paint_tree` 递归遍历
//! 节点树，对每个节点调用回调 `emit(&ObjectCache)` 输出绘制对象；CPU 光栅器
//! 与 GPU 场景构建器只需把对象交给各自后端即可。

use crate::core::{Color, DrawOp, DrawScene, Node, NodeId, SimpleFontMetrics, StyleValue, TextMeasurer, Tree};
use rustflash_render::geom::{fdiv, Matrix, SPoint, SRect, STransform};
use rustflash_render::shapes::{BuildCtx, GeometryBuilder, ObjectCache};
use rustflash_render::swf::{
    Character, EdgeRec, EditTextDef, FillStyle, LineStyle, ShapeRecord, StyleRec,
};
use rustflash_render::textedit::{build_layout, EditLayout, EditState};
use std::collections::HashMap;
use std::rc::Rc;

pub type BitmapMap = HashMap<u16, Option<Rc<rustflash_render::bitmap::BitmapData>>>;

/// 渲染环境：字体字典、位图表等后端无关输入。
pub struct PaintEnv<'a> {
    pub dictionary: &'a HashMap<u16, Rc<Character>>,
    pub bitmaps: &'a mut BitmapMap,
    pub jpeg_tables: &'a [u8],
    pub antialias: bool,
}

fn identity_transform(hr: i32, origin: (i32, i32)) -> STransform {
    let mut m = Matrix::identity();
    let s = fdiv(hr, 20);
    m.a = s;
    m.d = s;
    m.tx = origin.0 * hr;
    m.ty = origin.1 * hr;
    STransform { mat: m, ..STransform::identity() }
}

/// 逻辑像素 -> twips。
fn tw(v: f32) -> i32 {
    (v * 20.0).round() as i32
}

fn rgb(r: u8, g: u8, b: u8) -> u32 {
    0xFF00_0000 | ((r as u32) << 16) | ((g as u32) << 8) | b as u32
}

fn with_alpha(c: u32, a: f32) -> u32 {
    let alpha = (((c >> 24) & 0xFF) as f32 * a.clamp(0.0, 1.0)).round() as u32;
    (c & 0x00FF_FFFF) | (alpha << 24)
}

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let t = t.clamp(0.0, 1.0);
    let ch = |sh: u32| -> u32 {
        let av = ((a >> sh) & 0xFF) as f32;
        let bv = ((b >> sh) & 0xFF) as f32;
        ((av + (bv - av) * t).round() as u32) & 0xFF
    };
    (a & 0xFF00_0000) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

fn lighten(c: u32, t: f32) -> u32 {
    mix(c, (c & 0xFF00_0000) | 0x00FF_FFFF, t)
}

fn darken(c: u32, t: f32) -> u32 {
    mix(c, c & 0xFF00_0000, t)
}

/// 渐变/纯色填充（坐标均为节点局部逻辑像素）。
#[derive(Clone)]
enum Fill {
    Solid(u32),
    Linear { x0: f32, y0: f32, x1: f32, y1: f32, stops: Vec<(f32, u32)> },
    Radial { cx: f32, cy: f32, r: f32, stops: Vec<(f32, u32)> },
}

impl Fill {
    fn solid(c: u32) -> Self {
        Fill::Solid(c)
    }
    fn vgrad(c0: u32, c1: u32) -> Self {
        Fill::Linear { x0: 0.0, y0: 0.0, x1: 0.0, y1: 1.0, stops: vec![(0.0, c0), (1.0, c1)] }
    }
    fn vgrad_mid(c0: u32, c1: u32, c2: u32) -> Self {
        Fill::Linear {
            x0: 0.0,
            y0: 0.0,
            x1: 0.0,
            y1: 1.0,
            stops: vec![(0.0, c0), (0.5, c1), (1.0, c2)],
        }
    }
}

fn ramp_to_swf(stops: &[(f32, u32)]) -> Vec<(u8, u32)> {
    stops
        .iter()
        .map(|&(t, c)| (((t.clamp(0.0, 1.0) * 255.0).round() as u32).min(255) as u8, c))
        .collect()
}

fn style_rec(move_to: Option<(i32, i32)>, fill: bool, line: bool) -> ShapeRecord {
    ShapeRecord::Style(StyleRec {
        move_to,
        fill0: if fill { Some(1) } else { None },
        fill1: None,
        line: if line { Some(1) } else { None },
        new_styles: None,
    })
}

/// 直角矩形路径（twips）。
fn rect_path(x: i32, y: i32, w: i32, h: i32, fill: bool, line: bool) -> Vec<ShapeRecord> {
    vec![
        style_rec(Some((x, y)), fill, line),
        ShapeRecord::Edge(EdgeRec::Straight { dx: w, dy: 0 }),
        ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: h }),
        ShapeRecord::Edge(EdgeRec::Straight { dx: -w, dy: 0 }),
        ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: -h }),
        ShapeRecord::End,
    ]
}

/// 圆角矩形路径（twips）。
fn round_rect_path(x: i32, y: i32, w: i32, h: i32, r: i32, fill: bool, line: bool) -> Vec<ShapeRecord> {
    let r = r.max(0).min(w / 2).min(h / 2);
    if r == 0 {
        return rect_path(x, y, w, h, fill, line);
    }
    let mut v = Vec::with_capacity(12);
    v.push(style_rec(Some((x + r, y)), fill, line));
    let line_to = |v: &mut Vec<ShapeRecord>, dx: i32, dy: i32| {
        if dx != 0 || dy != 0 {
            v.push(ShapeRecord::Edge(EdgeRec::Straight { dx, dy }));
        }
    };
    let curve = |v: &mut Vec<ShapeRecord>, cdx: i32, cdy: i32, adx: i32, ady: i32| {
        v.push(ShapeRecord::Edge(EdgeRec::Curved { cdx, cdy, adx, ady }));
    };
    line_to(&mut v, w - 2 * r, 0);
    curve(&mut v, r, 0, 0, r);
    line_to(&mut v, 0, h - 2 * r);
    curve(&mut v, 0, r, -r, 0);
    line_to(&mut v, -(w - 2 * r), 0);
    curve(&mut v, -r, 0, 0, -r);
    line_to(&mut v, 0, -(h - 2 * r));
    curve(&mut v, 0, -r, r, 0);
    v.push(ShapeRecord::End);
    v
}

/// 仅顶部圆角的矩形路径（twips）。
fn top_round_rect_path(x: i32, y: i32, w: i32, h: i32, r: i32, fill: bool, line: bool) -> Vec<ShapeRecord> {
    let r = r.max(0).min(w / 2).min(h);
    if r == 0 {
        return rect_path(x, y, w, h, fill, line);
    }
    let mut v = Vec::with_capacity(9);
    v.push(style_rec(Some((x + r, y)), fill, line));
    if w - 2 * r > 0 {
        v.push(ShapeRecord::Edge(EdgeRec::Straight { dx: w - 2 * r, dy: 0 }));
    }
    v.push(ShapeRecord::Edge(EdgeRec::Curved { cdx: r, cdy: 0, adx: 0, ady: r }));
    if h - r > 0 {
        v.push(ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: h - r }));
    }
    v.push(ShapeRecord::Edge(EdgeRec::Straight { dx: -w, dy: 0 }));
    if h - r > 0 {
        v.push(ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: -(h - r) }));
    }
    v.push(ShapeRecord::Edge(EdgeRec::Curved { cdx: 0, cdy: -r, adx: r, ady: 0 }));
    v.push(ShapeRecord::End);
    v
}

/// 四角独立圆角矩形路径（twips）。radii 顺序 `[tl, tr, br, bl]`，
/// 对应 Flash `drawRoundRect(..., {tl, tr, br, bl})`。
fn corners_path(x: i32, y: i32, w: i32, h: i32, radii: [i32; 4], fill: bool, line: bool) -> Vec<ShapeRecord> {
    let mut r = [0i32; 4];
    for i in 0..4 {
        r[i] = radii[i].max(0).min(w / 2).min(h / 2);
    }
    if r.iter().all(|&v| v == 0) {
        return rect_path(x, y, w, h, fill, line);
    }
    let mut v = Vec::with_capacity(12);
    v.push(style_rec(Some((x + r[0], y)), fill, line));
    let line_to = |v: &mut Vec<ShapeRecord>, dx: i32, dy: i32| {
        if dx != 0 || dy != 0 {
            v.push(ShapeRecord::Edge(EdgeRec::Straight { dx, dy }));
        }
    };
    let curve = |v: &mut Vec<ShapeRecord>, cdx: i32, cdy: i32, adx: i32, ady: i32| {
        v.push(ShapeRecord::Edge(EdgeRec::Curved { cdx, cdy, adx, ady }));
    };
    line_to(&mut v, w - r[0] - r[1], 0);
    curve(&mut v, r[1], 0, 0, r[1]);
    line_to(&mut v, 0, h - r[1] - r[2]);
    curve(&mut v, 0, r[2], -r[2], 0);
    line_to(&mut v, -(w - r[2] - r[3]), 0);
    curve(&mut v, -r[3], 0, 0, -r[3]);
    line_to(&mut v, 0, -(h - r[3] - r[0]));
    curve(&mut v, 0, -r[0], r[0], 0);
    v.push(ShapeRecord::End);
    v
}

/// 椭圆路径（twips）：四段二次贝塞尔近似（SWF 曲线只有单控制点）。
/// 控制点取在 45° 对角线上、距中心 `m·r` 处（`m = √2 − ½ ≈ 0.91421356`），
/// 使每段中点落在椭圆 45° 点上；控制点直接取包围盒角点（m=1）会外凸成方圆。
fn ellipse_path(cx: i32, cy: i32, rx: i32, ry: i32, fill: bool, line: bool) -> Vec<ShapeRecord> {
    let (rx, ry) = (rx.max(1), ry.max(1));
    let (ax, ay) = ((rx as f32 * 0.08578644).round() as i32, (ry as f32 * 0.08578644).round() as i32);
    let (bx, by) = ((rx as f32 * 0.91421356).round() as i32, (ry as f32 * 0.91421356).round() as i32);
    vec![
        style_rec(Some((cx + rx, cy)), fill, line),
        // 右 → 上
        ShapeRecord::Edge(EdgeRec::Curved { cdx: -ax, cdy: by, adx: -bx, ady: ay }),
        // 上 → 左
        ShapeRecord::Edge(EdgeRec::Curved { cdx: -bx, cdy: -ay, adx: -ax, ady: -by }),
        // 左 → 下
        ShapeRecord::Edge(EdgeRec::Curved { cdx: ax, cdy: -by, adx: bx, ady: -ay }),
        // 下 → 右
        ShapeRecord::Edge(EdgeRec::Curved { cdx: bx, cdy: ay, adx: ax, ady: by }),
        ShapeRecord::End,
    ]
}

/// 多边形路径（twips）。
fn poly_path(pts: &[(i32, i32)], fill: bool, line: bool) -> Vec<ShapeRecord> {
    let mut v = Vec::with_capacity(pts.len() + 2);
    if pts.is_empty() {
        return v;
    }
    v.push(style_rec(Some(pts[0]), fill, line));
    for i in 1..pts.len() {
        let dx = pts[i].0 - pts[i - 1].0;
        let dy = pts[i].1 - pts[i - 1].1;
        if dx != 0 || dy != 0 {
            v.push(ShapeRecord::Edge(EdgeRec::Straight { dx, dy }));
        }
    }
    let last = pts[pts.len() - 1];
    if last != pts[0] {
        v.push(ShapeRecord::Edge(EdgeRec::Straight { dx: pts[0].0 - last.0, dy: pts[0].1 - last.1 }));
    }
    v.push(ShapeRecord::End);
    v
}

struct Painter<'a, 'b> {
    ctx: &'a mut BuildCtx<'b>,
    cache: &'a mut ObjectCache,
    xform: &'a STransform,
    antialias: bool,
}

impl<'a, 'b> Painter<'a, 'b> {
    fn paint(&mut self, records: &[ShapeRecord], fills: &[FillStyle], lines: &[LineStyle]) {
        let antialias = self.ctx.antialias;
        let _ = antialias;
        let mut b = GeometryBuilder::new(self.ctx, self.cache, self.xform, 0, false, 0);
        b.build_shape_records(records, fills, lines);
    }

    fn fill_style(&mut self, fill: &Fill, bbox: (f32, f32, f32, f32)) -> FillStyle {
        let (bx0, by0, bw, bh) = bbox;
        match fill {
            Fill::Solid(c) => FillStyle::Solid(*c),
            Fill::Linear { x0, y0, x1, y1, stops } => {
                // 归一化坐标 (0..1) 映射到形状包围盒的逻辑像素坐标。
                let ax = bx0 + *x0 * bw;
                let ay = by0 + *y0 * bh;
                let bx = bx0 + *x1 * bw;
                let by = by0 + *y1 * bh;
                // SWF 渐变矩阵：矩阵平移量为 twips 原始值，负缩放在 transform 内施加。
                let (ax, ay, bx, by) = (tw(ax) as f32, tw(ay) as f32, tw(bx) as f32, tw(by) as f32);
                let dx = bx - ax;
                let dy = by - ay;
                let matrix = Matrix::new(
                    (2.0 * dx).round() as i32,
                    (2.0 * dy).round() as i32,
                    (-2.0 * dy).round() as i32,
                    (2.0 * dx).round() as i32,
                    ((ax + bx) * 0.5).round() as i32,
                    ((ay + by) * 0.5).round() as i32,
                );
                FillStyle::LinearGradient { matrix, ramp: ramp_to_swf(stops) }
            }
            Fill::Radial { cx, cy, r, stops } => {
                let radius = (tw(*r * bw.min(bh)) as f32 * 2.0).max(2.0);
                let matrix = Matrix::new(
                    (2.0 * radius).round() as i32,
                    0,
                    0,
                    (2.0 * radius).round() as i32,
                    tw(bx0 + *cx * bw),
                    tw(by0 + *cy * bh),
                );
                FillStyle::RadialGradient { matrix, ramp: ramp_to_swf(stops) }
            }
        }
    }

    fn fill_path(&mut self, records: &[ShapeRecord], fill: &Fill, bbox: (f32, f32, f32, f32)) {
        let fs = self.fill_style(fill, bbox);
        self.paint(records, std::slice::from_ref(&fs), &[]);
    }

    fn stroke_path(&mut self, records: &[ShapeRecord], color: u32, width_px: f32) {
        let ls = LineStyle { width: tw(width_px).max(20), color, style2: None };
        self.paint(records, &[], std::slice::from_ref(&ls));
    }

    fn round_box(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        r: f32,
        fill: Option<&Fill>,
        border: Option<(u32, f32)>,
    ) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let (tx, ty, tw_, th_, tr) = (tw(x), tw(y), tw(w), tw(h), tw(r).max(0));
        if let Some(f) = fill {
            let rec = round_rect_path(tx, ty, tw_.max(1), th_.max(1), tr, true, false);
            self.fill_path(&rec, f, (x, y, w, h));
        }
        if let Some((c, lw)) = border {
            let half = (tw(lw) / 2).max(0);
            if tw_ > 2 * half && th_ > 2 * half {
                let rec = round_rect_path(
                    tx + half,
                    ty + half,
                    tw_ - 2 * half,
                    th_ - 2 * half,
                    (tr - half).max(0),
                    false,
                    true,
                );
                self.stroke_path(&rec, c, lw);
            }
        }
    }

    fn round_fill(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: &Fill) {
        self.round_box(x, y, w, h, r, Some(fill), None);
    }

    fn ellipse(
        &mut self,
        cx: f32,
        cy: f32,
        rx: f32,
        ry: f32,
        fill: Option<&Fill>,
        border: Option<(u32, f32)>,
    ) {
        if rx <= 0.0 || ry <= 0.0 {
            return;
        }
        if let Some(f) = fill {
            let rec = ellipse_path(tw(cx), tw(cy), tw(rx), tw(ry), true, false);
            self.fill_path(&rec, f, (cx - rx, cy - ry, rx * 2.0, ry * 2.0));
        }
        if let Some((c, lw)) = border {
            let half = (tw(lw) / 2).max(0);
            let rrx = (tw(rx) - half).max(1);
            let rry = (tw(ry) - half).max(1);
            let rec = ellipse_path(tw(cx), tw(cy), rrx, rry, false, true);
            self.stroke_path(&rec, c, lw);
        }
    }

    /// 绘制位图矩形：注入临时位图并使用 SWF 位图填充形状交给统一光栅化管线。
    fn bitmap_rect(&mut self, x: f32, y: f32, w: f32, h: f32, image: Rc<rustflash_render::bitmap::BitmapData>) {
        if !(w > 0.0 && h > 0.0) || image.width == 0 || image.height == 0 {
            return;
        }
        if !x.is_finite() || !y.is_finite() {
            return;
        }
        let id = 0xFFF0u16;
        self.ctx.bitmaps.insert(id, Some(image.clone()));
        let tw_x = tw(x);
        let tw_y = tw(y);
        let tw_w = tw(w).max(1);
        let tw_h = tw(h).max(1);
        let sx = ((tw_w as f64 / image.width as f64) * 65536.0).round() as i32;
        let sy = ((tw_h as f64 / image.height as f64) * 65536.0).round() as i32;
        let mat = Matrix::new(sx, 0, 0, sy, 0, 0);
        let fills = vec![FillStyle::Bitmap { id, matrix: mat, style: 0x41 }];
        let records = vec![
            ShapeRecord::Style(StyleRec {
                move_to: Some((tw_x, tw_y)),
                fill0: None,
                fill1: Some(1),
                line: None,
                new_styles: None,
            }),
            ShapeRecord::Edge(EdgeRec::Straight { dx: tw_w, dy: 0 }),
            ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: tw_h }),
            ShapeRecord::Edge(EdgeRec::Straight { dx: -tw_w, dy: 0 }),
            ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: -tw_h }),
            ShapeRecord::Style(StyleRec {
                move_to: None,
                fill0: Some(0),
                fill1: None,
                line: None,
                new_styles: None,
            }),
            ShapeRecord::End,
        ];
        let mut b = GeometryBuilder::new(self.ctx, self.cache, self.xform, 0, false, 0);
        b.build_shape_records(&records, &fills, &[]);
    }

    fn polygon(&mut self, pts: &[(f32, f32)], fill: &Fill) {
        let tpts: Vec<(i32, i32)> = pts.iter().map(|&(x, y)| (tw(x), tw(y))).collect();
        let rec = poly_path(&tpts, true, false);
        let mut minx = f32::MAX; let mut miny = f32::MAX; let mut maxx = f32::MIN; let mut maxy = f32::MIN;
        for &(px, py) in pts {
            minx = minx.min(px); miny = miny.min(py); maxx = maxx.max(px); maxy = maxy.max(py);
        }
        if pts.is_empty() { minx = 0.0; miny = 0.0; maxx = 1.0; maxy = 1.0; }
        self.fill_path(&rec, fill, (minx, miny, (maxx - minx).max(0.001), (maxy - miny).max(0.001)));
    }

    fn triangle(&mut self, p1: (f32, f32), p2: (f32, f32), p3: (f32, f32), fill: &Fill) {
        self.polygon(&[p1, p2, p3], fill);
    }

    /// 实心线段（矩形四边形，避免描边闭合问题）。
    fn line(&mut self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, color: u32) {
        let (dx, dy) = (x2 - x1, y2 - y1);
        let len = (dx * dx + dy * dy).sqrt();
        if len < 0.01 {
            return;
        }
        let nx = -dy / len * width * 0.5;
        let ny = dx / len * width * 0.5;
        self.polygon(
            &[(x1 + nx, y1 + ny), (x2 + nx, y2 + ny), (x2 - nx, y2 - ny), (x1 - nx, y1 - ny)],
            &Fill::Solid(color),
        );
    }

    fn hline(&mut self, x: f32, y: f32, w: f32, color: u32, thickness: f32) {
        self.polygon(
            &[(x, y), (x + w, y), (x + w, y + thickness), (x, y + thickness)],
            &Fill::Solid(color),
        );
    }

    fn vline(&mut self, x: f32, y: f32, h: f32, color: u32, thickness: f32) {
        self.polygon(
            &[(x, y), (x + thickness, y), (x + thickness, y + h), (x, y + h)],
            &Fill::Solid(color),
        );
    }

    fn top_round_box(&mut self, x: f32, y: f32, w: f32, h: f32, r: f32, fill: &Fill) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let rec = top_round_rect_path(tw(x), tw(y), tw(w), tw(h), tw(r).max(0), true, false);
        self.fill_path(&rec, fill, (x, y, w, h));
    }

    /// 四角圆角填充（对应 `drawRoundRect` 的填充部分）。
    fn round_corners_fill(&mut self, x: f32, y: f32, w: f32, h: f32, radii: [f32; 4], fill: &Fill) {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let rec = corners_path(
            tw(x),
            tw(y),
            tw(w),
            tw(h),
            [
                tw(radii[0]).max(0),
                tw(radii[1]).max(0),
                tw(radii[2]).max(0),
                tw(radii[3]).max(0),
            ],
            true,
            false,
        );
        self.fill_path(&rec, fill, (x, y, w, h));
    }

    /// 边框环 + 内填充：先以边框渐变填充外形，再以填充渐变填充内缩
    /// `inset` 的同角形——与 ProgrammaticSkin.drawRoundRect 的
    /// `inner` 参数效果一致（环宽 = inset，内填充覆盖孔洞）。
    fn round_corners_border_fill(
        &mut self,
        x: f32,
        y: f32,
        w: f32,
        h: f32,
        radii: [f32; 4],
        border: &Fill,
        fill: &Fill,
        inset: f32,
        inner_radii: [f32; 4],
    ) {
        self.round_corners_fill(x, y, w, h, radii, border);
        let iw = (w - 2.0 * inset).max(0.0);
        let ih = (h - 2.0 * inset).max(0.0);
        if iw > 0.0 && ih > 0.0 {
            self.round_corners_fill(x + inset, y + inset, iw, ih, inner_radii, fill);
        }
    }

    /// 通用窗口/面板外框：圆角白底 + 顶部渐变标题栏 + 外边框。
    fn frame_header(
        &mut self,
        w: f32,
        h: f32,
        header_h: f32,
        radius: f32,
        body: u32,
        top: u32,
        bottom: u32,
        border: u32,
    ) {
        self.round_fill(0.0, 0.0, w, h, radius, &Fill::Solid(body));
        let hh = header_h.min(h);
        self.top_round_box(0.0, 0.0, w, hh, radius, &Fill::vgrad(top, bottom));
        // 标题栏底部高光与阴影线
        if hh > 2.0 {
            self.hline(1.0, hh - 1.0, (w - 2.0).max(0.0), border, 1.0);
        }
        self.round_box(0.0, 0.0, w, h, radius, None, Some((border, 1.0)));
    }
}

fn color_of(v: Option<Color>) -> Option<u32> {
    v.map(|c| c.to_argb())
}

fn get_number(node: &Node, key: &str) -> Option<f32> {
    node.get_style_value(key).and_then(|v| v.as_f32())
}

/// 读取颜色样式：兼容 `StyleValue::Color` 与历史 `Number(0xRRGGBB)`。
fn style_color_value(node: &Node, key: &str) -> Option<u32> {
    match node.get_style_value(key)? {
        StyleValue::Number(n) => Some(rgb(0, 0, 0) | ((*n as u32) & 0x00FF_FFFF)),
        StyleValue::Numbers(v) => v
            .first()
            .map(|n| rgb(0, 0, 0) | ((*n as u32) & 0x00FF_FFFF)),
        StyleValue::Color(c) => Some(c.to_argb()),
        _ => None,
    }
}

fn get_bool(node: &Node, key: &str) -> bool {
    node.get_style_value(key).and_then(|v| v.as_bool()).unwrap_or(false)
}

fn get_bool_or(node: &Node, key: &str, default: bool) -> bool {
    node.get_style_value(key).and_then(|v| v.as_bool()).unwrap_or(default)
}

fn get_str<'a>(node: &'a Node, key: &str) -> Option<&'a str> {
    node.get_style_value(key).and_then(|v| v.as_str())
}

/// 读取 `StyleValue::Numbers`（或单个 `Number`）为 `Vec<f32>`。
fn style_numbers(node: &Node, key: &str) -> Option<Vec<f32>> {
    match node.get_style_value(key)? {
        StyleValue::Numbers(v) => Some(v.clone()),
        StyleValue::Number(v) => Some(vec![*v]),
        _ => None,
    }
}

/// 读取颜色数组：`Numbers` 视为 0xRRGGBB，`Color` 视为单个颜色。
fn style_colors(node: &Node, key: &str) -> Option<Vec<u32>> {
    match node.get_style_value(key)? {
        StyleValue::Numbers(v) => Some(v.iter().map(|&n| rgb(0, 0, 0) | ((n as u32) & 0x00FF_FFFF)).collect()),
        StyleValue::Color(c) => Some(vec![c.to_argb()]),
        _ => None,
    }
}

/// `ColorUtil.adjustBrightness2`：amount>0 向白混合，amount<0 向黑混合（逐通道）。
fn adjust_brightness2(color: u32, amount: f32) -> u32 {
    let adjust = |ch: u32| -> u32 {
        let v = ch as f32;
        let out = if amount > 0.0 {
            v + (255.0 - v) * (amount / 100.0)
        } else {
            v * (1.0 + amount / 100.0)
        };
        out.clamp(0.0, 255.0).round() as u32
    };
    rgb(adjust((color >> 16) & 0xFF) as u8, adjust((color >> 8) & 0xFF) as u8, adjust(color & 0xFF) as u8)
}

fn adjust_brightness(color: u32, amount: f32) -> u32 {
    adjust_brightness2(color, amount)
}

/// 均匀分布的渐变比率（0..=1），对应 Legacy `getColorRatios` 的默认分支。
fn even_ratios(num_colors: usize) -> Vec<f32> {
    if num_colors <= 1 {
        return vec![0.0];
    }
    (0..num_colors)
        .map(|i| ((i as f32 * 255.0 / (num_colors - 1) as f32).round() / 255.0))
        .collect()
}

/// 按 Legacy `getColorRatios` 链读取比率：指定键 → `fillColorRatios` → 均匀分布。
fn get_ratios(node: &Node, key: &str, num_colors: usize) -> Vec<f32> {
    if let Some(v) = style_numbers(node, key) {
        if v.len() == num_colors {
            return v.iter().map(|&r| (r / 255.0).clamp(0.0, 1.0)).collect();
        }
    }
    if key != "fillColorRatios" {
        return get_ratios(node, "fillColorRatios", num_colors);
    }
    even_ratios(num_colors)
}

/// 按 Legacy `getAlphas` 链读取 alpha：指定键 → `fillAlphas` → 0.5。
fn get_alphas(node: &Node, key: &str, num_colors: usize) -> Vec<f32> {
    if let Some(v) = style_numbers(node, key) {
        if v.len() == num_colors {
            return v;
        }
    }
    if key != "fillAlphas" {
        return get_alphas(node, "fillAlphas", num_colors);
    }
    vec![0.5; num_colors]
}

/// 由 (比率 0..=1, 颜色, alpha) 列表构造垂直渐变 `Fill`（bbox 由调用方传入）。
fn vgrad_stops(stops: &[(f32, u32, f32)]) -> Fill {
    Fill::Linear {
        x0: 0.0,
        y0: 0.0,
        x1: 0.0,
        y1: 1.0,
        stops: stops
            .iter()
            .map(|&(t, c, a)| (t.clamp(0.0, 1.0), with_alpha(c, a)))
            .collect(),
    }
}

/// 由 (比率 0..=1, 颜色, alpha) 列表构造水平渐变 `Fill`。
fn hgrad_stops(stops: &[(f32, u32, f32)]) -> Fill {
    Fill::Linear {
        x0: 0.0,
        y0: 0.0,
        x1: 1.0,
        y1: 0.0,
        stops: stops
            .iter()
            .map(|&(t, c, a)| (t.clamp(0.0, 1.0), with_alpha(c, a)))
            .collect(),
    }
}

fn font_size(node: &Node, default: f32) -> f32 {
    get_number(node, "fontSize").unwrap_or(default).max(6.0)
}

fn text_align(node: &Node) -> u8 {
    node.get_style_value("textAlign")
        .and_then(|v| v.as_str())
        .map(|s| match s {
            "center" => 2u8,
            "right" => 1u8,
            _ => 0u8,
        })
        .unwrap_or(0)
}

/// 近似行高（用于垂直居中）。
fn line_height_px(font_px: f32) -> f32 {
    (font_px * 20.0 * 1.12) / 20.0
}

fn centered_y(h: f32, font_px: f32) -> f32 {
    ((h - line_height_px(font_px)) * 0.5).max(0.0)
}

/// 解析节点角色。
fn role_of(class_name: &str, has_children: bool, parent_class: Option<&str>) -> &'static str {
    match class_name {
        "mx.core.Application" | "mx.containers.VBox" | "mx.containers.HBox"
        | "mx.containers.Tile" | "mx.containers.Canvas" | "mx.containers.Box"
        | "mx.containers.Form" | "mx.containers.FormItem" | "mx.containers.ViewStack"
        | "mx.core.UIComponent" | "mx.charts.Legend" | "mx.controls.Spacer"
        | "flexlib.containers.FlowBox" | "flexlib.containers.FlowContainer"
        | "flexlib.layout.AdobeFlowLayout" | "flexlib.containers.AdvancedForm" => "container",
        "mx.containers.Panel" => "panel",
        "mx.containers.TitleWindow" => "titlewindow",
        "mx.containers.ControlBar" => "controlbar",
        "mx.containers.ApplicationControlBar" => "applicationcontrolbar",
        "mx.controls.Button" => "button",
        "flexlib.controls.CanvasButton" => "canvasbutton",
        "mx.controls.Label" | "mx.controls.Text" => "label",
        "mx.controls.CheckBox" => "checkbox",
        "mx.controls.RadioButton" => "radio",
        "mx.controls.TextInput" | "flexlib.controls.PromptingTextInput" => "textinput",
        "mx.controls.TextArea" | "flexlib.controls.PromptingTextArea" => "textarea",
        "mx.controls.ComboBox" => "combobox",
        "mx.controls.NumericStepper" => "numericstepper",
        "mx.controls.ColorPicker" => "colorpicker",
        "mx.controls.List" | "mx.controls.DataGrid" => "list",
        "mx.controls.ToggleButtonBar" => "togglebar",
        "mx.controls.VRule" => "vrule",
        "mx.controls.Image" => "image",
        "mx.charts.Chart" | "mx.charts.LineChart" | "mx.charts.ColumnChart"
        | "mx.charts.PieChart" | "mx.charts.CartesianChart" => "chart",
        "flexlib.containers.WindowShade" => "windowshade",
        "flexlib.containers.HAccordion" | "flexlib.containers.VAccordion" => "accordion",
        "flexlib.controls.CanvasButtonAccordionHeader" | "flexlib.controls.AccordionHeader" => "accordionheader",
        "flexlib.containers.SuperTabNavigator" => "supertabnav",
        "flexlib.controls.SuperTabBar" => {
            if has_children {
                "tabbar"
            } else if parent_class == Some("flexlib.containers.SuperTabNavigator") {
                "tab"
            } else {
                "tabbar"
            }
        }
        "flexlib.containers.SuperTab" => {
            if parent_class == Some("flexlib.controls.SuperTabBar") {
                "tab"
            } else {
                "supercontent"
            }
        }
        "flexlib.containers.Docker" => "docker",
        "flexlib.containers.PopUpToolBar" => "popuptoolbar",
        "flexlib.controls.DockableToolBar" => "toolbar",
        "flexlib.controls.DragScrollingCanvas" | "flexlib.controls.ButtonScrollingCanvas" => "scrollcanvas",
        "flexlib.controls.ScrollableMenu" | "flexlib.controls.ScrollableArrowMenu" => "menu",
        "flexlib.controls.ScrollableMenuBar" => "menubar",
        "flexlib.controls.ScrollablePopUpMenuButton" => "popupbutton",
        "flexlib.controls.menuClasses.VerticalMenuItemRenderer" => {
            if parent_class == Some("flexlib.controls.ScrollableMenuBar") {
                "menubaritem"
            } else {
                "menuitem"
            }
        }
        "flexlib.controls.VerticalMenuBar" => "verticalmenubar",
        "flexlib.controls.VerticalMenuItemRenderer" => "verticalmenuitem",
        "flexlib.controls.TreeGrid" => "treegrid",
        "flexlib.controls.TreeGridColumn" => "treegridcol",
        "flexlib.controls.TreeGridRow" => "treegridrow",
        "flexlib.controls.DataGrid" | "flexlib.controls.AdvancedDataGrid" => "datagrid",
        "flexlib.controls.DataGridScrollBar" => "datagridscrollbar",
        "flexlib.controls.DataGridColumn" => "datagridcol",
        "flexlib.controls.DataGridCell" => "datagridcell",
        "flexlib.containers.ConvertibleTreeList" => "convertiblelist",
        "flexlib.controls.ConvertibleTreeListItem" => "treeitem",
        "flexlib.containers.MDICanvas" => "mdicanvas",
        "flexlib.containers.MDIWindow" => "mdiwindow",
        "flexlib.scheduling.ScheduleViewer" => "scheduleviewer",
        "flexlib.scheduling.ScheduleViewerHeader" => "scheduleheader",
        "flexlib.scheduling.scheduleClasses.SimpleScheduleEntry" => "scheduleentry",
        "flexlib.scheduling.Timeline" => "timeline",
        "flexlib.scheduling.TimelineTick" => "timelinetick",
        "flexlib.scheduling.TimelineMarker" => "timelinemarker",
        "flexlib.controls.HSlider" | "flexlib.controls.VSlider" | "flexlib.baseClasses.SliderBase"
        | "flexlib.controls.sliderClasses.ExtendedSlider" | "flexlib.baseClasses.ExtendedSlider" => "slider",
        "flexlib.controls.sliderClasses.SliderThumb" => "sliderthumb",
        "flexlib.controls.Highlighter" => "highlighter",
        "flexlib.charts.HorizontalAxisDataSelector" => "chart",
        "flexlib.charts.HorizontalAxisItem" => "chartitem",
        "flexlib.controls.Base64Image" => "base64image",
        "flexlib.controls.Fire" => "fire",
        "TweenerCircle" => "tweenercircle",
        "flexlib.controls.IconLoader" => "iconloader",
        "flexlib.controls.ImageMap" => "imagemap",
        "flexlib.controls.ImageMapArea" => "hotspot",
        "flexlib.controls.area" | "flexlib.controls.Area" => "area",
        "flexlib.skins.EnhancedButtonSkin" => "enhancedbutton",
        "flexlib.skins.SliderHighlightSkin" => "sliderhighlight",
        "flexlib.skins.SliderThumbHighlightSkin" | "flexlib.skins.SliderThumbNoGripHighlightSkin" => {
            "thumbhighlight"
        }
        "flexlib.skins.TabPopUpButtonSkin" => "tabpopup",
        "flexlib.skins.__GradientProbe" => "__probe",
        // Spark（Flex 4）组件映射到既有皮肤角色；容器/面板/列表/图元由组件自绘。
        "spark.components.Group" | "spark.components.HGroup" | "spark.components.VGroup"
        | "spark.components.SkinnableContainer" | "spark.components.SkinnableDataContainer"
        | "spark.components.BorderContainer" | "spark.components.Panel"
        | "spark.components.TitleWindow" | "spark.components.NavigatorContent"
        | "spark.components.DataGroup" | "spark.components.TileGroup"
        | "spark.components.Form" | "spark.components.FormItem"
        | "spark.components.FormHeading" | "spark.components.Application"
        | "spark.components.Scroller" | "spark.components.ButtonBar"
        | "spark.components.List" | "spark.components.DropDownList"
        | "spark.components.ComboBox" | "spark.components.NumericStepper"
        | "spark.components.Spinner"
        | "spark.primitives.Rect" | "spark.primitives.Ellipse"
        | "spark.primitives.Line" | "spark.primitives.Path"
        | "spark.primitives.Graphic" => "container",
        "spark.components.Label" | "spark.components.RichText" => "label",
        "spark.components.RichEditableText" | "spark.components.TextArea" => "textarea",
        "spark.components.TextInput" => "textinput",
        "spark.components.Button" | "spark.components.ToggleButton"
        | "spark.components.ButtonBarButton" | "spark.components.CalloutButton" => "button",
        "spark.components.CheckBox" => "checkbox",
        "spark.components.RadioButton" => "radio",
        _ => "generic",
    }
}

fn is_selected(node: &Node) -> bool {
    node.selected || get_bool(node, "skinSelected")
}

fn is_selected_row_label(node: &Node, parent_class: Option<&str>) -> bool {
    node.selected
        || (matches!(parent_class, Some("mx.controls.List") | Some("mx.controls.DataGrid"))
            && node.background_color.is_some())
}

/// 绘制节点的皮肤图形（背景、边框、装饰、图标）。
#[allow(clippy::too_many_arguments)]

/// 皮肤状态名（对应 Flash 皮肤实例的 `name`：upSkin / overSkin / …）。
fn skin_state_name(node: &Node) -> &'static str {
    if get_bool(node, "button_pressed") {
        return "downSkin";
    }
    match node.get_style_value("skinState").and_then(|v| v.as_str()) {
        Some("upSkin") => "upSkin",
        Some("overSkin") => "overSkin",
        Some("downSkin") => "downSkin",
        Some("selectedUpSkin") => "selectedUpSkin",
        Some("selectedOverSkin") => "selectedOverSkin",
        Some("selectedDownSkin") => "selectedDownSkin",
        Some("disabledSkin") => "disabledSkin",
        Some("selectedDisabledSkin") => "selectedDisabledSkin",
        Some("thumbUpSkin") => "thumbUpSkin",
        Some("thumbOverSkin") => "thumbOverSkin",
        Some("thumbDownSkin") => "thumbDownSkin",
        Some("thumbDisabledSkin") => "thumbDisabledSkin",
        Some("popUpOverSkin") => "popUpOverSkin",
        Some("popUpDownSkin") => "popUpDownSkin",
        _ => {
            if node.selected {
                "selectedUpSkin"
            } else {
                "upSkin"
            }
        }
    }
}

fn inset_radii(r: &[f32; 4], inset: f32) -> [f32; 4] {
    [
        (r[0] - inset).max(0.0),
        (r[1] - inset).max(0.0),
        (r[2] - inset).max(0.0),
        (r[3] - inset).max(0.0),
    ]
}

/// 逐通道亮度调整后的 Halo 派生样式。
fn halo_derived(theme: u32, border: u32, fill0: u32, fill1: u32) -> HaloDerived {
    HaloDerived {
        fill_press1: adjust_brightness2(fill0, -25.0),
        fill_press2: adjust_brightness2(fill1, -25.0),
        theme_drk1: adjust_brightness2(theme, -15.0),
        theme_drk2: adjust_brightness2(theme, -25.0),
        border_drk1: adjust_brightness2(border, -50.0),
        fill_bright1: adjust_brightness2(fill0, 15.0),
        fill_bright2: adjust_brightness2(fill1, 15.0),
    }
}

struct HaloDerived {
    fill_press1: u32,
    fill_press2: u32,
    theme_drk1: u32,
    theme_drk2: u32,
    border_drk1: u32,
    fill_bright1: u32,
    fill_bright2: u32,
}

/// `EnhancedButtonSkin` 像素级绘制：逐状态对照 Legacy `updateDisplayList`。
fn paint_enhanced_button(p: &mut Painter, node: &Node, w: f32, h: f32) {
    let corner_radius = get_number(node, "cornerRadius").unwrap_or(node.corner_radius);
    let mut cr: [f32; 4] = match style_numbers(node, "cornerRadii") {
        Some(v) if v.len() >= 4 => [v[0], v[1], v[2], v[3]],
        _ => {
            let r = if corner_radius.is_nan() { 4.0 } else { corner_radius };
            [r, r, r, r]
        }
    };
    let mut fill_colors = style_colors(node, "fillColors").unwrap_or_else(|| vec![0xFF_FFFF_FF, 0xFF_EF_EF_EF]);
    if fill_colors.len() == 1 {
        fill_colors.push(fill_colors[0]);
    }
    let selected_fill = style_colors(node, "selectedFillColors")
        .unwrap_or_else(|| vec![fill_colors[1], fill_colors[1]]);
    let over_fill = style_colors(node, "overFillColors").unwrap_or_else(|| selected_fill.clone());
    let dis_fill = style_colors(node, "disabledFillColors").unwrap_or_else(|| fill_colors.clone());
    let down_fill = style_colors(node, "downFillColors");

    let up_ratios = get_ratios(node, "fillColorRatios", fill_colors.len());
    let over_ratios = get_ratios(node, "overFillColorRatios", over_fill.len());
    let selected_ratios = get_ratios(node, "selectedFillColorRatios", selected_fill.len());
    let dis_ratios = get_ratios(node, "disabledFillColorRatios", dis_fill.len());
    let fill_alphas = get_alphas(node, "fillAlphas", fill_colors.len());
    let over_alphas = get_alphas(node, "overFillAlphas", over_fill.len());
    let selected_alphas = get_alphas(node, "selectedFillAlphas", selected_fill.len());
    let dis_alphas: Vec<f32> = fill_alphas.iter().map(|&a| (a - 0.15).max(0.0)).collect();
    let highlight_alphas = style_numbers(node, "highlightAlphas").unwrap_or_else(|| vec![0.45, 0.0]);
    let theme = style_color_value(node, "themeColor").unwrap_or(rgb(0x00, 0x72, 0xBC));
    let border_color = style_color_value(node, "borderColor").unwrap_or(rgb(0xC0, 0xC0, 0xC0));
    let bt = get_number(node, "borderThickness").unwrap_or(1.0).max(0.0);
    let border_colors = style_colors(node, "borderColors")
        .unwrap_or_else(|| vec![border_color, adjust_brightness(border_color, -50.0)]);
    let over_border = style_colors(node, "overBorderColors")
        .unwrap_or_else(|| vec![theme, adjust_brightness2(theme, -25.0)]);
    let selected_border = style_colors(node, "selectedBorderColors").unwrap_or_else(|| over_border.clone());
    let border_alpha = get_number(node, "borderAlpha").unwrap_or(1.0);
    // Legacy: `disabledBorderAlpha = borderAlpha / 0.5`（原码如此，alpha 钳制在 with_alpha）。
    let disabled_border_alpha = get_number(node, "disabledBorderAlpha").unwrap_or(border_alpha / 0.5);
    let emph = get_bool(node, "emphasized");
    let der = halo_derived(theme, border_color, fill_colors[0], fill_colors[1]);

    let cr1 = inset_radii(&cr, 1.0);
    let cr2 = inset_radii(&cr, 2.0);
    let grad = |colors: &[u32], alphas: &[f32], ratios: &[f32]| -> Fill {
        vgrad_stops(
            &colors
                .iter()
                .zip(alphas.iter().cycle())
                .zip(ratios.iter().cycle())
                .map(|((&c, &a), &r)| (r, c, a))
                .collect::<Vec<_>>(),
        )
    };
    let border_grad = |colors: &[u32], alpha: f32| -> Fill {
        vgrad_stops(&[(0.0, colors[0], alpha), (1.0, colors.get(1).copied().unwrap_or(colors[0]), alpha)])
    };
    let highlight_fill = vgrad_stops(&[(0.0, 0xFF_FFFF_FF, *highlight_alphas.first().unwrap_or(&0.45)), (1.0, 0xFF_FFFF_FF, *highlight_alphas.get(1).unwrap_or(&0.0))]);
    let top_radii = |r: &[f32; 4]| -> [f32; 4] { [r[0], r[1], 0.0, 0.0] };

    match skin_state_name(node) {
        "selectedUpSkin" | "selectedOverSkin" => {
            p.round_corners_border_fill(0.0, 0.0, w, h, cr, &border_grad(&selected_border, border_alpha), &grad(&selected_fill, &selected_alphas, &selected_ratios), bt + 1.0, cr1);
            // 内填充以 bt（非 bt+1）覆盖，环宽 = bt（与 Legacy 三段绘制等价）。
            p.round_corners_fill(bt, bt, (w - 2.0 * bt).max(0.0), (h - 2.0 * bt).max(0.0), cr1, &grad(&selected_fill, &selected_alphas, &selected_ratios));
            p.round_corners_fill(bt + 1.0, bt + 1.0, (w - 2.0 * bt - 2.0).max(0.0), ((h - 2.0 * bt - 2.0) / 2.0).max(0.0), top_radii(&cr2), &highlight_fill);
        }
        "upSkin" if emph => {
            p.round_corners_border_fill(0.0, 0.0, w, h, cr, &border_grad(&border_colors, border_alpha), &grad(&fill_colors, &fill_alphas, &up_ratios), bt + 1.0, cr2);
            p.round_corners_fill(bt + 1.0, bt + 1.0, (w - 2.0 * bt - 2.0).max(0.0), (h - 2.0 * bt - 2.0).max(0.0), cr2, &grad(&fill_colors, &fill_alphas, &up_ratios));
            p.round_corners_fill(bt + 1.0, bt + 1.0, (w - 2.0 * bt - 2.0).max(0.0), ((h - 2.0 * bt - 2.0) / 2.0).max(0.0), top_radii(&cr2), &highlight_fill);
        }
        "upSkin" => {
            p.round_corners_border_fill(0.0, 0.0, w, h, cr, &border_grad(&border_colors, border_alpha), &grad(&fill_colors, &fill_alphas, &up_ratios), bt, cr1);
            p.round_corners_fill(bt, bt, (w - 2.0 * bt).max(0.0), ((h - 2.0 * bt) / 2.0).max(0.0), top_radii(&cr1), &highlight_fill);
        }
        "overSkin" => {
            p.round_corners_border_fill(0.0, 0.0, w, h, cr, &border_grad(&over_border, border_alpha), &grad(&over_fill, &over_alphas, &over_ratios), bt, cr1);
            p.round_corners_fill(bt, bt, (w - 2.0 * bt).max(0.0), ((h - 2.0 * bt) / 2.0).max(0.0), top_radii(&cr1), &highlight_fill);
        }
        "downSkin" | "selectedDownSkin" => {
            p.round_corners_fill(0.0, 0.0, w, h, cr, &border_grad(&over_border, border_alpha));
            let has_down = down_fill.is_some();
            let down = down_fill.unwrap_or_else(|| vec![der.fill_press1, der.fill_press2]);
            let down_alphas = if has_down {
                get_alphas(node, "downFillAlphas", down.len())
            } else {
                vec![fill_alphas.first().copied().unwrap_or(1.0); down.len()]
            };
            let down_ratios = if has_down {
                get_ratios(node, "downFillColorRatios", down.len())
            } else {
                even_ratios(down.len())
            };
            p.round_corners_fill(bt, bt, (w - 2.0 * bt).max(0.0), (h - 2.0 * bt).max(0.0), cr1, &grad(&down, &down_alphas, &down_ratios));
            p.round_corners_fill(bt + 1.0, bt + 1.0, (w - 2.0 * bt - 2.0).max(0.0), ((h - 2.0 * bt - 2.0) / 2.0).max(0.0), top_radii(&cr2), &highlight_fill);
        }
        _ => {
            // disabledSkin / selectedDisabledSkin
            p.round_corners_border_fill(0.0, 0.0, w, h, cr, &border_grad(&border_colors, disabled_border_alpha), &grad(&dis_fill, &dis_alphas, &dis_ratios), bt, cr1);
        }
    }
    let _ = &mut cr;
}

/// `SliderHighlightSkin`：三条 1px 高光线（alpha 0.7 / 1 / 0.4）。
fn paint_slider_highlight(p: &mut Painter, node: &Node, w: f32, h: f32) {
    let theme = style_color_value(node, "themeColor").unwrap_or(rgb(0x00, 0x66, 0xCC));
    let vertical = get_bool(node, "vertical");
    if vertical {
        for (off, alpha) in [(0.0, 0.7), (-1.0, 1.0), (-2.0, 0.4)] {
            p.vline(w / 2.0 + off, 0.0, h, with_alpha(theme, alpha), 1.0);
        }
    } else {
        for (off, alpha) in [(0.0, 0.7), (-1.0, 1.0), (-2.0, 0.4)] {
            p.hline(0.0, h / 2.0 + off, w, with_alpha(theme, alpha), 1.0);
        }
    }
}

/// `SliderThumbHighlightSkin` / `SliderThumbNoGripHighlightSkin`。
fn paint_slider_thumb(p: &mut Painter, node: &Node, w: f32, h: f32, no_grip: bool) {
    let corner_radius = get_number(node, "cornerRadius").unwrap_or(4.0);
    let radius = (corner_radius - 1.0).max(0.0);
    let cr: [f32; 4] = [0.0, radius, radius, 0.0];
    let cr1: [f32; 4] = [0.0, (radius - 1.0).max(0.0), (radius - 1.0).max(0.0), 0.0];
    let vertical = get_bool(node, "vertical");
    let border_color = style_color_value(node, "borderColor").unwrap_or(rgb(0xC0, 0xC0, 0xC0));
    let theme = style_color_value(node, "themeColor").unwrap_or(rgb(0x00, 0x72, 0xBC));
    let background = style_color_value(node, "backgroundColor").unwrap_or(0xFF_FFFF_FF);
    let mut fill_colors = style_colors(node, "fillColors").unwrap_or_else(|| vec![0xFF_FFFF_FF, 0xFF_EF_EF_EF]);
    if fill_colors.len() == 1 {
        fill_colors.push(fill_colors[0]);
    }
    let fill_alphas = get_alphas(node, "fillAlphas", fill_colors.len());
    let highlight_alphas = style_numbers(node, "highlightAlphas").unwrap_or_else(|| vec![0.45, 0.0]);
    let der = halo_derived(theme, border_color, fill_colors[0], fill_colors[1]);

    let grad_v = |colors: &[u32], alphas: &[f32]| -> Fill {
        vgrad_stops(
            &colors
                .iter()
                .zip(alphas.iter().cycle())
                .map(|(&c, &a)| (0.0, c, a))
                .collect::<Vec<_>>(),
        )
    };
    let _ = grad_v;
    let two_stop = |colors: &[u32], alphas: &[f32], horizontal: bool| -> Fill {
        let stops: Vec<(f32, u32, f32)> = colors
            .iter()
            .take(2)
            .zip(alphas.iter().take(2).cycle())
            .enumerate()
            .map(|(i, (&c, &a))| (if i == 0 { 0.0 } else { 1.0 }, c, a))
            .collect();
        if horizontal {
            hgrad_stops(&stops)
        } else {
            vgrad_stops(&stops)
        }
    };

    // 不透明底衬
    p.round_corners_fill(1.0, 0.0, (w - 3.0).max(0.0), h, cr, &Fill::Solid(background));
    match skin_state_name(node) {
        "thumbOverSkin" => {
            let over_fill = if fill_colors.len() > 2 {
                vec![fill_colors[2], fill_colors.get(3).copied().unwrap_or(fill_colors[2])]
            } else {
                vec![fill_colors[0], fill_colors[1]]
            };
            let over_alphas = if fill_alphas.len() > 2 {
                vec![fill_alphas[2], fill_alphas.get(3).copied().unwrap_or(fill_alphas[2])]
            } else {
                vec![fill_alphas[0], fill_alphas[1]]
            };
            p.round_corners_border_fill(1.0, 0.0, (w - 3.0).max(0.0), h, cr, &two_stop(&[theme, der.theme_drk1], &[1.0, 1.0], !vertical), &two_stop(&over_fill, &over_alphas, !vertical), 1.0, cr1);
        }
        "thumbDownSkin" => {
            p.round_corners_border_fill(1.0, 0.0, (w - 3.0).max(0.0), h, cr, &two_stop(&[theme, der.theme_drk2], &[1.0, 1.0], !vertical), &two_stop(&[der.fill_press1, der.fill_press2], &[1.0, 1.0], !vertical), 1.0, cr1);
        }
        "thumbDisabledSkin" => {
            p.round_corners_fill(1.0, 0.0, (w - 3.0).max(0.0), h, cr, &Fill::Solid(with_alpha(0xFF_99_99_99, 0.5)));
            p.round_corners_fill(1.0, 1.0, (w - 4.0).max(0.0), (h - 2.0).max(0.0), cr1, &Fill::Solid(with_alpha(0xFF_FFFF_FF, 0.5)));
        }
        _ => {
            // thumbUpSkin
            p.round_corners_border_fill(1.0, 0.0, (w - 3.0).max(0.0), h, cr, &two_stop(&[border_color, der.border_drk1], &[1.0, 1.0], !vertical), &two_stop(&[fill_colors[0], fill_colors[1]], &[fill_alphas[0], fill_alphas.get(1).copied().unwrap_or(fill_alphas[0])], !vertical), 1.0, cr1);
            let hl = vgrad_stops(&[(0.0, 0xFF_FFFF_FF, *highlight_alphas.first().unwrap_or(&0.45)), (1.0, 0xFF_FFFF_FF, *highlight_alphas.get(1).unwrap_or(&0.0))]);
            if vertical {
                p.round_corners_fill(1.0, 1.0, (w - 4.0).max(0.0), ((h - 2.0) / 2.0).max(0.0), cr1, &hl);
            } else {
                let hl_h = hgrad_stops(&[(0.0, 0xFF_FFFF_FF, *highlight_alphas.first().unwrap_or(&0.45)), (1.0, 0xFF_FFFF_FF, *highlight_alphas.get(1).unwrap_or(&0.0))]);
                p.round_corners_fill(1.0, 0.0, ((w - 4.0) / 2.0).max(0.0), (h - 2.0).max(0.0), [0.0; 4], &hl_h);
            }
        }
    }
    // grip（HighlightSkin 专属；NoGrip 跳过）
    if !no_grip {
        if vertical {
            let grip_w = (w / 2.0 - 4.0).floor();
            let top_y = (h / 2.0 - 2.5).floor();
            for k in 0..5 {
                p.vline(grip_w + k as f32 * 2.0, top_y, 5.0, with_alpha(0xFF_00_00_00, 0.4), 1.0);
            }
        } else {
            let grip_w = (w / 2.0 - 4.0).floor();
            for dy in [-4.0f32, -2.0, 0.0, 2.0, 4.0] {
                p.hline(grip_w, (h / 2.0 + dy).floor(), 5.0, with_alpha(0xFF_00_00_00, 0.4), 1.0);
            }
        }
    }
}

/// `TabPopUpButtonSkin`：标签体（上/过/禁用）+ 底部阴影线。
fn paint_tab_pop_up(p: &mut Painter, node: &Node, w: f32, h: f32) {
    let corner_radius = get_number(node, "cornerRadius").unwrap_or(4.0);
    let cr: [f32; 4] = [corner_radius, corner_radius, 0.0, 0.0];
    let cr2: [f32; 4] = [(corner_radius - 2.0).max(0.0), (corner_radius - 2.0).max(0.0), 0.0, 0.0];
    let mut fill_colors = style_colors(node, "fillColors").unwrap_or_else(|| vec![0xFF_FFFF_FF, 0xFF_EF_EF_EF]);
    if fill_colors.len() == 1 {
        fill_colors.push(fill_colors[0]);
    }
    let fill_alphas = get_alphas(node, "fillAlphas", fill_colors.len());
    let highlight_alphas = style_numbers(node, "highlightAlphas").unwrap_or_else(|| vec![0.45, 0.0]);
    let border_color = style_color_value(node, "borderColor").unwrap_or(rgb(0xC0, 0xC0, 0xC0));
    let theme = style_color_value(node, "themeColor").unwrap_or(rgb(0x00, 0x72, 0xBC));
    let background = style_color_value(node, "backgroundColor").unwrap_or(0xFF_FFFF_FF);
    let background_alpha = get_number(node, "backgroundAlpha").unwrap_or(1.0);
    let der = halo_derived(theme, border_color, fill_colors[0], fill_colors[1]);
    let false_fill = vec![adjust_brightness2(fill_colors[0], -5.0), adjust_brightness2(fill_colors[1], -5.0)];
    let draw_bottom_line = get_bool_or(node, "drawBottomLine", false);
    let two = |colors: &[u32], alphas: &[f32]| -> Fill {
        vgrad_stops(&colors.iter().take(2).zip(alphas.iter().take(2).cycle()).enumerate().map(|(i, (&c, &a))| (if i == 0 { 0.0 } else { 1.0 }, c, a)).collect::<Vec<_>>())
    };
    let hl = vgrad_stops(&[(0.0, 0xFF_FFFF_FF, *highlight_alphas.first().unwrap_or(&0.45)), (1.0, 0xFF_FFFF_FF, *highlight_alphas.get(1).unwrap_or(&0.0))]);
    let shadow_lines = |p: &mut Painter| {
        p.hline(0.0, (h - 2.0).max(0.0), w, with_alpha(0xFF_00_00_00, 0.09), 1.0);
        p.hline(0.0, (h - 3.0).max(0.0), w, with_alpha(0xFF_00_00_00, 0.03), 1.0);
    };
    match skin_state_name(node) {
        "popUpOverSkin" | "overSkin" => {
            let over_fill = if fill_colors.len() > 2 {
                vec![der.fill_bright1, der.fill_bright2]
            } else {
                vec![der.fill_bright1, der.fill_bright2]
            };
            let over_alphas = if fill_alphas.len() > 2 {
                vec![fill_alphas[2], fill_alphas.get(3).copied().unwrap_or(fill_alphas[2])]
            } else {
                vec![fill_alphas[0], fill_alphas[1]]
            };
            p.round_corners_border_fill(0.0, 0.0, w, (h - 1.0).max(0.0), cr, &two(&[theme, der.theme_drk2], &[1.0, 1.0]), &two(&over_fill, &over_alphas), 1.0, cr2);
            p.round_corners_fill(1.0, 1.0, (w - 2.0).max(0.0), ((h - 2.0) / 2.0).max(0.0), cr2, &hl);
            if draw_bottom_line {
                p.hline(0.0, (h - 1.0).max(0.0), w, with_alpha(border_color, *fill_alphas.get(1).unwrap_or(&1.0)), 1.0);
            }
            shadow_lines(p);
        }
        "disabledSkin" => {
            let dis_alphas = vec![(fill_alphas[0] - 0.15).max(0.0), (fill_alphas.get(1).copied().unwrap_or(1.0) - 0.15).max(0.0)];
            p.round_corners_border_fill(0.0, 0.0, w, (h - 1.0).max(0.0), cr, &two(&[der.border_drk1, border_color], &[0.5, 0.5]), &two(&[fill_colors[0], fill_colors[1]], &dis_alphas), 1.0, cr2);
            if draw_bottom_line {
                p.hline(0.0, (h - 1.0).max(0.0), w, with_alpha(border_color, *fill_alphas.get(1).unwrap_or(&1.0)), 1.0);
            }
            shadow_lines(p);
        }
        "popUpDownSkin" | "downSkin" | "selectedUpSkin" | "selectedDownSkin" | "selectedOverSkin" | "selectedDisabledSkin" => {
            p.round_corners_border_fill(0.0, 0.0, w, (h - 1.0).max(0.0), cr, &two(&[der.border_drk1, border_color], &[1.0, 1.0]), &Fill::Solid(with_alpha(background, background_alpha)), 1.0, cr2);
            if draw_bottom_line {
                p.hline(1.0, (h - 1.0).max(0.0), (w - 2.0).max(0.0), with_alpha(background, background_alpha), 1.0);
            }
        }
        _ => {
            // upSkin
            p.round_corners_border_fill(0.0, 0.0, w, (h - 1.0).max(0.0), cr, &two(&[der.border_drk1, border_color], &[1.0, 1.0]), &two(&false_fill, &[fill_alphas[0], fill_alphas.get(1).copied().unwrap_or(1.0)]), 1.0, cr2);
            p.round_corners_fill(1.0, 1.0, (w - 2.0).max(0.0), ((h - 2.0) / 2.0).max(0.0), cr2, &hl);
            if draw_bottom_line {
                p.hline(0.0, (h - 1.0).max(0.0), w, with_alpha(border_color, *fill_alphas.get(1).unwrap_or(&1.0)), 1.0);
            }
            shadow_lines(p);
        }
    }
}

/// `TreeGridItemRenderer` 的树干线（trunk）：逐行对照 Legacy
/// `updateDisplayList` 的 trunk 绘制。数据来自节点样式
/// （`depth` / `indent` / `indentationGap` / `trunkOffsetTop` /
/// `trunkOffsetBottom` / `hasSibling` / `hasChildren`，披露图标几何
/// `disclosureIconWidth/Height/Y`，默认 11×11 竖直居中）。
/// Legacy `lineStyle(1, 0xFFFFFF, 0.5)` 的 1px 线以路径为中心，
/// 故以 `x - 0.5` / `y - 0.5` 绘制。
fn paint_treegrid_trunk(p: &mut Painter, node: &Node, h: f32) {
    let depth = get_number(node, "depth").unwrap_or(0.0).round().max(0.0) as i32;
    let indent = get_number(node, "indent").unwrap_or(0.0);
    let gap = get_number(node, "indentationGap").unwrap_or(15.0);
    let off_top = get_number(node, "trunkOffsetTop").unwrap_or(0.0);
    let off_bot = get_number(node, "trunkOffsetBottom").unwrap_or(0.0);
    let has_sibling = get_bool(node, "hasSibling");
    let has_children = get_bool(node, "hasChildren");
    let icon_w = get_number(node, "disclosureIconWidth").unwrap_or(11.0);
    let icon_h = get_number(node, "disclosureIconHeight").unwrap_or(11.0);
    let icon_y = get_number(node, "disclosureIconY").unwrap_or(((h - icon_h) * 0.5).max(0.0));
    let line = with_alpha(0xFFFF_FFFF, 0.5);
    // 祖先层级竖线：x = 5 + i * gap + icon_w / 2，y ∈ [-off_top, h + off_bot]
    for i in 0..depth.saturating_sub(1) {
        let x = 5.0 + i as f32 * gap + icon_w * 0.5;
        p.vline(x - 0.5, -off_top, h + off_top + off_bot, line, 1.0);
    }
    // 当前层级：披露图标的 x 起点（Legacy disclosureIcon.x = indent + 5，
    // 其后 startx = icon.x + icon.width；竖线过图标中心）。
    let icon_x = indent + 5.0;
    let icon_cx = icon_x + icon_w * 0.5;
    if has_children {
        // 图标上方竖线
        p.vline(icon_cx - 0.5, -off_top, icon_y + off_top, line, 1.0);
        // 有兄弟时图标下方继续竖线
        if has_sibling {
            p.vline(icon_cx - 0.5, icon_y + icon_h, (h + off_bot - icon_y - icon_h).max(0.0), line, 1.0);
        }
        // 图标右缘起水平线，延伸 indentationGap / 3
        p.hline(icon_x + icon_w - 0.5, icon_y + icon_h * 0.5 - 0.5, gap / 3.0, line, 1.0);
    } else {
        // 叶子（披露图标不可见）：竖线止于 hasSibling ? 底边 : 图标中心，
        // 水平线自图标中心起延伸 indentationGap / 3。
        let endy = if has_sibling { h + off_bot } else { icon_y + icon_h * 0.5 };
        p.vline(icon_cx - 0.5, -off_top, (endy + off_top).max(0.0), line, 1.0);
        p.hline(icon_cx - 0.5, icon_y + icon_h * 0.5 - 0.5, gap / 3.0, line, 1.0);
    }
}

/// 节点是否携带 `TreeGridListData` 样式（用于决定是否画树干线）。
fn has_treegrid_list_data(node: &Node) -> bool {
    ["depth", "indent", "indentationGap", "trunkOffsetTop", "trunkOffsetBottom"]
        .iter()
        .any(|k| get_number(node, k).is_some())
        || get_bool(node, "hasSibling")
        || get_bool(node, "hasChildren")
}

fn panel_header_height(node: &Node, default: f32) -> f32 {
    get_number(node, "headerHeight").unwrap_or(default).max(0.0)
}

fn panel_border_color(node: &Node, default: u32) -> u32 {
    style_color_value(node, "borderColor").unwrap_or(default)
}

/// 绘制按钮内嵌图标（`icon` 样式 override）：zoom_in / zoom_out / icon_refresh。
fn paint_button_icon(p: &mut Painter, node: &Node, w: f32, h: f32) {
    let Some(icon) = get_str(node, "icon") else { return };
    if icon.is_empty() {
        return;
    }
    let s = 16.0f32;
    let bx = ((w - s) * 0.5).max(0.0);
    let by = ((h - s) * 0.5).max(0.0);
    match icon {
        "zoom_in" | "zoom_out" => {
            let zoom_in = icon == "zoom_in";
            let (ring, glass) = if zoom_in {
                (rgb(0x2B, 0x6C, 0xC4), rgb(0x74, 0xB8, 0xF5))
            } else {
                (rgb(0x2F, 0x8A, 0x3E), rgb(0xB8, 0xE6, 0xBE))
            };
            // 手柄（右下斜线）
            p.line(bx + 9.2, by + 9.2, bx + 13.2, by + 13.2, 2.6, rgb(0xC2, 0x45, 0x22));
            p.line(bx + 9.4, by + 9.4, bx + 12.7, by + 12.7, 1.1, rgb(0xF4, 0x8D, 0x4E));
            // 镜片
            p.ellipse(
                bx + 6.2,
                by + 6.2,
                4.6,
                4.6,
                Some(&Fill::Solid(glass)),
                Some((ring, 1.8)),
            );
            p.line(bx + 3.6, by + 4.7, bx + 4.9, by + 3.4, 1.1, rgb(0xFF, 0xFF, 0xFF));
            if zoom_in {
                p.line(bx + 6.2, by + 4.0, bx + 6.2, by + 8.4, 1.3, rgb(0xFF, 0xFF, 0xFF));
                p.line(bx + 4.0, by + 6.2, bx + 8.4, by + 6.2, 1.3, rgb(0xFF, 0xFF, 0xFF));
            } else {
                p.line(bx + 4.0, by + 6.2, bx + 8.4, by + 6.2, 1.3, rgb(0xFF, 0xFF, 0xFF));
            }
        }
        "icon_refresh" => {
            let cx = bx + 8.0;
            let cy = by + 8.0;
            let r = 5.2f32;
            let c = rgb(0x3B, 0x7D, 0xD8);
            let mut prev: Option<(f32, f32)> = None;
            for i in 0..=24 {
                let a = 0.55 + (i as f32 / 24.0) * std::f32::consts::TAU * 0.82;
                let pt = (cx + a.cos() * r, cy + a.sin() * r);
                if let Some(q) = prev {
                    p.line(q.0, q.1, pt.0, pt.1, 1.7, c);
                }
                prev = Some(pt);
            }
            // 箭头
            let a = 0.55f32;
            let tip = (cx + a.cos() * (r + 1.4), cy + a.sin() * (r + 1.4));
            p.triangle(
                tip,
                (cx + (a + 0.55).cos() * (r - 0.7), cy + (a + 0.55).sin() * (r - 0.7)),
                (cx + (a - 0.15).cos() * (r + 2.2), cy + (a - 0.15).sin() * (r + 2.2)),
                &Fill::Solid(c),
            );
        }
        _ => {}
    }
}

fn paint_skin(
    p: &mut Painter,
    tree: &Tree,
    id: NodeId,
    node: &Node,
    role: &str,
    parent_class: Option<&str>,
    w: f32,
    h: f32,
    sel: bool,
) {
    let h = h.max(0.0);
    match role {
        #[cfg(test)]
        "__probe" => {
            // 诊断探针：probeKind 0=垂直黑→白渐变矩形；1=水平黑→白；2=红色 1px hline(y=1)。
            match get_number(node, "probeKind").unwrap_or(0.0) as i32 {
                0 => p.round_corners_fill(0.0, 0.0, w, h, [0.0; 4], &vgrad_stops(&[(0.0, 0xFF00_0000, 1.0), (1.0, 0xFFFF_FFFF, 1.0)])),
                1 => p.round_corners_fill(0.0, 0.0, w, h, [0.0; 4], &hgrad_stops(&[(0.0, 0xFF00_0000, 1.0), (1.0, 0xFFFF_FFFF, 1.0)])),
                _ => p.hline(0.0, 1.0, w, 0xFFFF_0000, 1.0),
            }
        }
        "button" => {
            let sel_bg = sel
                || get_bool(node, "button_pressed")
                || matches!(node.background_color, Some(c) if c.to_argb() == rgb(0xDD, 0xDD, 0xDD));
            if sel_bg {
                p.round_box(
                    0.0,
                    0.0,
                    w,
                    h,
                    4.0,
                    Some(&Fill::vgrad_mid(rgb(0x6A, 0xB0, 0xF5), rgb(0x3F, 0x86, 0xD8), rgb(0x2A, 0x66, 0xB5))),
                    Some((rgb(0x1E, 0x4F, 0x8C), 1.0)),
                );
                if h > 3.0 {
                    p.hline(3.0, 1.5, (w - 6.0).max(0.0), with_alpha(0xFFFF_FFFF, 0.55), 1.0);
                }
            } else {
                let (top, mid, bot, border) = match node.background_color {
                    Some(c) if c.to_argb() != rgb(0xDD, 0xDD, 0xDD) => {
                        let b = c.to_argb();
                        (lighten(b, 0.35), b, darken(b, 0.12), darken(b, 0.35))
                    }
                    _ => (
                        rgb(0xFE, 0xFE, 0xFE),
                        rgb(0xEC, 0xEC, 0xEC),
                        rgb(0xD2, 0xD2, 0xD2),
                        rgb(0x98, 0x98, 0x98),
                    ),
                };
                p.round_box(0.0, 0.0, w, h, 4.0, Some(&Fill::vgrad_mid(top, mid, bot)), Some((border, 1.0)));
                if h > 4.0 {
                    p.hline(2.0, 1.5, (w - 4.0).max(0.0), with_alpha(0xFFFF_FFFF, 0.9), 1.0);
                }
            }
            paint_button_icon(p, node, w, h);
        }
        "canvasbutton" => {
            // 自绘蓝色渐变按钮 + 高光/底部阴影
            p.round_box(
                0.0,
                0.0,
                w,
                h,
                6.0,
                Some(&Fill::vgrad_mid(rgb(0x7C, 0xBD, 0xF7), rgb(0x4A, 0x93, 0xDE), rgb(0x2C, 0x6A, 0xB2))),
                Some((rgb(0x1F, 0x54, 0x90), 1.0)),
            );
            if h > 6.0 {
                p.round_fill(2.0, 1.5, (w - 4.0).max(0.0), (h * 0.42).min(h - 3.0), 4.0, &Fill::Solid(with_alpha(0xFFFF_FFFF, 0.22)));
                p.hline(4.0, h - 2.0, (w - 8.0).max(0.0), with_alpha(0x0000_0000, 0.18), 1.0);
            }
        }
        "checkbox" => {
            let by = ((h - 14.0) * 0.5).max(0.0) + 0.5;
            p.round_box(
                1.0,
                by,
                14.0,
                14.0,
                2.0,
                Some(&Fill::vgrad(rgb(0xFF, 0xFF, 0xFF), rgb(0xD9, 0xD9, 0xD9))),
                Some((rgb(0x7F, 0x7F, 0x7F), 1.0)),
            );
            if sel {
                p.line(4.2, by + 7.0, 7.0, by + 10.0, 2.2, rgb(0x00, 0x66, 0xCC));
                p.line(7.0, by + 10.0, 11.8, by + 3.6, 2.2, rgb(0x00, 0x66, 0xCC));
            }
        }
        "radio" => {
            let cy = h * 0.5;
            let cx = 8.0;
            p.ellipse(
                cx,
                cy,
                6.5,
                6.5,
                Some(&Fill::vgrad(rgb(0xFF, 0xFF, 0xFF), rgb(0xD9, 0xD9, 0xD9))),
                Some((rgb(0x7F, 0x7F, 0x7F), 1.0)),
            );
            if sel {
                p.ellipse(cx, cy, 3.2, 3.2, Some(&Fill::Solid(rgb(0x00, 0x66, 0xCC))), Some((rgb(0x00, 0x44, 0x8C), 0.8)));
            }
        }
        "textinput" | "textarea" => {
            let prompting = node.class_name.starts_with("flexlib.controls.Prompting");
            let focused = get_bool(node, "input_focused");
            let (border_c, border_w) = if focused {
                (rgb(0x4A, 0x90, 0xE2), 1.5)
            } else {
                (rgb(0xA6, 0xA6, 0xA6), 1.0)
            };
            p.round_box(
                0.0,
                0.0,
                w,
                h,
                2.0,
                Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))),
                Some((border_c, border_w)),
            );
            if prompting {
                // 提示态带一点淡蓝内高光
                if w > 4.0 && h > 4.0 {
                    p.round_box(1.0, 1.0, w - 2.0, h - 2.0, 1.0, None, Some((rgb(0xE2, 0xE9, 0xF2), 1.0)));
                }
            }
            if role == "textarea" && h > 3.0 {
                p.hline(1.0, 1.0, w - 2.0, rgb(0xE8, 0xE8, 0xE8), 1.0);
            }
        }
        "combobox" => {
            let aw = 20.0f32.min(w);
            p.round_box(
                0.0,
                0.0,
                w,
                h,
                3.0,
                Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))),
                Some((rgb(0xA6, 0xA6, 0xA6), 1.0)),
            );
            if w > aw + 2.0 {
                p.round_fill(w - aw - 1.0, 1.0, aw - 1.0, (h - 2.0).max(0.0), 2.0, &Fill::vgrad(rgb(0xF8, 0xF8, 0xF8), rgb(0xD2, 0xD2, 0xD2)));
                p.vline(w - aw, 1.0, h - 2.0, rgb(0xA6, 0xA6, 0xA6), 1.0);
                let cx = w - aw * 0.5;
                let cy = h * 0.5;
                p.triangle((cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 2.6), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
            }
        }
        "numericstepper" => {
            let bw = 15.0f32.min(w);
            p.round_box(
                0.0,
                0.0,
                w,
                h,
                2.0,
                Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))),
                Some((rgb(0xA6, 0xA6, 0xA6), 1.0)),
            );
            if w > bw + 2.0 && h > 4.0 {
                let bx = w - bw - 1.0;
                let half = (h - 2.0) * 0.5;
                p.round_fill(bx, 1.0, bw, half, 1.5, &Fill::vgrad(rgb(0xF8, 0xF8, 0xF8), rgb(0xDA, 0xDA, 0xDA)));
                p.round_fill(bx, 1.0 + half, bw, half, 1.5, &Fill::vgrad(rgb(0xF0, 0xF0, 0xF0), rgb(0xCE, 0xCE, 0xCE)));
                p.vline(bx, 1.0, h - 2.0, rgb(0xA6, 0xA6, 0xA6), 1.0);
                p.hline(bx, 1.0 + half, bw, rgb(0xB8, 0xB8, 0xB8), 1.0);
                let cx = bx + bw * 0.5;
                p.triangle((cx - 3.0, 1.0 + half * 0.62), (cx + 3.0, 1.0 + half * 0.62), (cx, 1.0 + half * 0.28), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
                p.triangle((cx - 3.0, 1.0 + half + half * 0.38), (cx + 3.0, 1.0 + half + half * 0.38), (cx, 1.0 + half + half * 0.72), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
            }
        }
        "colorpicker" => {
            let aw = 16.0f32.min(w);
            let sw = color_of(node.background_color).unwrap_or(rgb(0x00, 0x00, 0x00));
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::Solid(sw)), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            if w > aw + 2.0 {
                p.round_fill(w - aw - 1.0, 1.0, aw - 1.0, (h - 2.0).max(0.0), 2.0, &Fill::vgrad(rgb(0xF8, 0xF8, 0xF8), rgb(0xD2, 0xD2, 0xD2)));
                p.vline(w - aw, 1.0, h - 2.0, rgb(0x8C, 0x8C, 0x8C), 1.0);
                let cx = w - aw * 0.5;
                let cy = h * 0.5;
                p.triangle((cx - 3.5, cy - 1.8), (cx + 3.5, cy - 1.8), (cx, cy + 2.4), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
            }
        }
        "list" => {
            p.round_box(
                0.0,
                0.0,
                w,
                h,
                2.0,
                Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))),
                Some((rgb(0xA6, 0xA6, 0xA6), 1.0)),
            );
        }
        "label" if matches!(parent_class, Some("mx.controls.List") | Some("mx.controls.DataGrid")) => {
            if is_selected_row_label(node, parent_class) {
                p.round_fill(1.0, 0.0, (w - 2.0).max(0.0), h, 0.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            } else {
                p.hline(0.0, h - 1.0, w, rgb(0xEE, 0xEE, 0xEE), 1.0);
            }
        }
        "vrule" => {
            p.vline((w - 1.0) * 0.5, 0.0, h, rgb(0xC4, 0xCC, 0xD4), 1.0);
        }
        "panel" => {
            let hh = panel_header_height(node, 26.0).min(h);
            let border = panel_border_color(node, rgb(0xA6, 0xC7, 0xD8));
            let radius = get_number(node, "cornerRadius").unwrap_or(4.0);
            p.frame_header(
                w,
                h,
                hh,
                radius,
                rgb(0xFF, 0xFF, 0xFF),
                lighten(border, 0.68),
                lighten(border, 0.60),
                border,
            );
        }
        "titlewindow" => {
            let hh = panel_header_height(node, 28.0).min(h);
            let border = panel_border_color(node, rgb(0xA6, 0xC7, 0xD8));
            let radius = get_number(node, "cornerRadius").unwrap_or(6.0);
            p.frame_header(
                w,
                h,
                hh,
                radius,
                rgb(0xFF, 0xFF, 0xFF),
                lighten(border, 0.68),
                lighten(border, 0.60),
                border,
            );
            if get_bool_or(node, "showCloseButton", true) && w > 24.0 && h > 12.0 {
                // 关闭按钮
                let (cx, cy) = (w - 14.0, (hh * 0.5).min(14.0));
                p.ellipse(cx, cy, 6.0, 6.0, Some(&Fill::vgrad(rgb(0xF6, 0xF6, 0xF6), rgb(0xC8, 0xC8, 0xC8))), Some((rgb(0x8A, 0x8A, 0x8A), 1.0)));
                p.line(cx - 2.5, cy - 2.5, cx + 2.5, cy + 2.5, 1.4, rgb(0x44, 0x44, 0x44));
                p.line(cx + 2.5, cy - 2.5, cx - 2.5, cy + 2.5, 1.4, rgb(0x44, 0x44, 0x44));
            }
        }
        "controlbar" => {
            p.round_box(0.0, 0.0, w, h, 0.0, Some(&Fill::vgrad(rgb(0xEE, 0xEE, 0xEE), rgb(0xCF, 0xCF, 0xCF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "applicationcontrolbar" => {
            // Halo `ApplicationControlBar`：浅蓝垂直渐变（默认 #F3F8F9 → #B5ECF1），
            // Halo `ApplicationControlBar` 默认深到深蓝渐变，可通过 fillColors/fillAlphas 覆盖。
            let mut colors = style_colors(node, "fillColors")
                .unwrap_or_else(|| vec![rgb(0xF3, 0xF8, 0xF9), rgb(0xB5, 0xEC, 0xF1)]);
            if colors.len() == 1 {
                colors.push(colors[0]);
            }
            let ratios = get_ratios(node, "fillColorRatios", colors.len());
            let alphas = style_numbers(node, "fillAlphas")
                .filter(|v| v.len() == colors.len())
                .unwrap_or_else(|| vec![1.0; colors.len()]);
            let stops: Vec<(f32, u32, f32)> = colors
                .iter()
                .enumerate()
                .map(|(i, &c)| (ratios.get(i).copied().unwrap_or(0.5), c, alphas.get(i).copied().unwrap_or(1.0)))
                .collect();
            let fill = vgrad_stops(&stops);
            let radius = get_number(node, "cornerRadius").unwrap_or(node.corner_radius);
            let cr = if radius.is_finite() { radius.max(0.0) } else { 0.0 };
            let border = style_color_value(node, "borderColor").unwrap_or(rgb(0xA6, 0xC7, 0xD8));
            p.round_box(0.0, 0.0, w, h, cr, Some(&fill), Some((border, 1.0)));
        }
        "windowshade" => {
            let collapsed = get_bool(node, "collapsed")
                || matches!(node.background_color, Some(c) if c.to_argb() == rgb(0xEF, 0xEF, 0xEF));
            let hh = 22.0f32.min(h);
            let body_h = if collapsed { hh } else { h };
            p.frame_header(w, body_h, hh, 4.0, rgb(0xFF, 0xFF, 0xFF), rgb(0xF6, 0xF6, 0xF6), rgb(0xD4, 0xD4, 0xD4), rgb(0xA6, 0xA6, 0xA6));
            let cy = hh * 0.5;
            if collapsed {
                p.triangle((9.0, cy - 5.0), (9.0, cy + 5.0), (15.0, cy), &Fill::Solid(rgb(0x40, 0x40, 0x40)));
            } else {
                p.triangle((8.0, cy - 3.0), (16.0, cy - 3.0), (12.0, cy + 3.5), &Fill::Solid(rgb(0x40, 0x40, 0x40)));
            }
            if !collapsed {
                // 内容区轻微内阴影
                p.round_fill(1.0, hh + 1.0, (w - 2.0).max(0.0), (h - hh - 2.0).max(0.0), 3.0, &Fill::Solid(rgb(0xFF, 0xFF, 0xFF)));
            }
        }
        "accordion" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "accordionheader" => {
            let vertical = w < h;
            if sel {
                p.round_box(1.0, 1.0, w - 2.0, h - 2.0, 2.0, Some(&Fill::vgrad_mid(rgb(0x67, 0xAA, 0xEE), rgb(0x3E, 0x82, 0xD2), rgb(0x2A, 0x63, 0xAE))), Some((rgb(0x1E, 0x4E, 0x8A), 1.0)));
                if vertical {
                    p.triangle((w * 0.5 - 4.0, 14.0), (w * 0.5 + 4.0, 14.0), (w * 0.5, 20.0), &Fill::Solid(rgb(0xFF, 0xFF, 0xFF)));
                }
            } else {
                p.round_box(1.0, 1.0, w - 2.0, h - 2.0, 2.0, Some(&Fill::vgrad_mid(rgb(0xF8, 0xF8, 0xF8), rgb(0xE4, 0xE4, 0xE4), rgb(0xCC, 0xCC, 0xCC))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
                if vertical {
                    p.triangle((w * 0.5 - 2.5, 15.0), (w * 0.5 + 2.5, 15.0), (w * 0.5 + 2.5, 21.0), &Fill::Solid(rgb(0x55, 0x55, 0x55)));
                    p.triangle((w * 0.5 - 2.5, 15.0), (w * 0.5 - 2.5, 21.0), (w * 0.5 + 2.5, 21.0), &Fill::Solid(rgb(0x55, 0x55, 0x55)));
                } else {
                    p.triangle((10.0, h * 0.5 - 3.5), (10.0, h * 0.5 + 3.5), (15.0, h * 0.5), &Fill::Solid(rgb(0x55, 0x55, 0x55)));
                }
            }
        }
        "supertabnav" => {
            // 内容面板与标签栏底线
            p.round_fill(0.0, 0.0, w, h, 4.0, &Fill::Solid(rgb(0xFF, 0xFF, 0xFF)));
            p.round_box(0.0, 22.0, w, (h - 22.0).max(0.0), 3.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            p.hline(1.0, 22.0, (w - 2.0).max(0.0), rgb(0xA6, 0xA6, 0xA6), 1.0);
        }
        "tabbar" => {
            p.round_box(0.0, 0.0, w, h, 0.0, Some(&Fill::vgrad(rgb(0xEC, 0xEC, 0xEC), rgb(0xD2, 0xD2, 0xD2))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "tab" => {
            if sel {
                p.round_box(0.0, 1.0, w, (h - 1.0).max(0.0), 4.0, Some(&Fill::vgrad(rgb(0xFF, 0xFF, 0xFF), rgb(0xF1, 0xF5, 0xFA))), Some((rgb(0x9B, 0xB4, 0xD0), 1.0)));
                p.round_fill(2.0, 1.5, (w - 4.0).max(0.0), 2.5, 1.0, &Fill::Solid(rgb(0x4A, 0x93, 0xDE)));
                p.hline(1.0, h - 1.0, (w - 2.0).max(0.0), rgb(0xFF, 0xFF, 0xFF), 1.5);
            } else {
                p.round_box(0.5, 3.0, (w - 1.0).max(0.0), (h - 3.0).max(0.0), 3.0, Some(&Fill::vgrad(rgb(0xE9, 0xE9, 0xE9), rgb(0xCF, 0xCF, 0xCF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            }
        }
        "supercontent" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "docker" => {
            p.round_box(0.0, 0.0, w, h, 0.0, Some(&Fill::Solid(rgb(0xF2, 0xF4, 0xF7))), Some((rgb(0xB0, 0xB8, 0xC2), 1.0)));
        }
        "popuptoolbar" => {
            // 标题栏（Panel 风格）：渐变底 + 折叠箭头。
            p.round_box(0.0, 0.0, w, 22.0f32.min(h), 3.0, Some(&Fill::vgrad_mid(rgb(0xF8, 0xF8, 0xF8), rgb(0xE4, 0xE4, 0xE4), rgb(0xCC, 0xCC, 0xCC))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            if w > 24.0 {
                let cx = w - 12.0;
                if get_bool(node, "open") {
                    p.triangle((cx - 4.0, 15.0), (cx + 4.0, 15.0), (cx, 9.0), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
                } else {
                    p.triangle((cx - 4.0, 9.0), (cx + 4.0, 9.0), (cx, 15.0), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
                }
            }
        }
        "toolbar" => {
            if sel {
                p.round_box(0.0, 0.0, w, h, 0.0, Some(&Fill::vgrad_mid(rgb(0x86, 0xCB, 0xF7), rgb(0x4A, 0x93, 0xDE), rgb(0x2A, 0x66, 0xB5))), Some((rgb(0x1E, 0x4F, 0x8C), 1.0)));
            } else {
                p.round_box(0.0, 0.0, w, h, 0.0, Some(&Fill::vgrad_mid(rgb(0xFA, 0xFA, 0xFA), rgb(0xE6, 0xE6, 0xE6), rgb(0xCF, 0xCF, 0xCF))), Some((rgb(0xA0, 0xA0, 0xA0), 1.0)));
            }
            // 拖动手柄圆点
            let mut gy = (h * 0.5 - 8.0).max(3.0);
            let gx = 8.0;
            for _ in 0..3 {
                p.ellipse(gx, gy, 1.2, 1.2, Some(&Fill::Solid(rgb(0x6E, 0x78, 0x84))), None);
                p.ellipse(gx + 4.0, gy, 1.2, 1.2, Some(&Fill::Solid(rgb(0x6E, 0x78, 0x84))), None);
                gy += 5.0;
            }
            // 右侧折叠箭头
            if w > 24.0 {
                let cx = w - 10.0;
                let cy = h * 0.5;
                p.triangle((cx + 3.0, cy - 3.0), (cx + 3.0, cy + 3.0), (cx - 2.0, cy), &Fill::Solid(rgb(0x55, 0x5F, 0x6A)));
            }
        }
        "scrollcanvas" => paint_scrollcanvas(p, node, w, h),
        "menu" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA0, 0xA0, 0xA0), 1.0)));
            // 箭头仅在对应方向确实可滚动时绘制（update_display_list 写入样式）。
            if node.class_name == "flexlib.controls.ScrollableArrowMenu" && w > 30.0 && h > 32.0 {
                let cx = w - 12.0;
                if get_bool(node, "hasUpArrow") {
                    p.triangle((cx - 3.5, 12.0), (cx + 3.5, 12.0), (cx, 7.5), &Fill::Solid(rgb(0x44, 0x44, 0x44)));
                }
                if get_bool(node, "hasDownArrow") {
                    p.triangle((cx - 3.5, h - 12.0), (cx + 3.5, h - 12.0), (cx, h - 7.5), &Fill::Solid(rgb(0x44, 0x44, 0x44)));
                }
            }
        }
        "menubar" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::vgrad_mid(rgb(0xFA, 0xFA, 0xFA), rgb(0xE4, 0xE4, 0xE4), rgb(0xCC, 0xCC, 0xCC))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "menuitem" => {
            if sel {
                p.round_fill(2.0, 0.0, (w - 4.0).max(0.0), h, 2.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            }
        }
        "menubaritem" => {
            if sel {
                p.round_fill(1.0, 1.0, (w - 2.0).max(0.0), (h - 2.0).max(0.0), 2.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            }
        }
        "popupbutton" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::vgrad_mid(rgb(0xFA, 0xFA, 0xFA), rgb(0xE4, 0xE4, 0xE4), rgb(0xC8, 0xC8, 0xC8))), Some((rgb(0x98, 0x98, 0x98), 1.0)));
            if w > 22.0 {
                let cx = w - 12.0;
                let cy = h * 0.5;
                p.triangle((cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 2.6), &Fill::Solid(rgb(0x33, 0x33, 0x33)));
            }
        }
        "verticalmenubar" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "verticalmenuitem" => {
            if sel {
                p.round_fill(2.0, 0.0, (w - 4.0).max(0.0), h, 3.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            } else {
                p.hline(8.0, h - 0.5, (w - 16.0).max(0.0), rgb(0xEC, 0xEC, 0xEC), 1.0);
            }
            if w > 20.0 {
                let cx = w - 12.0;
                let cy = h * 0.5;
                let c = if sel { rgb(0xFF, 0xFF, 0xFF) } else { rgb(0x66, 0x66, 0x66) };
                p.triangle((cx - 2.0, cy - 4.0), (cx - 2.0, cy + 4.0), (cx + 3.0, cy), &Fill::Solid(c));
            }
        }
        "datagrid" => {
            let article = get_bool(node, "articleStyle");
            let border = if article { rgb(0x00, 0x00, 0x00) } else { rgb(0xA6, 0xA6, 0xA6) };
            p.round_box(
                0.0,
                0.0,
                w,
                h,
                if article { 0.0 } else { 2.0 },
                Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))),
                Some((border, 1.0)),
            );
        }
        "datagridscrollbar" => paint_datagrid_scrollbar(p, node, w, h),
        "datagridcol" => {
            let article = get_bool(node, "articleStyle");
            let complex = get_bool(node, "complexHeader");
            if complex {
                // CNBlogs HeaderRender：白色表头，从左上角画出两条黑色斜线。
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::Solid(rgb(0xFF, 0xFF, 0xFF)));
                p.line(0.0, 0.0, w, h * 0.5, 0.5, rgb(0x00, 0x00, 0x00));
                p.line(0.0, 0.0, w * 0.5, h, 0.5, rgb(0x00, 0x00, 0x00));
            } else if article {
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::Solid(rgb(0xFF, 0xFF, 0xFF)));
            } else if get_bool(node, "footerRow") {
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::vgrad(rgb(0xF4, 0xF7, 0xFB), rgb(0xE4, 0xEB, 0xF3)));
            } else if get_bool(node, "groupHeader") || get_bool(node, "columnGroupHeader") {
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::vgrad(rgb(0xEA, 0xF1, 0xF8), rgb(0xD5, 0xE3, 0xF0)));
            } else {
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::vgrad_mid(rgb(0xF8, 0xF8, 0xF8), rgb(0xE8, 0xE8, 0xE8), rgb(0xD2, 0xD2, 0xD2)));
            }
            let vertical_grid = if article || complex { rgb(0x00, 0x00, 0x00) } else { rgb(0xBC, 0xBC, 0xBC) };
            let horizontal_grid = if article || complex { rgb(0x00, 0x00, 0x00) } else { rgb(0xA6, 0xA6, 0xA6) };
            let show_vertical_grid = if article || complex { w > 1.0 } else { w > 2.0 };
            if show_vertical_grid {
                p.vline(w - 1.0, 0.0, h, vertical_grid, 1.0);
            }
            p.hline(0.0, h - 1.0, w, horizontal_grid, 1.0);
            if !complex {
                let arrow = get_number(node, "sortArrow").unwrap_or(0.0);
                if arrow != 0.0 && w > 20.0 {
                    let cx = w - 11.0;
                    let cy = h * 0.5;
                    let c = if article { rgb(0x00, 0x00, 0x00) } else { rgb(0x33, 0x33, 0x33) };
                    if arrow > 0.0 {
                        p.triangle((cx - 4.0, cy + 2.0), (cx + 4.0, cy + 2.0), (cx, cy - 3.0), &Fill::Solid(c));
                    } else {
                        p.triangle((cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 3.0), &Fill::Solid(c));
                    }
                }
            }
        }
        "datagridcell" => {
            let article = get_bool(node, "articleStyle");
            let rollover = get_bool(node, "rollover");
            if article {
                let fill = if sel {
                    rgb(0x00, 0x99, 0xCC)
                } else if rollover {
                    rgb(0x99, 0xCC, 0xFF)
                } else {
                    rgb(0xFF, 0xFF, 0xFF)
                };
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::Solid(fill));
                p.hline(0.0, h - 1.0, w, rgb(0x00, 0x00, 0x00), 1.0);
                if w > 1.0 {
                    p.vline(w - 1.0, 0.0, h, rgb(0x00, 0x00, 0x00), 1.0);
                }
            } else if sel {
                p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            } else {
                p.hline(0.0, h - 1.0, w, rgb(0xE6, 0xE6, 0xE6), 1.0);
                if w > 2.0 {
                    p.vline(w - 1.0, 0.0, h - 1.0, rgb(0xF0, 0xF0, 0xF0), 1.0);
                }
            }
            // AdvancedDataGrid 的第一列保留最左侧的导航树，其他列不受影响。
            if get_number(node, "colIndex").unwrap_or(-1.0) == 0.0 && get_bool(node, "treeHasChildren") {
                let depth = get_number(node, "treeDepth").unwrap_or(0.0).max(0.0);
                let cx = 4.0 + depth * 14.0 + 5.0;
                let cy = h * 0.5;
                let c = if sel { rgb(0xFF, 0xFF, 0xFF) } else if article { rgb(0x00, 0x00, 0x00) } else { rgb(0x4A, 0x7F, 0xC0) };
                if get_bool(node, "treeExpanded") {
                    p.triangle((cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 3.0), &Fill::Solid(c));
                } else {
                    p.triangle((cx - 2.0, cy - 4.0), (cx - 2.0, cy + 4.0), (cx + 3.0, cy), &Fill::Solid(c));
                }
            }
        }
        "treegrid" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "treegridcol" => {
            p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::vgrad_mid(rgb(0xF8, 0xF8, 0xF8), rgb(0xE8, 0xE8, 0xE8), rgb(0xD2, 0xD2, 0xD2)));
            if w > 2.0 {
                p.vline(w - 1.0, 0.0, h, rgb(0xBC, 0xBC, 0xBC), 1.0);
            }
            p.hline(0.0, h - 1.0, w, rgb(0xA6, 0xA6, 0xA6), 1.0);
        }
        "treegridrow" => {
            if sel {
                p.round_fill(1.0, 0.0, (w - 2.0).max(0.0), h, 0.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            } else {
                p.hline(1.0, h - 1.0, (w - 2.0).max(0.0), rgb(0xE6, 0xE6, 0xE6), 1.0);
            }
            // 树干线（Legacy TreeGridItemRenderer.trunk，白@0.5）
            if has_treegrid_list_data(node) {
                paint_treegrid_trunk(p, node, h);
            }
            // 首列披露箭头 + item 图标；携带 list data 时按 Legacy
            // （披露图标 x = indent + 5，展开朝下/折叠朝右）定位。
            let icon_c = if sel { rgb(0xFF, 0xFF, 0xFF) } else { rgb(0x4A, 0x7F, 0xC0) };
            let cy = h * 0.5;
            if w > 30.0 {
                let has_data = has_treegrid_list_data(node);
                let ix = if has_data {
                    get_number(node, "indent").unwrap_or(0.0) + 5.0
                } else {
                    6.0
                };
                // 展开的分支箭头朝下，否则朝右。
                if get_bool(node, "open") {
                    p.triangle((ix, cy - 3.0), (ix + 5.0, cy - 3.0), (ix + 2.5, cy + 2.0), &Fill::Solid(icon_c));
                } else {
                    p.triangle((ix, cy - 3.0), (ix + 5.0, cy), (ix, cy + 3.0), &Fill::Solid(icon_c));
                }
                // Legacy：水平线后 startx += indentationGap / 3 再放 item 图标。
                let fx = if has_data {
                    ix + get_number(node, "disclosureIconWidth").unwrap_or(11.0)
                        + get_number(node, "indentationGap").unwrap_or(15.0) / 3.0
                } else {
                    ix + 8.0
                };
                if get_bool(node, "hasChildren") || !has_data {
                    p.round_fill(fx, cy - 5.0, 12.0, 10.0, 1.5, &Fill::Solid(if sel { rgb(0xFF, 0xE0, 0x8A) } else { rgb(0xF2, 0xC4, 0x4E) }));
                    if !sel {
                        p.hline(fx, cy - 5.0, 12.0, rgb(0xD9, 0xA5, 0x2B), 1.0);
                    }
                } else {
                    // 叶子：小菱形图标。
                    p.triangle((fx + 4.0, cy - 3.5), (fx + 8.0, cy), (fx + 4.0, cy + 3.5), &Fill::Solid(icon_c));
                    p.triangle((fx + 4.0, cy - 3.5), (fx, cy), (fx + 4.0, cy + 3.5), &Fill::Solid(icon_c));
                }
            }
        }
        "convertiblelist" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
        }
        "treeitem" => {
            if sel {
                p.round_fill(0.0, 0.0, w, h, 2.0, &Fill::vgrad(rgb(0x4E, 0x94, 0xE0), rgb(0x2C, 0x67, 0xB6)));
            }
            let mode = node.get_style_value("mode").and_then(|v| v.as_str()).unwrap_or("tree");
            let show_icon = get_bool_or(node, "showIcon", mode != "text");
            let cy = h * 0.5;
            if w > 24.0 && show_icon {
                let icon_c = if sel { rgb(0xFF, 0xFF, 0xFF) } else { rgb(0x4A, 0x7F, 0xC0) };
                // 仅 TREE 模式有披露箭头。
                if mode == "tree" {
                    p.triangle((5.0, cy - 3.0), (10.0, cy), (5.0, cy + 3.0), &Fill::Solid(icon_c));
                }
                let fx = if mode == "tree" { 12.0 } else { 4.0 };
                p.round_fill(fx, cy - 5.0, 12.0, 10.0, 1.5, &Fill::Solid(if sel { rgb(0xFF, 0xE0, 0x8A) } else { rgb(0xF2, 0xC4, 0x4E) }));
            }
        }
        "mdicanvas" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::vgrad(rgb(0x6E, 0x92, 0xB8), rgb(0x3A, 0x5B, 0x80))), Some((rgb(0x1E, 0x36, 0x50), 1.0)));
            // 桌面顶部高光
            p.hline(2.0, 1.5, (w - 4.0).max(0.0), with_alpha(0xFFFF_FFFF, 0.28), 1.0);
        }
        "mdiwindow" => {
            let th = 20.0f32.min(h);
            // 阴影
            p.round_fill(3.0, 3.0, w, h, 4.0, &Fill::Solid(with_alpha(0x0000_0000, 0.28)));
            // 白色窗体
            p.round_fill(0.0, 0.0, w, h, 4.0, &Fill::Solid(rgb(0xFF, 0xFF, 0xFF)));
            let (top, bot, border) = if sel {
                (rgb(0x5A, 0x9C, 0xE6), rgb(0x27, 0x60, 0xA8), rgb(0x1C, 0x47, 0x80))
            } else {
                (rgb(0xA7, 0xB6, 0xC8), rgb(0x7B, 0x8D, 0xA3), rgb(0x5E, 0x6F, 0x84))
            };
            p.top_round_box(0.0, 0.0, w, th, 4.0, &Fill::vgrad(top, bot));
            p.hline(1.0, th - 1.0, (w - 2.0).max(0.0), border, 1.0);
            p.round_box(0.0, 0.0, w, h, 4.0, None, Some((border, 1.0)));
            // 标题栏按钮：最小化时不画；最大化时中间按钮改画还原图标。
            if !get_bool(node, "mdi_minimized") && get_bool_or(node, "mdi_controls", true) && w > 58.0 && th >= 14.0 {
                let cy = th * 0.5;
                let bx = w - 48.0;
                let btn = |p: &mut Painter, x: f32, kind: u8| {
                    p.round_box(x, cy - 5.0, 11.0, 10.0, 2.0, Some(&Fill::vgrad(rgb(0xF6, 0xF6, 0xF6), rgb(0xC6, 0xD1, 0xDE))), Some((border, 0.8)));
                    let c = rgb(0x22, 0x2E, 0x3C);
                    match kind {
                        0 => p.hline(x + 2.5, cy + 2.0, 6.0, c, 1.4),
                        1 => p.round_box(x + 2.5, cy - 3.0, 6.0, 6.0, 0.0, None, Some((c, 1.2))),
                        3 => {
                            // 还原图标：两个重叠小方框（后方偏左上，前方偏右下）。
                            p.round_box(x + 2.0, cy - 3.0, 5.5, 5.5, 0.0, None, Some((c, 1.1)));
                            p.round_box(x + 3.5, cy - 1.5, 5.5, 5.5, 0.0, None, Some((c, 1.1)));
                        }
                        _ => {
                            p.line(x + 2.8, cy - 2.8, x + 8.2, cy + 2.8, 1.3, c);
                            p.line(x + 8.2, cy - 2.8, x + 2.8, cy + 2.8, 1.3, c);
                        }
                    }
                };
                btn(p, bx, 0);
                btn(p, bx + 13.0, if get_bool(node, "mdi_maximized") { 3 } else { 1 });
                btn(p, bx + 26.0, 2);
            }
        }
        "scheduleviewer" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            let hh = 24.0f32.min(h);
            p.round_fill(0.0, 0.0, w, hh, 0.0, &Fill::vgrad_mid(rgb(0xF8, 0xF8, 0xF8), rgb(0xE9, 0xE9, 0xE9), rgb(0xD2, 0xD2, 0xD2)));
            p.hline(0.0, hh - 1.0, w, rgb(0xA6, 0xA6, 0xA6), 1.0);
            // 行条纹与小时网格
            let mut y = hh;
            let mut row = 0usize;
            while y < h - 0.5 {
                if row % 2 == 1 {
                    p.round_fill(1.0, y, (w - 2.0).max(0.0), 22.0f32.min(h - y - 1.0), 0.0, &Fill::Solid(rgb(0xF5, 0xF8, 0xFC)));
                }
                p.hline(0.0, y, w, rgb(0xE2, 0xE6, 0xEC), 1.0);
                y += 22.0;
                row += 1;
            }
            let mut x = 30.0;
            while x < w - 0.5 {
                p.vline(x, hh, (h - hh).max(0.0), rgb(0xE2, 0xE6, 0xEC), 1.0);
                x += 30.0;
            }
        }
        "scheduleheader" => {
            p.round_fill(0.0, 0.0, w, h, 0.0, &Fill::Solid(with_alpha(0x0000_0000, 0.0)));
            p.vline(w - 1.0, 4.0, (h - 8.0).max(0.0), rgb(0xB8, 0xC0, 0xCA), 1.0);
        }
        "scheduleentry" => {
            let (bx, by, bw, bh) = schedule_entry_rect(&node.text, w, h);
            let (top, bot, border) = if sel {
                (rgb(0x5A, 0x9E, 0xE8), rgb(0x27, 0x62, 0xB0), rgb(0x1C, 0x47, 0x80))
            } else {
                (rgb(0xF2, 0xF8, 0xFF), rgb(0xD6, 0xE6, 0xFA), rgb(0x8F, 0xB4, 0xDF))
            };
            p.round_box(bx, by, bw, bh, 3.0, Some(&Fill::vgrad(top, bot)), Some((border, 1.0)));
            // 左侧色条
            p.round_fill(bx + 2.0, by + 2.0, 4.0, (bh - 4.0).max(0.0), 2.0, &Fill::Solid(if sel { rgb(0xFF, 0xFF, 0xFF) } else { rgb(0x3D, 0x82, 0xD8) }));
        }
        "timeline" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::vgrad(rgb(0xFB, 0xFB, 0xFB), rgb(0xEC, 0xEF, 0xF3))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            let ty = (h - 8.0).max(0.0);
            p.hline(0.0, ty, w, rgb(0xC2, 0xC8, 0xD0), 1.0);
            let mut x = 0.0;
            while x <= w {
                p.vline(x, ty - 3.0, 5.0, rgb(0xA6, 0xAE, 0xB8), 1.0);
                x += 30.0;
            }
        }
        "timelinetick" => {
            p.vline(0.0, h * 0.52, h * 0.48, rgb(0x9A, 0xA4, 0xB0), 1.0);
        }
        "timelinemarker" => {
            p.vline(-1.0, 0.0, h, rgb(0xE5, 0x39, 0x35), 2.0);
            p.triangle((-1.0, 1.0), (11.0, 1.0), (5.0, 10.0), &Fill::Solid(rgb(0xE5, 0x39, 0x35)));
        }
        "slider" | "sliderbase" => {
            let vertical = node.class_name == "flexlib.controls.VSlider" || h > w;
            let thumb = tree
                .node(id)
                .children
                .iter()
                .copied()
                .find(|&c| tree.node(c).class_name.contains("SliderThumb"));
            if vertical {
                let gx = w * 0.5 - 2.0;
                p.round_box(gx, 6.0, 4.0, (h - 12.0).max(0.0), 2.0, Some(&Fill::vgrad(rgb(0xC6, 0xC6, 0xC6), rgb(0xEE, 0xEE, 0xEE))), Some((rgb(0xA0, 0xA0, 0xA0), 0.8)));
                let tc = thumb.map(|c| tree.node(c).pos.1 + tree.node(c).actual.h * 0.5).unwrap_or(h * 0.5).clamp(6.0, h - 6.0);
                if tc > 7.0 {
                    p.round_fill(gx, 6.0, 4.0, (tc - 6.0).max(0.0), 2.0, &Fill::vgrad(rgb(0x5A, 0xA0, 0xE6), rgb(0x2F, 0x72, 0xC4)));
                }
            } else {
                let gy = h * 0.5 - 2.0;
                p.round_box(6.0, gy, (w - 12.0).max(0.0), 4.0, 2.0, Some(&Fill::vgrad(rgb(0xC6, 0xC6, 0xC6), rgb(0xEE, 0xEE, 0xEE))), Some((rgb(0xA0, 0xA0, 0xA0), 0.8)));
                let tc = thumb.map(|c| tree.node(c).pos.0 + tree.node(c).actual.w * 0.5).unwrap_or(w * 0.5).clamp(6.0, w - 6.0);
                if tc > 7.0 {
                    p.round_fill(6.0, gy, (tc - 6.0).max(0.0), 4.0, 2.0, &Fill::vgrad(rgb(0x5A, 0xA0, 0xE6), rgb(0x2F, 0x72, 0xC4)));
                }
            }
        }
        "sliderthumb" => {
            let vertical = w > h;
            p.round_box(
                1.0,
                1.0,
                (w - 2.0).max(0.0),
                (h - 2.0).max(0.0),
                4.0,
                Some(&Fill::vgrad_mid(rgb(0xFF, 0xFF, 0xFF), rgb(0xF0, 0xF0, 0xF0), rgb(0xCE, 0xCE, 0xCE))),
                Some((rgb(0x7F, 0x7F, 0x7F), 1.0)),
            );
            let cx = w * 0.5;
            let cy = h * 0.5;
            for k in [-3.0f32, 0.0, 3.0] {
                if vertical {
                    p.hline(4.0, cy + k, (w - 8.0).max(0.0), rgb(0x7A, 0x84, 0x8C), 1.0);
                } else if h > 14.0 {
                    p.vline(cx + k, 5.0, (h - 10.0).max(0.0), rgb(0x7A, 0x84, 0x8C), 1.0);
                }
            }
        }
        "highlighter" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xF8, 0xC4))), Some((rgb(0xE0, 0xCE, 0x6A), 1.0)));
        }
        "chart" => {
            p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
            if !node.class_name.starts_with("mx.charts.") {
                let top = 12.0;
                let bottom = h - 20.0;
                for i in 1..4 {
                    let y = top + (bottom - top) * i as f32 / 4.0;
                    p.hline(8.0, y, (w - 16.0).max(0.0), rgb(0xE6, 0xEA, 0xF0), 1.0);
                }
                p.hline(8.0, bottom, (w - 16.0).max(0.0), rgb(0x8A, 0x96, 0xA6), 1.0);
            }
        }
        "chartitem" => {
            let v: f32 = node.text.trim().parse().unwrap_or(0.0);
            let max_v = 60.0f32.max(v);
            let avail = (h - 26.0).max(4.0);
            let bh = (v / max_v * avail).clamp(4.0, avail);
            let bw = 14.0f32.min(w - 4.0).max(4.0);
            let bx = (w - bw) * 0.5;
            let by = (h - 20.0) - bh;
            let (top, bot, border) = if sel {
                (rgb(0xFF, 0xE0, 0x7A), rgb(0xE8, 0x9B, 0x1C), rgb(0xB0, 0x72, 0x10))
            } else {
                (rgb(0x8C, 0xC0, 0xF5), rgb(0x3C, 0x7F, 0xD6), rgb(0x2A, 0x62, 0xAE))
            };
            p.round_box(bx, by, bw, bh, 2.0, Some(&Fill::vgrad(top, bot)), Some((border, 1.0)));
        }
        "base64image" | "image" => {
            if node.custom_draw.is_none() {
                paint_picture_placeholder(p, w, h);
            }
        }
        "tweenercircle" => {
            // Tweener 圆动画演示：居中实心圆（橙色 + 深色描边）。
            p.ellipse(w * 0.5, h * 0.5, w * 0.5, h * 0.5,
                      Some(&Fill::Solid(rgb(0xFF, 0x66, 0x00))),
                      Some((rgb(0xCC, 0x33, 0x00), 2.0)));
        }
        "fire" => {
            // Legacy `Fire.createInput` 的确定性基底：全矩形径向渐变，
            // entries = colors（内→外均匀分布）+ 尾随透明黑（alpha 0.6）。
            // Legacy 的 Perlin 噪声 DisplacementMapFilter 是逐帧随机扰动，
            // 无法像素级复现；此处渲染未扰动的输入渐变。
            // （focalPointRatio 0.6 / angle 90° 需要焦距渐变支持，
            // 当前栅格化器按居中径向渐变近似。）
            let mut colors = style_colors(node, "colors")
                .or_else(|| style_colors(node, "color"))
                .unwrap_or_else(|| vec![0xFF_66_00]);
            if colors.is_empty() {
                colors.push(0xFF_66_00);
            }
            let mut stops: Vec<(f32, u32)> = Vec::with_capacity(colors.len() + 1);
            let n = colors.len();
            for (i, &c) in colors.iter().enumerate() {
                stops.push(((i as f32) / n as f32, with_alpha(c, 1.0)));
            }
            stops.push((1.0, with_alpha(0xFF00_0000, 0.6)));
            p.round_corners_fill(0.0, 0.0, w, h, [0.0; 4], &Fill::Radial { cx: 0.5, cy: 0.5, r: 0.5, stops });
        }
        "iconloader" => {
            p.round_box(0.0, 0.0, w, h, 6.0, Some(&Fill::vgrad(rgb(0xFF, 0xFF, 0xFF), rgb(0xE4, 0xEC, 0xF5))), Some((rgb(0xA2, 0xB2, 0xC6), 1.0)));
            paint_picture_icon(p, 8.0, 6.0, (w - 16.0).max(4.0), (h - 30.0).max(4.0));
        }
        "imagemap" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::vgrad(rgb(0xCF, 0xEA, 0xFF), rgb(0x8F, 0xC2, 0xEE))), Some((rgb(0x6A, 0x9A, 0xC8), 1.0)));
            // 太阳、山丘与云
            let sun_x = w * 0.78;
            let sun_y = h * 0.24;
            p.ellipse(sun_x, sun_y, (w.min(h) * 0.07).max(5.0), (w.min(h) * 0.07).max(5.0), Some(&Fill::Solid(rgb(0xFF, 0xE0, 0x6B))), None);
            let hill = rgb(0x6F, 0xB4, 0x6A);
            p.triangle((0.0, h), (w * 0.35, h * 0.42), (w * 0.7, h), &Fill::vgrad(rgb(0x9A, 0xD4, 0x8E), hill));
            p.triangle((w * 0.42, h), (w * 0.76, h * 0.5), (w, h * 0.86), &Fill::vgrad(rgb(0x8A, 0xC9, 0x80), rgb(0x55, 0x9E, 0x55)));
            p.ellipse(w * 0.24, h * 0.2, w * 0.13, h * 0.06, Some(&Fill::Solid(with_alpha(0xFFFF_FFFF, 0.85))), None);
            p.ellipse(w * 0.36, h * 0.17, w * 0.1, h * 0.05, Some(&Fill::Solid(with_alpha(0xFFFF_FFFF, 0.8))), None);
        }
        "hotspot" => {
            if sel {
                p.round_fill(0.0, 0.0, w, h, 2.0, &Fill::Solid(with_alpha(rgb(0xFF, 0xA7, 0x26), 0.45)));
                p.round_box(0.0, 0.0, w, h, 2.0, None, Some((rgb(0xD8, 0x43, 0x15), 2.5)));
            } else {
                p.round_fill(0.0, 0.0, w, h, 2.0, &Fill::Solid(with_alpha(rgb(0x33, 0x99, 0xFF), 0.28)));
                p.round_box(0.0, 0.0, w, h, 2.0, None, Some((rgb(0xE5, 0x39, 0x35), 1.5)));
            }
        }
        "area" => {
            p.round_box(0.0, 0.0, w, h, 3.0, Some(&Fill::Solid(with_alpha(rgb(0xDC, 0xEB, 0xFF), 0.85))), Some((rgb(0x4A, 0x90, 0xD9), 1.0)));
            // 多边形命中示意
            let cy = h * 0.5;
            p.round_fill(w * 0.15, cy - 4.0, w * 0.25, 8.0, 3.0, &Fill::Solid(with_alpha(rgb(0x4A, 0x90, 0xD9), 0.35)));
            p.round_fill(w * 0.38, cy - 12.0, w * 0.25, 24.0, 4.0, &Fill::Solid(with_alpha(rgb(0x4A, 0x90, 0xD9), 0.5)));
            p.round_fill(w * 0.6, cy - 4.0, w * 0.25, 8.0, 3.0, &Fill::Solid(with_alpha(rgb(0x4A, 0x90, 0xD9), 0.35)));
        }
        "enhancedbutton" => {
            paint_enhanced_button(p, node, w, h);
        }
        "sliderhighlight" => {
            paint_slider_highlight(p, node, w, h);
        }
        "thumbhighlight" => {
            paint_slider_thumb(p, node, w, h, node.class_name.contains("NoGrip"));
        }
        "tabpopup" => {
            paint_tab_pop_up(p, node, w, h);
        }
        "accordioncontent" | "generic" => {}
        _ => {
            // 基于背景色/边框的通用盒模型（容器、Application、Canvas 等）
            let bg = color_of(node.background_color).map(|c| Color(c).with_alpha((node.background_alpha.clamp(0.0, 1.0) * 255.0).round() as u8).to_argb());
            let border = node.border_style.as_deref().map(|s| s != "none").unwrap_or(false);
            if w > 0.0 && h > 0.0 && (bg.is_some() || border) {
                let r = node.corner_radius;
                let fill = bg.map(Fill::Solid);
                p.round_box(0.0, 0.0, w, h, r, fill.as_ref(), if border { Some((rgb(0x80, 0x80, 0x80), 1.0)) } else { None });
            }
        }
    }
}

fn schedule_entry_rect(text: &str, w: f32, h: f32) -> (f32, f32, f32, f32) {
    let hour = text
        .split_whitespace()
        .next()
        .and_then(|t| t.split(':').next())
        .and_then(|t| t.parse::<f32>().ok());
    let (bx, bw) = match hour {
        Some(hr) => {
            let x = ((hr - 8.0) * 30.0).clamp(3.0, (w - 40.0).max(3.0));
            (x, 72.0f32.min(w - x - 3.0).max(24.0))
        }
        None => (3.0, (w - 6.0).min(180.0).max(24.0)),
    };
    (bx, 2.0, bw, (h - 4.0).max(8.0))
}

fn paint_picture_icon(p: &mut Painter, x: f32, y: f32, w: f32, h: f32) {
    if w <= 4.0 || h <= 4.0 {
        return;
    }
    p.round_box(x, y, w, h, 3.0, Some(&Fill::vgrad(rgb(0xBF, 0xE2, 0xFF), rgb(0x8F, 0xC0, 0xEE))), Some((rgb(0x6A, 0x92, 0xBC), 1.0)));
    let s = w.min(h);
    p.ellipse(x + w * 0.75, y + h * 0.28, s * 0.1, s * 0.1, Some(&Fill::Solid(rgb(0xFF, 0xE0, 0x6B))), None);
    p.triangle((x + 1.0, y + h - 1.0), (x + w * 0.35, y + h * 0.42), (x + w * 0.68, y + h - 1.0), &Fill::Solid(rgb(0x6F, 0xB4, 0x6A)));
    p.triangle((x + w * 0.42, y + h - 1.0), (x + w * 0.72, y + h * 0.55), (x + w - 1.0, y + h - 1.0), &Fill::Solid(rgb(0x55, 0x9E, 0x55)));
}

fn paint_picture_placeholder(p: &mut Painter, w: f32, h: f32) {
    p.round_box(0.0, 0.0, w, h, 4.0, Some(&Fill::vgrad(rgb(0xFA, 0xFA, 0xFA), rgb(0xE2, 0xE6, 0xEB))), Some((rgb(0xB0, 0xB8, 0xC2), 1.0)));
    let m = (w.min(h) * 0.14).clamp(4.0, 14.0);
    paint_picture_icon(p, m, m, (w - 2.0 * m).max(4.0), (h - 2.0 * m - 10.0).max(4.0));
    // 底部相框说明线
    p.hline(m, h - m - 4.0, (w - 2.0 * m).max(0.0), rgb(0xB8, 0xC2, 0xCC), 1.0);
}

/// DragScrollingCanvas 的覆盖式滚动条：细圆角轨道与纯色拇指，不绘制箭头。
/// DataGrid 与 DragCanvas 共用这个绘制函数，避免两种滚动条样式漂移。
fn paint_overlay_scrollbar(
    p: &mut Painter,
    track: (f32, f32, f32, f32),
    thumb: (f32, f32, f32, f32),
) {
    let radius = track.2.min(track.3).min(6.0) * 0.5;
    p.round_fill(
        track.0,
        track.1,
        track.2,
        track.3,
        radius,
        &Fill::Solid(rgb(0xEC, 0xEF, 0xF3)),
    );
    p.round_fill(
        thumb.0,
        thumb.1,
        thumb.2,
        thumb.3,
        radius,
        &Fill::Solid(rgb(0xB4, 0xBE, 0xCB)),
    );
}

fn paint_datagrid_scrollbar(p: &mut Painter, node: &Node, w: f32, h: f32) {
    if !get_bool_or(node, "scrollEnabled", true) {
        return;
    }
    let track_x = 2.0;
    let track_w = (w - 4.0).clamp(1.0, 6.0);
    let track_y = get_number(node, "scrollTrackY").unwrap_or(2.0);
    let track_height = get_number(node, "scrollTrackH")
        .unwrap_or((h - 4.0).max(0.0))
        .max(0.0);
    let thumb_height = get_number(node, "scrollThumbH")
        .unwrap_or(track_height)
        .max(0.0)
        .min(track_height);
    let thumb_y = get_number(node, "scrollThumbY")
        .unwrap_or(track_y)
        .max(track_y)
        .min(track_y + (track_height - thumb_height).max(0.0));
    paint_overlay_scrollbar(
        p,
        (track_x, track_y, track_w, track_height),
        (track_x, thumb_y, track_w, thumb_height),
    );
}

fn paint_scrollcanvas(p: &mut Painter, node: &Node, w: f32, h: f32) {
    let content_w = get_number(node, "contentW").unwrap_or(900.0);
    let content_h = get_number(node, "contentH").unwrap_or(600.0);
    let sx = get_number(node, "scrollX").unwrap_or(0.0);
    let sy = get_number(node, "scrollY").unwrap_or(0.0);
    let buttons = get_bool(node, "scrollButtons");
    let vp_x = 2.0;
    let vp_y = 2.0;
    let vp_w = (w - 4.0).max(0.0);
    let vp_h = (h - 4.0).max(0.0);
    // 视口底色与边框
    p.round_box(0.0, 0.0, w, h, 2.0, Some(&Fill::Solid(rgb(0xFF, 0xFF, 0xFF))), Some((rgb(0xA6, 0xA6, 0xA6), 1.0)));
    if vp_w <= 2.0 || vp_h <= 2.0 {
        return;
    }
    // 视口内可见的“内容卡片”网格（手动裁剪到视口）
    let palette = [
        rgb(0x8C, 0xC0, 0xF5),
        rgb(0x9F, 0xD8, 0xA8),
        rgb(0xFF, 0xD9, 0x8A),
        rgb(0xE6, 0xB0, 0xF0),
        rgb(0x9E, 0xD8, 0xE8),
        rgb(0xF5, 0xA8, 0xA8),
    ];
    let ts = 86.0f32;
    let gap = 8.0f32;
    let step = ts + gap;
    let cols = ((content_w + gap) / step).ceil().max(1.0) as i32;
    let rows = ((content_h + gap) / step).ceil().max(1.0) as i32;
    let x0 = vp_x;
    let y0 = vp_y;
    let x1 = vp_x + vp_w;
    let y1 = vp_y + vp_h;
    let c0 = (sx / step).floor().max(0.0) as i32;
    let r0 = (sy / step).floor().max(0.0) as i32;
    let c1 = ((sx + vp_w) / step).ceil().min(cols as f32) as i32;
    let r1 = ((sy + vp_h) / step).ceil().min(rows as f32) as i32;
    for r in r0..r1 {
        for c in c0..c1 {
            let tx = vp_x + c as f32 * step - sx;
            let ty = vp_y + r as f32 * step - sy;
            let ix0 = tx.max(x0);
            let iy0 = ty.max(y0);
            let ix1 = (tx + ts).min(x1);
            let iy1 = (ty + ts).min(y1);
            if ix1 - ix0 < 1.0 || iy1 - iy0 < 1.0 {
                continue;
            }
            let base = palette[((r * 3 + c * 2) as usize) % palette.len()];
            let rr = if (ix0 - tx).abs() < 0.5 && (ix1 - (tx + ts)).abs() < 0.5 { 5.0 } else { 1.0 };
            p.round_fill(ix0, iy0, ix1 - ix0, iy1 - iy0, rr, &Fill::vgrad(lighten(base, 0.35), base));
            if ix1 - ix0 > 30.0 && iy1 - iy0 > 30.0 {
                // 卡片内的小标题条和折线装饰
                p.round_fill(ix0 + 8.0, iy0 + 8.0, (ix1 - ix0 - 16.0) * 0.55, 5.0, 2.5, &Fill::Solid(with_alpha(0xFFFF_FFFF, 0.8)));
                let mut px = ix0 + 10.0;
                let mut py = iy0 + (iy1 - iy0) * 0.62;
                let mut k = 0;
                while px < ix1 - 12.0 {
                    let nx = (px + 10.0).min(ix1 - 8.0);
                    let ny = iy0 + (iy1 - iy0) * (0.38 + ((k * 37 + r * 11 + c * 7) % 5) as f32 * 0.07);
                    let ny = ny.min(iy1 - 8.0);
                    p.line(px, py, nx, ny, 1.6, with_alpha(0xFFFF_FFFF, 0.7));
                    px = nx;
                    py = ny;
                    k += 1;
                }
            }
        }
    }
    // 视口边框
    p.round_box(vp_x, vp_y, vp_w, vp_h, 1.0, None, Some((rgb(0x9A, 0xA2, 0xAC), 1.0)));

    if buttons {
        // 边缘滚动按钮
        let bw = 16.0f32.min(vp_h * 0.5);
        let mid_y = vp_y + vp_h * 0.5 - bw * 0.5;
        let btn = |p: &mut Painter, x: f32, y: f32, bw: f32, bh: f32, dir: u8| {
            p.round_box(x, y, bw, bh, 3.0, Some(&Fill::vgrad_mid(rgb(0xFA, 0xFA, 0xFA), rgb(0xE4, 0xE4, 0xE4), rgb(0xC8, 0xC8, 0xC8))), Some((rgb(0x8A, 0x8A, 0x8A), 1.0)));
            let cx = x + bw * 0.5;
            let cy = y + bh * 0.5;
            let c = rgb(0x33, 0x33, 0x33);
            match dir {
                0 => p.triangle((cx + 3.0, cy - 4.0), (cx + 3.0, cy + 4.0), (cx - 3.0, cy), &Fill::Solid(c)),
                1 => p.triangle((cx - 3.0, cy - 4.0), (cx - 3.0, cy + 4.0), (cx + 3.0, cy), &Fill::Solid(c)),
                2 => p.triangle((cx - 4.0, cy + 3.0), (cx + 4.0, cy + 3.0), (cx, cy - 3.0), &Fill::Solid(c)),
                _ => p.triangle((cx - 4.0, cy - 3.0), (cx + 4.0, cy - 3.0), (cx, cy + 3.0), &Fill::Solid(c)),
            }
        };
        btn(p, vp_x, mid_y, bw, bw, 0);
        btn(p, vp_x + vp_w - bw, mid_y, bw, bw, 1);
        btn(p, vp_x + vp_w * 0.5 - bw * 0.5, vp_y, bw, bw * 0.8, 2);
        btn(p, vp_x + vp_w * 0.5 - bw * 0.5, vp_y + vp_h - bw * 0.8, bw, bw * 0.8, 3);
    } else {
        // 与 DataGrid 共用的覆盖式滚动条样式。
        if content_w > vp_w + 0.5 {
            let tx = vp_x;
            let ty = vp_y + vp_h - 8.0;
            let tw_ = (vp_w - 10.0).max(0.0);
            let frac = (vp_w / content_w).clamp(0.1, 1.0);
            let tw2 = (tw_ * frac).max(14.0).min(tw_);
            let max_off = (content_w - vp_w).max(1.0);
            let off = (sx / max_off).clamp(0.0, 1.0) * (tw_ - tw2).max(0.0);
            paint_overlay_scrollbar(
                p,
                (tx, ty, tw_, 6.0),
                (tx + off, ty, tw2, 6.0),
            );
        }
        if content_h > vp_h + 0.5 {
            let tx = vp_x + vp_w - 8.0;
            let ty = vp_y;
            let th_ = (vp_h - 10.0).max(0.0);
            let frac = (vp_h / content_h).clamp(0.1, 1.0);
            let th2 = (th_ * frac).max(14.0).min(th_);
            let max_off = (content_h - vp_h).max(1.0);
            let off = (sy / max_off).clamp(0.0, 1.0) * (th_ - th2).max(0.0);
            paint_overlay_scrollbar(
                p,
                (tx, ty, 6.0, th_),
                (tx, ty + off, 6.0, th2),
            );
        }
    }
}

/// 文本绘制描述（节点局部逻辑像素）。
#[derive(Clone)]
struct TextSpec {
    text: String,
    x: f32,
    y: f32,
    w: f32,
    h: f32,
    align: u8,
    font_px: f32,
    color: Color,
    wrap: bool,
    multiline: bool,
    bold: bool,
}

impl TextSpec {
    fn new(text: &str, x: f32, y: f32, w: f32, h: f32, font_px: f32, argb: u32) -> Self {
        Self {
            text: text.to_string(),
            x,
            y,
            w,
            h,
            align: 0,
            font_px,
            color: Color(argb),
            wrap: false,
            multiline: false,
            bold: false,
        }
    }
    fn align(mut self, a: u8) -> Self {
        self.align = a;
        self
    }
    fn center(mut self) -> Self {
        self.align = 2;
        self
    }
    fn bold(mut self) -> Self {
        self.bold = true;
        self
    }
    fn wrap(mut self) -> Self {
        self.wrap = true;
        self.multiline = true;
        self
    }
}

/// 文本绘制与输入光标共用同一个 EditText 定义，避免两种路径的字体度量
/// 或换行规则不一致。
fn edit_def_for_spec(spec: &TextSpec) -> EditTextDef {
    EditTextDef {
        id: 0,
        bounds: SRect::new(
            tw(spec.x - 2.0),
            tw(spec.y - 2.0),
            tw(spec.x + spec.w + 2.0),
            tw(spec.y + spec.h + 2.0),
        ),
        font_id: None,
        // 西文用内置西文字体（_sans = Arial 等），中文缺字时逐字回退到
        // 已注册的外部字体（宋体），见 build_layout 的逐字形回退。
        font_class: Some("_sans".to_string()),
        font_height: (spec.font_px * 20.0).round().max(120.0) as u16,
        text_color: spec.color.to_argb(),
        align: spec.align,
        left_margin: 0,
        right_margin: 0,
        indent: 0,
        leading: 0,
        variable_name: String::new(),
        initial_text: spec.text.clone(),
        has_text: true,
        word_wrap: spec.wrap,
        multiline: spec.multiline || spec.wrap,
        password: false,
        border: false,
        no_select: true,
        read_only: true,
        was_static: false,
        auto_size: false,
        use_outlines: false,
        has_layout: true,
        has_max: false,
        max_length: 0,
        html: false,
        advanced_rendering: false,
        grid_fit: 0,
        thickness: 0.0,
        sharpness: 0.0,
    }
}

fn build_text_caches(env: &mut PaintEnv, xform: &STransform, spec: &TextSpec) -> Vec<ObjectCache> {
    if spec.text.is_empty() || spec.w <= 0.0 || spec.h <= 0.0 {
        return Vec::new();
    }
    let def = edit_def_for_spec(spec);
    let st = EditState::new(&def);
    let mut out = Vec::new();
    let mut cache = ObjectCache::new();
    {
        let mut ctx = BuildCtx {
            dictionary: env.dictionary,
            bitmaps: &mut *env.bitmaps,
            jpeg_tables: env.jpeg_tables,
            antialias: env.antialias,
        };
        rustflash_render::shapes::build_edit_text_object(&mut ctx, &mut cache, &def, xform, 0, &st, false, false);
    }
    if !cache.edges.is_empty() {
        cache.is_text = true;
        out.push(cache);
    }
    // 不做偏移重绘：二次绘制会产生重影/阴影感；文字以更高倍率
    // 超采样（text_hr）单独绘制后合成，笔画保持单层清晰。
    out
}

/// 输入框使用的文本规格。单行与多行分别与 collect_texts 中的绘制规格一致。
fn input_text_spec(node: &Node, w: f32, h: f32) -> TextSpec {
    let fs = font_size(node, 14.0);
    let prompt_only = get_bool(node, "input_prompt");
    let c = if prompt_only { rgb(0x82, 0x88, 0x90) } else { rgb(0x10, 0x10, 0x10) };
    if role_of(node.class_name, false, None) == "textarea" {
        TextSpec::new(node.text.as_str(), 5.0, 4.0, (w - 10.0).max(0.0), (h - 8.0).max(0.0), fs, c).wrap()
    } else {
        TextSpec::new(node.text.as_str(), 5.0, centered_y(h, fs), (w - 10.0).max(0.0), h, fs, c)
    }
}

fn utf16_index_of_char(text: &str, char_idx: usize) -> usize {
    text.chars().take(char_idx).map(|c| c.len_utf16()).sum()
}

fn char_index_of_utf16(text: &str, utf16_idx: usize) -> usize {
    let mut units = 0usize;
    for (i, c) in text.chars().enumerate() {
        if units >= utf16_idx {
            return i;
        }
        units += c.len_utf16();
    }
    text.chars().count()
}

/// 构造与文本绘制完全相同的布局。caret / anchor 仍是 iced 层的 char 索引，
/// 这里转换为 EditState 使用的 UTF-16 code unit 索引。
fn build_input_layout(
    node: &Node,
    w: f32,
    h: f32,
    dictionary: &HashMap<u16, Rc<Character>>,
) -> Option<(EditState, EditLayout)> {
    let spec = input_text_spec(node, w, h);
    if spec.w <= 0.0 || spec.h <= 0.0 {
        return None;
    }
    let def = edit_def_for_spec(&spec);
    let mut state = EditState::new(&def);
    let n = spec.text.chars().count();
    let caret = get_number(node, "caret").unwrap_or(n as f32).round().max(0.0) as usize;
    let anchor = get_number(node, "sel_anchor").unwrap_or(caret as f32).round().max(0.0) as usize;
    let caret = caret.min(n);
    let anchor = anchor.min(n);
    state.sel_end = utf16_index_of_char(&spec.text, caret);
    state.sel_start = utf16_index_of_char(&spec.text, anchor);
    let layout = build_layout(&def, &state, dictionary);
    Some((state, layout))
}

/// 按输入框局部坐标命中测试，返回与显示文本一致的 char 光标索引。
/// 使用真实字形推进和换行布局，而不是 SimpleFontMetrics 的粗略估计。
pub(crate) fn input_caret_for_point(node: &Node, w: f32, h: f32, x: f32, y: f32) -> usize {
    let dictionary = HashMap::new();
    let Some((state, layout)) = build_input_layout(node, w, h, &dictionary) else {
        return 0;
    };
    let local = SPoint::new((x * 20.0).round() as i32, (y * 20.0).round() as i32);
    let (utf16_pos, _) = state.cursor_for_local(&layout, local);
    let text = rustflash_render::textedit::text_to_string(&state.text);
    char_index_of_utf16(&text, utf16_pos).min(text.chars().count())
}

/// 光标在当前布局中的左上角和高度（逻辑像素）。
fn input_caret_geometry(state: &EditState, layout: &EditLayout) -> Option<(f32, f32, f32)> {
    let pos = state.sel_end;
    let line = layout.line_index_for_pos(pos);
    let geoms = layout.line_geoms(state);
    let g = geoms.get(line)?;
    let cursor_pos = pos as i64 - g.vis_start as i64;
    let mut draw = cursor_pos >= 0 && cursor_pos < g.len as i64;
    if !draw && cursor_pos == g.len as i64 {
        let at_end = state.at_line_end
            || pos >= state.text.len().saturating_sub(1)
            || g.len == 0
            || g.brk.is_some();
        draw = at_end;
    }
    if !draw {
        return None;
    }
    let x = g.xs.get(cursor_pos as usize).copied().or_else(|| g.xs.last().copied())?;
    Some((x as f32 / 20.0, g.y as f32 / 20.0, layout.metrics.dev_height as f32 / 20.0))
}

/// 与 EditText 的选区矩形使用相同的行、字形宽度和行高。
fn input_selection_rects(state: &EditState, layout: &EditLayout) -> Vec<(f32, f32, f32, f32)> {
    let (sel_min, sel_max) = state.selection_range();
    if sel_min == sel_max {
        return Vec::new();
    }
    let mut out = Vec::new();
    for g in layout.line_geoms(state) {
        let a_raw = sel_min as i64 - g.vis_start as i64;
        let b_raw = sel_max as i64 - g.vis_start as i64;
        if b_raw <= 0 || a_raw >= g.len as i64 {
            continue;
        }
        let a = a_raw.clamp(0, g.len as i64) as usize;
        let b = b_raw.clamp(0, g.len as i64) as usize;
        if b <= a {
            continue;
        }
        let Some(&x0) = g.xs.get(a) else { continue };
        let Some(&x1) = g.xs.get(b) else { continue };
        let bottom = if b_raw > g.len as i64 {
            g.y + layout.metrics.line_spacing
        } else {
            g.y + layout.metrics.dev_height
        };
        out.push((x0 as f32 / 20.0, g.y as f32 / 20.0, (x1 - x0) as f32 / 20.0, (bottom - g.y) as f32 / 20.0));
    }
    out
}

fn label_like(node: &Node, text: &str, w: f32, h: f32, base_font: f32) -> TextSpec {
    let fs = font_size(node, base_font);
    let align = text_align(node);
    let y = if h > fs * 1.9 { centered_y(h, fs) } else { 0.0 };
    TextSpec::new(text, 0.0, y, w + 8.0, h, fs, node.color.to_argb()).align(align)
}

/// 按可用宽度截断标题：放得下原样返回，否则取最长可容纳前缀并追加 '…'。
/// 宽度用 SimpleFontMetrics 测量（按字符推进，CJK 按 1em、其余按 0.55em）。
fn truncate_title(text: &str, avail_w: f32, font_px: f32) -> String {
    if avail_w <= 0.0 || text.is_empty() {
        return String::new();
    }
    if SimpleFontMetrics.measure(text, font_px).w <= avail_w {
        return text.to_owned();
    }
    let ellipsis = "\u{2026}";
    if SimpleFontMetrics.measure(ellipsis, font_px).w > avail_w {
        return String::new();
    }
    let mut prefix = String::new();
    for ch in text.chars() {
        let mut candidate = prefix.clone();
        candidate.push(ch);
        if SimpleFontMetrics.measure(&format!("{candidate}{ellipsis}"), font_px).w > avail_w {
            break;
        }
        prefix = candidate;
    }
    format!("{prefix}{ellipsis}")
}

/// CNBlogs 复杂表头的三个 Label。坐标与原始 headerRenderer 一致：
/// 左下、中间、右上，并使用同一套文本布局引擎绘制。
fn complex_header_text_specs(node: &Node, w: f32, h: f32, out: &mut Vec<TextSpec>) {
    let fsz = font_size(node, 13.0);
    let label_h = (line_height_px(fsz) + 4.0).max(18.0);
    let color = rgb(0x00, 0x00, 0x00);
    if let Some(left) = get_str(node, "complexHeaderLeft").filter(|s| !s.is_empty()) {
        let measured = SimpleFontMetrics.measure(left, fsz);
        out.push(TextSpec::new(
            left,
            2.0,
            (h - label_h).max(0.0),
            (measured.w + 6.0).max(1.0),
            label_h,
            fsz,
            color,
        ));
    }
    if let Some(middle) = get_str(node, "complexHeaderMiddle").filter(|s| !s.is_empty()) {
        let measured = SimpleFontMetrics.measure(middle, fsz);
        out.push(TextSpec::new(
            middle,
            (w * 0.5).max(0.0),
            (h * 0.5 + 2.0).max(0.0),
            (measured.w + 6.0).max(1.0),
            label_h,
            fsz,
            color,
        ));
    }
    if let Some(right) = get_str(node, "complexHeaderRight").filter(|s| !s.is_empty()) {
        // TextSpec 的 bounds 会向两侧扩展 2px，再由布局内部内缩，因此
        // 这里的右对齐边缘与表头右边界对齐。
        out.push(TextSpec::new(right, 2.0, 0.0, (w - 2.0).max(1.0), label_h, fsz, color).align(1));
    }
}

/// 生成节点的文本绘制描述（可能多段，例如 TreeGrid单元格）。
#[allow(clippy::too_many_arguments)]
fn collect_texts(
    tree: &Tree,
    id: NodeId,
    node: &Node,
    parent_class: Option<&str>,
    role: &str,
    w: f32,
    h: f32,
    sel: bool,
    collapsed: bool,
    out: &mut Vec<TextSpec>,
) {
    let text = node.text.as_str();
    let fs = font_size(node, 14.0);
    match role {
        "label" => {
            if text.is_empty() {
                return;
            }
            if matches!(parent_class, Some("mx.controls.List") | Some("mx.controls.DataGrid")) {
                let is_sel = is_selected_row_label(node, parent_class);
                let c = if is_sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
                out.push(TextSpec::new(text, 6.0, centered_y(h, fs), (w - 10.0).max(0.0), h, fs, c));
            } else {
                out.push(label_like(node, text, w, h, fs));
            }
        }
        "button" => {
            if text.is_empty() {
                return;
            }
            let sel_bg = sel
                || get_bool(node, "button_pressed")
                || matches!(node.background_color, Some(c) if c.to_argb() == rgb(0xDD, 0xDD, 0xDD));
            let c = if sel_bg { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
            let has_icon = get_str(node, "icon").is_some_and(|s| !s.is_empty());
            if has_icon {
                out.push(
                    TextSpec::new(text, 21.0, centered_y(h, fs), (w - 24.0).max(0.0), h, fs, c)
                        .bold(),
                );
            } else {
                out.push(
                    TextSpec::new(text, 6.0, centered_y(h, fs), (w - 12.0).max(0.0), h, fs, c)
                        .center()
                        .bold(),
                );
            }
        }
        "canvasbutton" => {
            if text.is_empty() {
                return;
            }
            let fsz = font_size(node, 14.0);
            let y = centered_y(h, fsz);
            out.push(TextSpec::new(text, 12.0, y + 1.0, (w - 24.0).max(0.0), h, fsz, with_alpha(0x0000_0000, 0.35)).center());
            out.push(TextSpec::new(text, 12.0, y, (w - 24.0).max(0.0), h, fsz, 0xFFFF_FFFF).center().bold());
        }
        "checkbox" => {
            if !text.is_empty() {
                out.push(TextSpec::new(text, 18.0, centered_y(h, fs), (w - 18.0).max(0.0), h, fs, rgb(0x22, 0x22, 0x22)));
            }
        }
        "radio" => {
            if !text.is_empty() {
                out.push(TextSpec::new(text, 18.0, centered_y(h, fs), (w - 18.0).max(0.0), h, fs, rgb(0x22, 0x22, 0x22)));
            }
        }
        "textinput" => {
            if text.is_empty() {
                return;
            }
            let prompt_only = get_bool(node, "input_prompt");
            let c = if prompt_only { rgb(0x82, 0x88, 0x90) } else { rgb(0x10, 0x10, 0x10) };
            out.push(TextSpec::new(text, 5.0, centered_y(h, fs), (w - 10.0).max(0.0), h, fs, c));
        }
        "textarea" => {
            if text.is_empty() {
                return;
            }
            let prompt_only = get_bool(node, "input_prompt");
            let c = if prompt_only { rgb(0x82, 0x88, 0x90) } else { rgb(0x10, 0x10, 0x10) };
            out.push(TextSpec::new(text, 5.0, 4.0, (w - 10.0).max(0.0), (h - 8.0).max(0.0), fs, c).wrap());
        }
        "combobox" => {
            if !text.is_empty() {
                out.push(TextSpec::new(text, 6.0, centered_y(h, fs), (w - 28.0).max(0.0), h, fs, rgb(0x22, 0x22, 0x22)));
            }
        }
        "numericstepper" => {
            if !text.is_empty() {
                out.push(TextSpec::new(text, 5.0, centered_y(h, fs), (w - 22.0).max(0.0), h, fs, rgb(0x10, 0x10, 0x10)));
            }
        }
        "panel" => {
            if !text.is_empty() {
                let fsz = font_size(node, 14.0);
                let hh = panel_header_height(node, 26.0).min(h);
                out.push(TextSpec::new(text, 10.0, centered_y(hh, fsz), (w - 20.0).max(0.0), hh, fsz, rgb(0x22, 0x22, 0x22)).bold());
            }
        }
        "titlewindow" => {
            if !text.is_empty() {
                let fsz = font_size(node, 14.0);
                let hh = panel_header_height(node, 28.0).min(h);
                out.push(TextSpec::new(text, 12.0, centered_y(hh, fsz), (w - 40.0).max(0.0), hh, fsz, node.color.to_argb()).bold());
            }
        }
        "windowshade" => {
            if !text.is_empty() && !collapsed {
                let fsz = font_size(node, 14.0);
                let hh = 22.0f32.min(h);
                out.push(TextSpec::new(text, 22.0, centered_y(hh, fsz), (w - 30.0).max(0.0), hh, fsz, rgb(0x22, 0x22, 0x22)).bold());
            } else if !text.is_empty() && collapsed {
                let fsz = font_size(node, 14.0);
                let hh = 22.0f32.min(h);
                out.push(TextSpec::new(text, 22.0, centered_y(hh, fsz), (w - 30.0).max(0.0), hh, fsz, rgb(0x22, 0x22, 0x22)).bold());
            }
        }
        "accordionheader" => {
            if text.is_empty() {
                return;
            }
            let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
            if w < h {
                // 垂直标题：逐字符竖排，超出可用高度时截断为省略号
                let fsz = 11.0f32;
                let line_h = 13.0f32;
                let top = 22.0f32;
                let avail = (h - top - 2.0).max(line_h);
                let max_n = ((avail / line_h).floor() as usize).max(1);
                let mut chars: Vec<char> = text.chars().collect();
                if chars.len() > max_n {
                    chars.truncate(max_n.saturating_sub(1));
                    if max_n > 1 {
                        chars.push('…');
                    }
                }
                let total = chars.len() as f32 * line_h;
                let mut y = top + ((h - top - total) * 0.5).max(0.0);
                for ch in chars {
                    let mut s = String::new();
                    s.push(ch);
                    out.push(TextSpec::new(&s, 0.0, y, w, 15.0, fsz, c).center().bold());
                    y += line_h;
                }
            } else {
                let fsz = font_size(node, 14.0);
                out.push(TextSpec::new(text, 22.0, centered_y(h, fsz), (w - 28.0).max(0.0), h, fsz, c).bold());
            }
        }
        "tab" => {
            if text.is_empty() {
                return;
            }
            let fsz = font_size(node, 13.0);
            let c = if sel { rgb(0x19, 0x3C, 0x64) } else { rgb(0x33, 0x33, 0x33) };
            let mut s = TextSpec::new(text, 6.0, centered_y(h, fsz), (w - 12.0).max(0.0), h, fsz, c).center();
            if sel {
                s = s.bold();
            }
            out.push(s);
        }
        "toolbar" => {
            if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                out.push(TextSpec::new(text, 16.0, centered_y(h, fsz), (w - 28.0).max(0.0), h, fsz, rgb(0x22, 0x22, 0x22)));
            }
        }
        "popuptoolbar" => {
            if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                out.push(TextSpec::new(text, 8.0, centered_y(22.0, fsz), (w - 28.0).max(0.0), 22.0, fsz, rgb(0x22, 0x22, 0x22)).bold());
            }
        }
        "menuitem" => {
            if !text.is_empty() {
                let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
                out.push(TextSpec::new(text, 10.0, centered_y(h, fs), (w - 14.0).max(0.0), h, fs, c));
            }
        }
        "menubaritem" => {
            if !text.is_empty() {
                let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
                out.push(TextSpec::new(text, 2.0, centered_y(h, fs), (w - 4.0).max(0.0), h, fs, c).center());
            }
        }
        "popupbutton" => {
            if !text.is_empty() {
                let fsz = font_size(node, 14.0);
                out.push(TextSpec::new(text, 10.0, centered_y(h, fsz), (w - 28.0).max(0.0), h, fsz, rgb(0x22, 0x22, 0x22)).bold());
            }
        }
        "verticalmenuitem" => {
            if !text.is_empty() {
                let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
                out.push(TextSpec::new(text, 10.0, centered_y(h, fs), (w - 26.0).max(0.0), h, fs, c));
            }
        }
        "datagridcol" => {
            if get_bool(node, "complexHeader") {
                complex_header_text_specs(node, w, h, out);
            } else if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                let reserve = if get_number(node, "sortArrow").unwrap_or(0.0) != 0.0 { 24.0 } else { 12.0 };
                let color = if get_bool(node, "articleStyle") { rgb(0x00, 0x00, 0x00) } else { rgb(0x22, 0x22, 0x22) };
                out.push(TextSpec::new(text, 8.0, centered_y(h, fsz), (w - reserve).max(0.0), h, fsz, color).bold());
            }
        }
        "datagridcell" => {
            if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                let c = if sel {
                    0xFFFF_FFFF
                } else if get_bool(node, "articleStyle") || get_bool(node, "rollover") {
                    rgb(0x00, 0x00, 0x00)
                } else {
                    rgb(0x22, 0x22, 0x22)
                };
                let tree_indent = if get_number(node, "colIndex").unwrap_or(-1.0) == 0.0 {
                    get_number(node, "treeDepth").map(|depth| depth.max(0.0) * 14.0 + 14.0).unwrap_or(0.0)
                } else {
                    0.0
                };
                out.push(TextSpec::new(text, 6.0 + tree_indent, centered_y(h, fsz), (w - 12.0 - tree_indent).max(0.0), h, fsz, c));
            }
        }
        "treegridcol" => {
            if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                out.push(TextSpec::new(text, 8.0, centered_y(h, fsz), (w - 12.0).max(0.0), h, fsz, rgb(0x22, 0x22, 0x22)).bold());
            }
        }
        "treegridrow" => {
            let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
            let fsz = font_size(node, 13.0);
            let mut emitted = false;
            if let Some(pid) = node.parent {
                let headers: Vec<NodeId> = tree
                    .node(pid)
                    .children
                    .iter()
                    .copied()
                    .filter(|&c| tree.node(c).class_name == "flexlib.controls.TreeGridColumn")
                    .collect();
                if !headers.is_empty() && !text.is_empty() {
                    let parts: Vec<&str> = text.split(" | ").collect();
                    for (i, hc) in headers.iter().enumerate() {
                        let hn = tree.node(*hc);
                        let part = parts.get(i).copied().unwrap_or("");
                        // 首列文本起于披露图标 + 水平短线 + item 图标之后
                        // （Legacy label.x = startx），随缩进右移。
                        let xoff = if i == 0 && has_treegrid_list_data(node) {
                            get_number(node, "indent").unwrap_or(0.0) + 5.0
                                + get_number(node, "disclosureIconWidth").unwrap_or(11.0)
                                + get_number(node, "indentationGap").unwrap_or(15.0) / 3.0
                                + 12.0
                                + 4.0
                        } else if i == 0 {
                            30.0
                        } else {
                            6.0
                        };
                        out.push(TextSpec::new(
                            part,
                            hn.pos.0 + xoff,
                            centered_y(h, fsz),
                            (hn.actual.w - xoff - 4.0).max(0.0),
                            h,
                            fsz,
                            c,
                        ));
                    }
                    emitted = true;
                }
            }
            if !emitted && !text.is_empty() {
                out.push(TextSpec::new(text, 30.0, centered_y(h, fsz), (w - 34.0).max(0.0), h, fsz, c));
            }
        }
        "treeitem" => {
            // ICON_LIST 仅图标无标签；TEXT_LIST 无图标，标签贴左。
            if !text.is_empty() && get_bool_or(node, "showLabel", true) {
                let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
                let mode = node.get_style_value("mode").and_then(|v| v.as_str()).unwrap_or("tree");
                let (tx, tw) = if mode == "text" { (6.0, (w - 10.0).max(0.0)) } else { (28.0, (w - 32.0).max(0.0)) };
                out.push(TextSpec::new(text, tx, centered_y(h, fs), tw, h, fs, c));
            }
        }
        "mdiwindow" => {
            if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                let th = 20.0f32.min(h);
                let c = if sel { 0xFFFF_FFFF } else { rgb(0xEE, 0xF2, 0xF7) };
                // 右侧保留按钮区（最小化时无按钮，可用至右内边距）；超宽标题截断加 '…'，不压到按钮。
                let avail_w = (w - if get_bool(node, "mdi_minimized") || !get_bool_or(node, "mdi_controls", true) { 16.0 } else { 58.0 }).max(0.0);
                let fitted = truncate_title(text, avail_w, fsz);
                if !fitted.is_empty() {
                    out.push(TextSpec::new(&fitted, 8.0, centered_y(th, fsz), avail_w, th, fsz, c).bold());
                }
            }
        }
        "scheduleheader" => {
            if !text.is_empty() {
                let fsz = font_size(node, 12.0);
                out.push(TextSpec::new(text, 0.0, centered_y(h, fsz), w, h, fsz, rgb(0x33, 0x33, 0x33)).center());
            }
        }
        "scheduleentry" => {
            if !text.is_empty() {
                let (bx, by, bw, bh) = schedule_entry_rect(text, w, h);
                let c = if sel { 0xFFFF_FFFF } else { rgb(0x1E, 0x3A, 0x5C) };
                let fsz = font_size(node, 12.0);
                out.push(TextSpec::new(text, bx + 10.0, by + centered_y(bh, fsz), (bw - 14.0).max(0.0), bh, fsz, c));
            }
        }
        "timelinetick" => {
            if !text.is_empty() {
                let fsz = font_size(node, 12.0);
                out.push(TextSpec::new(text, 3.0, 1.0, (w - 4.0).max(0.0), 14.0, fsz, rgb(0x4A, 0x54, 0x60)));
            }
        }
        "highlighter" => {
            if !text.is_empty() {
                let fsz = font_size(node, 14.0);
                out.push(TextSpec::new(text, 6.0, centered_y(h, fsz), (w - 12.0).max(0.0), h, fsz, rgb(0x22, 0x22, 0x22)));
            }
        }
        "chartitem" => {
            if !text.is_empty() {
                let fsz = font_size(node, 12.0);
                out.push(TextSpec::new(text, 0.0, (h - 17.0).max(0.0), w, 15.0, fsz, rgb(0x33, 0x3D, 0x4A)).center());
            }
        }
        "hotspot" => {
            if !text.is_empty() {
                out.push(TextSpec::new(text, 3.0, 2.0, (w - 6.0).max(0.0), 13.0, 9.0, rgb(0x0F, 0x35, 0x60)));
            }
        }
        "iconloader" => {
            if !text.is_empty() && w > 20.0 {
                let name = text.rsplit('/').next().unwrap_or(text);
                out.push(TextSpec::new(name, 3.0, (h - 14.0).max(0.0), (w - 6.0).max(0.0), 12.0, 9.0, rgb(0x44, 0x55, 0x66)).center());
            }
        }
        "area" => {
            if !text.is_empty() {
                let fsz = font_size(node, 13.0);
                out.push(TextSpec::new(text, 0.0, centered_y(h, fsz), w, h, fsz, rgb(0x1F, 0x4E, 0x8A)).center());
            }
        }
        "container" | "generic" => {
            if !text.is_empty() {
                out.push(label_like(node, text, w, h, fs));
            }
        }
        "accordioncontent" => {}
        _ => {}
    }
}

/// 竖向文字变换：把文字坐标旋转 -90°（自下而上阅读）并放入高度为 `h` 的标题栏。
fn vertical_text_xform(hr: i32, origin: (i32, i32), h: f32) -> STransform {
    let s = fdiv(hr, 20);
    let mut m = Matrix::identity();
    m.a = 0;
    m.b = -s;
    m.c = s;
    m.d = 0;
    m.tx = origin.0 * hr;
    m.ty = origin.1 * hr + h.round() as i32 * hr;
    STransform { mat: m, ..STransform::identity() }
}


/// 自绘文本的旋转/缩放矩阵：以节点绝对位置 `(px, py)` 为枢轴，顺时针旋转
/// `angle_deg` 度。局部坐标仍使用 TextSpec 的 twips 布局空间。
fn rotated_text_xform(hr: i32, px: f32, py: f32, angle_deg: f32) -> STransform {
    let s = fdiv(hr, 20) as f32;
    let rad = angle_deg * std::f32::consts::PI / 180.0;
    let (sn, cs) = (rad.sin(), rad.cos());
    let mut m = Matrix::identity();
    m.a = (cs * s).round() as i32;
    m.b = (sn * s).round() as i32;
    m.c = (-sn * s).round() as i32;
    m.d = (cs * s).round() as i32;
    m.tx = (px * hr as f32).round() as i32;
    m.ty = (py * hr as f32).round() as i32;
    STransform { mat: m, ..STransform::identity() }
}

/// 重放节点的自绘指令（线条/矩形/圆形/多边形/旋转文本）。
fn paint_custom_scene(
    scene: &DrawScene,
    node_pos: (i32, i32),
    xform: &STransform,
    hr: i32,
    text_hr: i32,
    env: &mut PaintEnv,
    emit: &mut dyn FnMut(&ObjectCache),
) {
    if scene.ops.is_empty() {
        return;
    }
    let clip_for = |units: i32| {
        scene.clip_rect.map(|(x, y, w, h)| {
            (
                (node_pos.0 as f32 + x) * units as f32,
                (node_pos.1 as f32 + y) * units as f32,
                (node_pos.0 as f32 + x + w) * units as f32,
                (node_pos.1 as f32 + y + h) * units as f32,
            )
        })
    };
    let mut cache = ObjectCache::new();
    {
        let mut ctx = BuildCtx {
            dictionary: env.dictionary,
            bitmaps: &mut *env.bitmaps,
            jpeg_tables: env.jpeg_tables,
            antialias: env.antialias,
        };
        let mut p = Painter { ctx: &mut ctx, cache: &mut cache, xform, antialias: env.antialias };
        for op in scene.ops.iter() {
            match op {
                DrawOp::Line { x1, y1, x2, y2, width, color } => {
                    p.line(*x1, *y1, *x2, *y2, (*width).max(0.2), *color);
                }
                DrawOp::Rect { x, y, w, h, fill, border } => {
                    if let Some(c) = fill {
                        p.polygon(
                            &[(*x, *y), (*x + *w, *y), (*x + *w, *y + *h), (*x, *y + *h)],
                            &Fill::Solid(*c),
                        );
                    }
                    if let Some((c, bw)) = border {
                        let bw = *bw;
                        p.line(*x, *y, *x + *w, *y, bw, *c);
                        p.line(*x + *w, *y, *x + *w, *y + *h, bw, *c);
                        p.line(*x + *w, *y + *h, *x, *y + *h, bw, *c);
                        p.line(*x, *y + *h, *x, *y, bw, *c);
                    }
                }
                DrawOp::RoundRect { x, y, w, h, radius, fill, border } => {
                    let fill = fill.map(Fill::Solid);
                    p.round_box(*x, *y, *w, *h, *radius, fill.as_ref(), *border);
                }
                DrawOp::Circle { cx, cy, r, fill, border } => {
                    let fill = fill.map(Fill::Solid);
                    p.ellipse(*cx, *cy, *r, *r, fill.as_ref(), *border);
                }
                DrawOp::Polygon { points, color } => {
                    p.polygon(points, &Fill::Solid(*color));
                }
                DrawOp::Bitmap { x, y, w, h, image } => {
                    p.bitmap_rect(*x, *y, *w, *h, image.clone());
                }
                DrawOp::Text { .. } => {}
            }
        }
    }
    let _ = hr;
    if !cache.edges.is_empty() {
        emit(&cache);
    }
    for op in scene.ops.iter() {
        if let DrawOp::Text {
            pivot_x,
            pivot_y,
            offset_x,
            offset_y,
            text,
            w,
            h,
            size,
            color,
            angle_deg,
        } = op
        {
            if text.is_empty() || *w <= 0.0 || *h <= 0.0 {
                continue;
            }
            let spec = TextSpec::new(text, *offset_x, *offset_y, *w, *h, *size, *color);
            let px = node_pos.0 as f32 + *pivot_x;
            let py = node_pos.1 as f32 + *pivot_y;
            let xf = rotated_text_xform(text_hr, px, py, *angle_deg);
            for mut c in build_text_caches(env, &xf, &spec) {
                c.clip_rect = clip_for(text_hr);
                emit(&c);
            }
        }
    }
}

/// 递归绘制整棵节点树，对每个节点的绘制对象调用 `emit`。
pub fn paint_tree(
    tree: &Tree,
    root: NodeId,
    hr: i32,
    text_hr: i32,
    env: &mut PaintEnv,
    emit: &mut dyn FnMut(&ObjectCache),
) {
    paint_node(tree, root, 0, 0, None, hr, text_hr, env, emit);
}

fn paint_node(
    tree: &Tree,
    id: NodeId,
    parent_x: i32,
    parent_y: i32,
    parent_class: Option<&'static str>,
    hr: i32,
    text_hr: i32,
    env: &mut PaintEnv,
    emit: &mut dyn FnMut(&ObjectCache),
) {
    let node = tree.node(id);
    if !node.visible {
        return;
    }
    let x = parent_x + node.pos.0.round() as i32;
    let y = parent_y + node.pos.1.round() as i32;
    let w_px = node.actual.w.round().max(0.0);
    let h_px = node.actual.h.round().max(1.0);
    let has_children = !node.children.is_empty() || !node.raw_children.is_empty();
    let role = role_of(node.class_name, has_children, parent_class);
    let sel = is_selected(node);
    let collapsed = role == "windowshade"
        && (get_bool(node, "collapsed")
            || matches!(node.background_color, Some(c) if c.to_argb() == rgb(0xEF, 0xEF, 0xEF)));
    let xform = identity_transform(hr, (x, y));
    let xform_text = identity_transform(text_hr, (x, y));
    let w = w_px;
    let h = h_px;

    if w > 0.0 && h > 0.0 {
        let mut skin_cache = ObjectCache::new();
        {
            let mut ctx = BuildCtx {
                dictionary: env.dictionary,
                bitmaps: &mut *env.bitmaps,
                jpeg_tables: env.jpeg_tables,
                antialias: env.antialias,
            };
            let mut p = Painter { ctx: &mut ctx, cache: &mut skin_cache, xform: &xform, antialias: env.antialias };
            paint_skin(&mut p, tree, id, node, role, parent_class, w, h, sel);
        }
        if !skin_cache.edges.is_empty() {
            emit(&skin_cache);
        }

        // HAccordion 的窄标题栏：文字整体旋转 -90° 竖向排布（与 Legacy HAccordion 一致），
        // 避免逐字换行在 22px 宽的标题里被截断。
        let vertical_header = role == "accordionheader" && h > w * 2.0 && !node.text.is_empty();
        if vertical_header {
            let c = if sel { 0xFFFF_FFFF } else { rgb(0x22, 0x22, 0x22) };
            let spec = TextSpec::new(node.text.as_str(), 0.0, centered_y(w, 14.0), h, w, 14.0, c).center().bold();
            let xf = vertical_text_xform(text_hr, (x, y), h);
            for cache in build_text_caches(env, &xf, &spec) {
                emit(&cache);
            }
        } else {
            let mut specs = Vec::new();
            collect_texts(tree, id, node, parent_class, role, w, h, sel, collapsed, &mut specs);
            // 输入框：焦点/选区背景在文字下方，光标在文字上方。
            let mut caret_overlay: Option<ObjectCache> = None;
            if matches!(role, "textinput" | "textarea") && get_bool(node, "input_focused") {
                let show_prompt = get_bool(node, "input_prompt");
                if let Some((state, layout)) = build_input_layout(node, w, h, env.dictionary) {
                    // 选区高亮与文本使用同一套字形宽度和换行布局。
                    if !show_prompt {
                        let rects = input_selection_rects(&state, &layout);
                        if !rects.is_empty() {
                            let mut sel_cache = ObjectCache::new();
                            {
                                let mut ctx = BuildCtx {
                                    dictionary: env.dictionary,
                                    bitmaps: &mut *env.bitmaps,
                                    jpeg_tables: env.jpeg_tables,
                                    antialias: env.antialias,
                                };
                                let mut p = Painter { ctx: &mut ctx, cache: &mut sel_cache, xform: &xform, antialias: env.antialias };
                                for (x, y, rw, rh) in rects {
                                    p.hline(x, y, rw.max(1.0), rgb(0xB3, 0xD5, 0xFF), rh.max(1.0));
                                }
                            }
                            if !sel_cache.edges.is_empty() {
                                emit(&sel_cache);
                            }
                        }
                    }
                    // 光标竖线。CPU 后端会将 is_text 的对象放进后合成的文本层，
                    // 因而这里的标记也能保证光标画在文字上方。
                    if get_bool_or(node, "input_caret_visible", true) && (!show_prompt || state.sel_end == 0) {
                        if let Some((x, y, ch)) = input_caret_geometry(&state, &layout) {
                            let mut cache = ObjectCache::new();
                            {
                                let mut ctx = BuildCtx {
                                    dictionary: env.dictionary,
                                    bitmaps: &mut *env.bitmaps,
                                    jpeg_tables: env.jpeg_tables,
                                    antialias: env.antialias,
                                };
                                let mut p = Painter { ctx: &mut ctx, cache: &mut cache, xform: &xform_text, antialias: env.antialias };
                                p.vline(x, y, ch.max(4.0), rgb(0x10, 0x10, 0x10), 1.0);
                            }
                            if !cache.edges.is_empty() {
                                cache.is_text = true;
                                caret_overlay = Some(cache);
                            }
                        }
                    }
                }
            }
            for spec in &specs {
                for cache in build_text_caches(env, &xform_text, spec) {
                    emit(&cache);
                }
            }
            if let Some(cache) = caret_overlay {
                emit(&cache);
            }
        }
        if let Some(scene) = &node.custom_draw {
            paint_custom_scene(scene, (x, y), &xform, hr, text_hr, env, emit);
        }
    }

    for &child in node.children.iter().chain(node.raw_children.iter()) {
        if collapsed {
            continue;
        }
        paint_node(tree, child, x, y, Some(node.class_name), hr, text_hr, env, emit);
    }
}

#[cfg(test)]
mod spill_tests {
    use super::*;
    use rustflash_render::raster::Raster;

    #[test]
    fn top_round_gradient_does_not_spill_outside_bounds() {
        let mut cache = ObjectCache::new();
        let dict: HashMap<u16, Rc<Character>> = HashMap::new();
        let mut bm: BitmapMap = HashMap::new();
        let mut ctx = BuildCtx { dictionary: &dict, bitmaps: &mut bm, jpeg_tables: &[], antialias: true };
        let xf = identity_transform(4, (0, 8));
        {
            let mut p = Painter { ctx: &mut ctx, cache: &mut cache, xform: &xf, antialias: true };
            p.top_round_box(0.0, 0.0, 460.0, 22.0, 4.0, &Fill::vgrad(0xFFF6_F6F6, 0xFFD4_D4D4));
        }
        let mut r = Raster::new(1200, 60, true);
        r.begin_paint();
        r.add_background(0xFFFF_FFFF);
        r.add_object(&cache, None);
        r.paint_bits();
        for y in 0..60 {
            assert_eq!(r.img[y * 1200 + 600], 0x00FF_FFFF, "spill at row {y}");
            assert_eq!(r.img[y * 1200 + 1000], 0x00FF_FFFF, "spill at row {y}");
        }
    }

    #[test]
    fn truncate_title_fits_truncates_and_respects_width() {
        // 放得下：原样返回。
        assert_eq!(truncate_title("Short", 100.0, 11.5), "Short");
        // 超宽：截断并以 '…' 结尾，且测量宽度不超可用宽度。
        let long = "A very long MDI window title that will not fit";
        let fitted = truncate_title(long, 60.0, 11.5);
        assert!(fitted.ends_with('\u{2026}'), "fitted={fitted:?}");
        assert!(
            SimpleFontMetrics.measure(&fitted, 11.5).w <= 60.0,
            "fitted={fitted:?} too wide"
        );
        // 极窄：连 '…' 都放不下则返回空；空文本/零宽度亦返回空。
        assert_eq!(truncate_title(long, 1.0, 11.5), "");
        assert_eq!(truncate_title("", 100.0, 11.5), "");
        assert_eq!(truncate_title(long, 0.0, 11.5), "");
    }

}

#[cfg(test)]
mod input_layout_tests {
    use super::*;

    fn input_node(text: &str) -> Node {
        let mut node = Node::new("mx.controls.TextInput");
        node.text = text.to_string();
        node.style_overrides.insert("caret".into(), StyleValue::Number(0.0));
        node.style_overrides.insert("sel_anchor".into(), StyleValue::Number(0.0));
        node
    }

    #[test]
    fn caret_hit_test_and_geometry_use_real_glyph_layout() {
        let node = input_node("WWWW");
        let dictionary = HashMap::new();
        let (state, layout) = build_input_layout(&node, 200.0, 24.0, &dictionary).unwrap();
        let geoms = layout.line_geoms(&state);
        let first_boundary = geoms[0].xs[1] as f32 / 20.0;
        // W 的真实 advance 明显大于 SimpleFontMetrics 的 0.55em 估计。
        assert_eq!(input_caret_for_point(&node, 200.0, 24.0, first_boundary, 12.0), 1);

        let mut end_node = node.clone();
        end_node.style_overrides.insert("caret".into(), StyleValue::Number(4.0));
        end_node.style_overrides.insert("sel_anchor".into(), StyleValue::Number(4.0));
        let (state, layout) = build_input_layout(&end_node, 200.0, 24.0, &dictionary).unwrap();
        let geoms = layout.line_geoms(&state);
        let (x, _y, height) = input_caret_geometry(&state, &layout).unwrap();
        assert_eq!(x, geoms[0].xs[4] as f32 / 20.0);
        assert!(height > 0.0);
    }

    #[test]
    fn caret_pixels_follow_layout_and_blink_visibility() {
        use crate::core::{Color, Size, Tree};
        use crate::display::cpu::{paint_cpu_rgba, CpuTarget};

        fn render(visible: bool) -> Vec<u8> {
            let mut tree = Tree::new();
            let id = tree.add_node("mx.controls.TextInput");
            {
                let node = tree.node_mut(id);
                node.actual = Size::new(200.0, 24.0);
                node.text = "WWWW".into();
                node.background_color = Some(Color::WHITE);
                node.style_overrides.insert("input_focused".into(), StyleValue::Bool(true));
                node.style_overrides.insert("input_prompt".into(), StyleValue::Bool(false));
                node.style_overrides.insert("input_caret_visible".into(), StyleValue::Bool(visible));
                node.style_overrides.insert("caret".into(), StyleValue::Number(4.0));
                node.style_overrides.insert("sel_anchor".into(), StyleValue::Number(4.0));
            }
            paint_cpu_rgba(&tree, id, &CpuTarget::new(200, 24))
        }

        let on = render(true);
        let off = render(false);
        let mut diff_x = Vec::new();
        for y in 0..24 {
            for x in 0..200 {
                let i = (y * 200 + x) * 4;
                if on[i..i + 4] != off[i..i + 4] {
                    diff_x.push(x);
                }
            }
        }
        assert!(!diff_x.is_empty(), "caret visibility must change rendered pixels");
        let node = input_node("WWWW");
        let mut node = node;
        node.style_overrides.insert("caret".into(), StyleValue::Number(4.0));
        node.style_overrides.insert("sel_anchor".into(), StyleValue::Number(4.0));
        let (state, layout) = build_input_layout(&node, 200.0, 24.0, &HashMap::new()).unwrap();
        let (caret_x, _caret_y, _caret_h) = input_caret_geometry(&state, &layout).unwrap();
        assert!(diff_x.iter().all(|x| (*x as f32 - caret_x).abs() <= 2.0),
            "caret pixels {:?} are not at layout x={caret_x}", diff_x);
    }

    #[test]
    fn input_layout_converts_char_caret_to_utf16() {
        let node = input_node("A😀B");
        let mut node = node;
        node.style_overrides.insert("caret".into(), StyleValue::Number(2.0));
        node.style_overrides.insert("sel_anchor".into(), StyleValue::Number(2.0));
        let (state, _layout) = build_input_layout(&node, 200.0, 24.0, &HashMap::new()).unwrap();
        assert_eq!(state.sel_end, 3, "A + surrogate pair");
        assert_eq!(char_index_of_utf16("A😀B", state.sel_end), 2);
    }
}

#[cfg(test)]
mod pixel_golden_tests {
    use super::*;
    use crate::display::cpu::{paint_cpu_rgba, CpuTarget};
    use crate::core::{Color, StyleValue, Tree};

    fn rgba_of(class: &'static str, w: usize, h: usize, styles: &[(&str, StyleValue)]) -> Vec<u8> {
        let mut tree = Tree::new();
        let id = tree.add_node(class);
        {
            let n = tree.node_mut(id);
            n.actual = crate::core::Size::new(w as f32, h as f32);
            n.visible = true;
            for (k, v) in styles {
                n.style_overrides.insert((*k).to_string(), v.clone());
            }
        }
        let mut target = CpuTarget::new(w, h);
        target.background = 0xFF00_00FF; // 蓝底：区分透明/圆角切角
        paint_cpu_rgba(&tree, id, &target)
    }

    fn px(rgba: &[u8], w: usize, x: usize, y: usize) -> [u8; 4] {
        let i = (y * w + x) * 4;
        [rgba[i], rgba[i + 1], rgba[i + 2], rgba[i + 3]]
    }

    fn close(got: [u8; 4], want: [u8; 4], tol: u8) {
        for i in 0..3 {
            assert!(
                (got[i] as i32 - want[i] as i32).abs() <= tol as i32,
                "pixel {got:?} not within {tol} of {want:?}"
            );
        }
    }

    fn nums(v: &[f32]) -> StyleValue {
        StyleValue::Numbers(v.to_vec())
    }

    fn cols(v: &[u32]) -> StyleValue {
        StyleValue::Numbers(v.iter().map(|&c| c as f32).collect())
    }

    #[test]
    fn enhanced_button_up_gradient_and_border() {
        let rgba = rgba_of(
            "flexlib.skins.EnhancedButtonSkin",
            40,
            22,
            &[
                ("skinState", StyleValue::Str("upSkin".into())),
                ("cornerRadii", nums(&[4.0, 4.0, 4.0, 4.0])),
                ("fillColors", cols(&[0xFFFFFF, 0xEFEFEF])),
                ("fillAlphas", nums(&[1.0, 1.0])),
                ("fillColorRatios", nums(&[0.0, 255.0])),
                ("borderColor", cols(&[0xC0C0C0])),
                ("borderThickness", StyleValue::Number(1.0)),
                ("highlightAlphas", nums(&[0.45, 0.0])),
            ],
        );
        // 圆角切角：(0,0) 在半径 4 的圆外 → 蓝底；（1,1) 位于弧边缘，
        // 超采样下被边框部分覆盖（不再是纯蓝）。
        assert_eq!(px(&rgba, 40, 0, 0), [0, 0, 255, 255]);
        assert!(px(&rgba, 40, 1, 1)[2] < 240, "(1,1) should be skin-covered: {:?}", px(&rgba, 40, 1, 1));
        // 左边框中部：border 渐变中点 ≈ mix(0xC0C0C0, 0x606060, 0.5)
        close(px(&rgba, 40, 0, 11), [143, 143, 143, 255], 3);
        // 底部填充：渐变接近 0xEFEFEF
        close(px(&rgba, 40, 20, 20), [0xEF, 0xEF, 0xEF, 255], 3);
    }

    #[test]
    fn enhanced_button_over_uses_over_colors() {
        let rgba = rgba_of(
            "flexlib.skins.EnhancedButtonSkin",
            40,
            22,
            &[
                ("skinState", StyleValue::Str("overSkin".into())),
                ("cornerRadii", nums(&[4.0, 4.0, 4.0, 4.0])),
                ("fillColors", cols(&[0xFFFFFF, 0xEFEFEF])),
                ("overFillColors", cols(&[0xFFE8C0, 0xFFB060])),
                ("fillAlphas", nums(&[1.0, 1.0])),
                ("borderColor", cols(&[0xC0C0C0])),
                ("borderThickness", StyleValue::Number(1.0)),
                ("themeColor", cols(&[0x0072BC])),
            ],
        );
        // 顶部边框 = themeColor（渐变在像素左上角采样，y=0 → t=0）
        close(px(&rgba, 40, 20, 0), [0x00, 0x72, 0xBC, 255], 3);
        // 底部填充：内填充 bbox y=1..21，y=20 → t=0.95，
        // mix(0xFFE8C0, 0xFFB060, 0.95) = (255, 179, 101)
        close(px(&rgba, 40, 20, 20), [0xFF, 0xB3, 0x65, 255], 3);
    }

    #[test]
    fn enhanced_button_disabled_reduces_alpha() {
        let rgba = rgba_of(
            "flexlib.skins.EnhancedButtonSkin",
            40,
            22,
            &[
                ("skinState", StyleValue::Str("disabledSkin".into())),
                ("cornerRadii", nums(&[4.0, 4.0, 4.0, 4.0])),
                ("fillColors", cols(&[0xFFFFFF, 0xFFFFFF])),
                ("fillAlphas", nums(&[1.0, 1.0])),
                ("borderColor", cols(&[0xC0C0C0])),
                ("borderThickness", StyleValue::Number(1.0)),
            ],
        );
        // disFillAlphas = 1 - 0.15 = 0.85：内填充白@0.85 叠在不透明的
        // 边框渐变基底（y=11 → t=0.5，灰 0x90）之上 → 255*0.85 + 144*0.15 ≈ 238
        close(px(&rgba, 40, 20, 11), [238, 238, 238, 255], 2);
    }

    #[test]
    fn slider_highlight_three_lines() {
        let rgba = rgba_of(
            "flexlib.skins.SliderHighlightSkin",
            40,
            4,
            &[("themeColor", cols(&[0xFF0000]))],
        );
        // h/2=2: y=2 alpha 0.7, y=1 alpha 1, y=0 alpha 0.4（叠蓝底）
        assert_eq!(px(&rgba, 40, 20, 1), [255, 0, 0, 255]);
        close(px(&rgba, 40, 20, 0), [102, 0, 152, 255], 2); // 红@0.4 + 蓝@0.6
        close(px(&rgba, 40, 20, 2), [179, 0, 76, 255], 2); // 红@0.7 + 蓝@0.3
        assert_eq!(px(&rgba, 40, 20, 3), [0, 0, 255, 255]);
    }

    #[test]
    fn slider_thumb_up_border_fill_and_grip() {
        let rgba = rgba_of(
            "flexlib.skins.SliderThumbHighlightSkin",
            15,
            11,
            &[
                ("skinState", StyleValue::Str("thumbUpSkin".into())),
                ("cornerRadius", StyleValue::Number(4.0)),
                ("fillColors", cols(&[0xFFFFFF, 0xEFEFEF])),
                ("fillAlphas", nums(&[1.0, 1.0])),
                ("borderColor", cols(&[0xC0C0C0])),
                ("themeColor", cols(&[0x0072BC])),
            ],
        );
        // 左边框起始色 = borderColor：(1,10) 位于高光区（x=1..6.5, y<9）
        // 之外、边框环（x=1）之上，水平渐变 x=1 → t=0。
        close(px(&rgba, 15, 1, 10), [192, 192, 192, 255], 3);
        // grip 线 x=3..8, y∈{1,3,5,7,9}：黑@0.4 压暗填充；
        // (10,5) 在内填充内、距 grip 与高光区之外。
        let grip = px(&rgba, 15, 4, 5);
        let plain = px(&rgba, 15, 10, 5);
        assert!(grip[0] + 30 < plain[0], "grip {grip:?} not darker than plain {plain:?}");
    }

    #[test]
    fn slider_thumb_no_grip_has_no_dark_lines() {
        let rgba = rgba_of(
            "flexlib.skins.SliderThumbNoGripHighlightSkin",
            15,
            11,
            &[
                ("skinState", StyleValue::Str("thumbUpSkin".into())),
                ("cornerRadius", StyleValue::Number(4.0)),
                ("fillColors", cols(&[0xFFFFFF, 0xEFEFEF])),
                ("fillAlphas", nums(&[1.0, 1.0])),
                ("borderColor", cols(&[0xC0C0C0])),
            ],
        );
        // grip 行 y=5 与相邻行 y=4 在同一 x（同填充渐变、同高光）：
        // NoGrip 不画 grip，两行应一致。
        let grip_row = px(&rgba, 15, 4, 5);
        let plain_row = px(&rgba, 15, 4, 4);
        assert!(
            (grip_row[0] as i32 - plain_row[0] as i32).abs() <= 2,
            "no-grip darkened: {grip_row:?} vs {plain_row:?}"
        );
    }

    #[test]
    fn tab_pop_up_up_shadow_lines() {
        let rgba = rgba_of(
            "flexlib.skins.TabPopUpButtonSkin",
            40,
            22,
            &[
                ("skinState", StyleValue::Str("upSkin".into())),
                ("cornerRadius", StyleValue::Number(4.0)),
                ("fillColors", cols(&[0xFFFFFF, 0xEFEFEF])),
                ("fillAlphas", nums(&[1.0, 1.0])),
                ("borderColor", cols(&[0xC0C0C0])),
                ("themeColor", cols(&[0x0072BC])),
            ],
        );
        // 顶部边框渐变起始 = borderColorDrk1 (adjustBrightness2(0xC0C0C0,-50)=0x606060)
        close(px(&rgba, 40, 20, 0), [96, 96, 96, 255], 3);
        // 阴影线 h-2=20: 黑@0.09 叠 falseFill 底色
        let shadow = px(&rgba, 40, 20, 20);
        let plain = px(&rgba, 40, 20, 10);
        assert!(shadow[0] < plain[0], "shadow {shadow:?} not darker than {plain:?}");
        // h-3=19 阴影更浅
        assert!(px(&rgba, 40, 20, 19)[0] > shadow[0]);
    }

    #[test]
    fn treegrid_trunk_branch_row() {
        // depth=2：祖先竖线以 x=5+11/2=10.5 为中心，1px 线覆盖 [10,11)
        // 即像素 10 全覆盖白@0.5 → (128,128,255)；当前层级图标中心
        // x=15+5+11/2=25.5（像素 25 全覆盖），水平线自图标右缘 31 起
        // 延伸 gap/3=5，y=9.5..10.5（像素 9/10 各 50% 覆盖）。
        let rgba = rgba_of(
            "flexlib.controls.TreeGridRow",
            120,
            20,
            &[
                ("depth", StyleValue::Number(2.0)),
                ("indent", StyleValue::Number(15.0)),
                ("indentationGap", StyleValue::Number(15.0)),
                ("trunkOffsetTop", StyleValue::Number(0.0)),
                ("trunkOffsetBottom", StyleValue::Number(0.0)),
                ("hasChildren", StyleValue::Bool(true)),
                ("hasSibling", StyleValue::Bool(true)),
                ("disclosureIconWidth", StyleValue::Number(11.0)),
                ("disclosureIconHeight", StyleValue::Number(11.0)),
                ("disclosureIconY", StyleValue::Number(4.5)),
            ],
        );
        close(px(&rgba, 120, 10, 10), [128, 128, 254, 255], 2);
        assert_eq!(px(&rgba, 120, 11, 10), [0, 0, 255, 255]);
        // 图标上方竖线（y<4.5）与下方竖线（y>15.5）
        close(px(&rgba, 120, 25, 2), [128, 128, 254, 255], 2);
        close(px(&rgba, 120, 25, 18), [128, 128, 254, 255], 2);
        assert_eq!(px(&rgba, 120, 26, 18), [0, 0, 255, 255]);
        // 水平线两行（y=9,10 各 50% 覆盖），y=11 之外为纯蓝
        close(px(&rgba, 120, 33, 9), [64, 64, 254, 255], 2);
        close(px(&rgba, 120, 33, 10), [64, 64, 254, 255], 2);
        assert_eq!(px(&rgba, 120, 33, 11), [0, 0, 255, 255]);
    }

    #[test]
    fn treegrid_trunk_leaf_row() {
        // 叶子（无子、hasSibling）：无祖先线；图标中心竖线 x=10.5 贯穿
        // 全高，水平线自图标中心起延伸 5。竖线全覆盖白@0.5 → (128,128,255)。
        let rgba = rgba_of(
            "flexlib.controls.TreeGridRow",
            120,
            20,
            &[
                ("depth", StyleValue::Number(1.0)),
                ("indent", StyleValue::Number(0.0)),
                ("indentationGap", StyleValue::Number(15.0)),
                ("trunkOffsetTop", StyleValue::Number(0.0)),
                ("trunkOffsetBottom", StyleValue::Number(0.0)),
                ("hasChildren", StyleValue::Bool(false)),
                ("hasSibling", StyleValue::Bool(true)),
                ("disclosureIconWidth", StyleValue::Number(11.0)),
                ("disclosureIconHeight", StyleValue::Number(11.0)),
                ("disclosureIconY", StyleValue::Number(4.5)),
            ],
        );
        close(px(&rgba, 120, 10, 3), [128, 128, 254, 255], 2);
        close(px(&rgba, 120, 13, 9), [64, 64, 254, 255], 2);
        assert_eq!(px(&rgba, 120, 13, 11), [0, 0, 255, 255]);
        assert_eq!(px(&rgba, 120, 20, 3), [0, 0, 255, 255]);
    }

    #[test]
    fn fire_input_radial_gradient() {
        // createInput 基底：colors [0xFF6600, 0xFFCC00] + 尾随黑@0.6，
        // 三个 entry 均匀分布（0 / 0.5 / 1.0），渐变半径 = 0.5 * min(w,h)。
        let rgba = rgba_of(
            "flexlib.controls.Fire",
            60,
            60,
            &[("colors", cols(&[0xFF6600, 0xFFCC00]))],
        );
        // 中心 → 第一色
        assert_eq!(px(&rgba, 60, 30, 30), [255, 102, 0, 255]);
        // 距中心 15px → t=0.5 → 第二色
        assert_eq!(px(&rgba, 60, 30, 15), [255, 204, 0, 255]);
        // 角落超出渐变半径 → 尾随黑@0.6 叠蓝底（强度近 256 时取整差 1）
        close(px(&rgba, 60, 0, 0), [0, 0, 101, 255], 2);
    }

    #[test]
    fn datagrid_scrollbar_uses_drag_canvas_overlay_pixels_without_arrows() {
        let grid_bar = rgba_of(
            "flexlib.controls.DataGridScrollBar",
            10,
            100,
            &[
                ("scrollTrackY", StyleValue::Number(2.0)),
                ("scrollTrackH", StyleValue::Number(96.0)),
                ("scrollThumbY", StyleValue::Number(20.0)),
                ("scrollThumbH", StyleValue::Number(14.0)),
                ("scrollEnabled", StyleValue::Bool(true)),
            ],
        );
        let drag_canvas = rgba_of(
            "flexlib.controls.DragScrollingCanvas",
            30,
            100,
            &[
                ("contentW", StyleValue::Number(900.0)),
                ("contentH", StyleValue::Number(600.0)),
                ("scrollX", StyleValue::Number(0.0)),
                ("scrollY", StyleValue::Number(100.0)),
                ("scrollButtons", StyleValue::Bool(false)),
            ],
        );

        // 两种控件的轨道和拇指分别取相同颜色；DataGrid 不再有箭头/外框。
        close(px(&grid_bar, 10, 5, 50), px(&drag_canvas, 30, 23, 50), 1);
        close(px(&grid_bar, 10, 5, 25), px(&drag_canvas, 30, 23, 20), 1);
        assert_eq!(px(&grid_bar, 10, 5, 0), [0, 0, 255, 255]);
        assert_eq!(px(&grid_bar, 10, 5, 99), [0, 0, 255, 255]);
        assert_eq!(px(&grid_bar, 10, 1, 50), [0, 0, 255, 255]);
        assert_eq!(px(&grid_bar, 10, 8, 50), [0, 0, 255, 255]);
    }

    #[test]
    fn complex_header_article_style_paints_diagonals_and_black_grid() {
        let rgba = rgba_of(
            "flexlib.controls.DataGridColumn",
            100,
            44,
            &[
                ("complexHeader", StyleValue::Bool(true)),
                ("articleStyle", StyleValue::Bool(true)),
            ],
        );
        // HeaderRenderer 的两条线分别经过 (80, 17.6) 和 (25, 22)。
        let first_diagonal = (16..21).any(|y| (78..84).any(|x| px(&rgba, 100, x, y)[0] < 160));
        let second_diagonal = (20..25).any(|y| (23..29).any(|x| px(&rgba, 100, x, y)[0] < 160));
        assert!(first_diagonal, "first diagonal is missing");
        assert!(second_diagonal, "second diagonal is missing");
        // 斜线之间的区域仍是白色，表头右边界和底部是黑色网格线。
        assert_eq!(px(&rgba, 100, 90, 40), [255, 255, 255, 255]);
        assert_eq!(px(&rgba, 100, 99, 20), [0, 0, 0, 255]);
        assert_eq!(px(&rgba, 100, 80, 43), [0, 0, 0, 255]);
    }

    #[test]
    fn article_grid_cells_use_white_and_cnblogs_selection_color() {
        let normal = rgba_of(
            "flexlib.controls.DataGridCell",
            40,
            20,
            &[("articleStyle", StyleValue::Bool(true))],
        );
        assert_eq!(px(&normal, 40, 20, 10), [255, 255, 255, 255]);
        assert_eq!(px(&normal, 40, 39, 10), [0, 0, 0, 255]);
        assert_eq!(px(&normal, 40, 20, 19), [0, 0, 0, 255]);

        let selected = rgba_of(
            "flexlib.controls.DataGridCell",
            40,
            20,
            &[
                ("articleStyle", StyleValue::Bool(true)),
                ("skinSelected", StyleValue::Bool(true)),
            ],
        );
        assert_eq!(px(&selected, 40, 20, 10), [0, 0x99, 0xCC, 255]);

        let hovered = rgba_of(
            "flexlib.controls.DataGridCell",
            40,
            20,
            &[
                ("articleStyle", StyleValue::Bool(true)),
                ("rollover", StyleValue::Bool(true)),
            ],
        );
        assert_eq!(px(&hovered, 40, 20, 10), [0x99, 0xCC, 0xFF, 255]);
    }

    #[test]
    fn complex_header_labels_have_article_positions_and_visible_glyphs() {
        let _ = rustflash_render::fonts::register_font_swf(
            "宋体",
            include_bytes!("../../../../assets/fonts/宋体.swf"),
        );
        let mut tree = Tree::new();
        let id = tree.add_node("flexlib.controls.DataGridColumn");
        {
            let node = tree.node_mut(id);
            node.style_overrides.insert("complexHeader".into(), StyleValue::Bool(true));
            node.style_overrides.insert("complexHeaderLeft".into(), StyleValue::Str("分类".into()));
            node.style_overrides.insert("complexHeaderMiddle".into(), StyleValue::Str("内容".into()));
            node.style_overrides.insert("complexHeaderRight".into(), StyleValue::Str("详细".into()));
        }
        let mut specs = Vec::new();
        complex_header_text_specs(tree.node(id), 100.0, 44.0, &mut specs);
        assert_eq!(specs.len(), 3);
        assert_eq!(specs[0].text, "分类");
        assert_eq!(specs[1].text, "内容");
        assert_eq!(specs[2].text, "详细");

        let label_h = (line_height_px(13.0) + 4.0).max(18.0);
        assert_eq!(specs[0].x, 2.0);
        assert_eq!(specs[0].y, 44.0 - label_h);
        assert_eq!(specs[1].x, 50.0);
        assert_eq!(specs[1].y, 24.0);
        assert_eq!(specs[2].align, 1, "right label must be right aligned");
        assert_eq!(specs[2].x + specs[2].w, 100.0);

        for spec in &specs {
            let def = edit_def_for_spec(spec);
            let state = rustflash_render::textedit::EditState::new(&def);
            let layout = build_layout(&def, &state, &HashMap::new());
            assert!(layout.visible_lines() >= 1, "label {} was clipped", spec.text);
            assert!(
                layout.glyphs.iter().all(|glyph| *glyph != rustflash_render::textedit::INVALID_GLYPH),
                "label {} has missing Chinese glyphs",
                spec.text
            );
        }

        // 在避开斜线的区域检查最终 CPU 合成结果，不仅验证布局，也验证中文
        // 字形确实被绘制到左下、中间和右上三个标签位置。
        let rgba = rgba_of(
            "flexlib.controls.DataGridColumn",
            100,
            44,
            &[
                ("complexHeader", StyleValue::Bool(true)),
                ("articleStyle", StyleValue::Bool(true)),
                ("complexHeaderLeft", StyleValue::Str("分类".into())),
                ("complexHeaderMiddle", StyleValue::Str("内容".into())),
                ("complexHeaderRight", StyleValue::Str("详细".into())),
            ],
        );
        let dark_in = |x0: usize, x1: usize, y0: usize, y1: usize| {
            let mut count = 0;
            for y in y0..y1 {
                for x in x0..x1 {
                    let p = px(&rgba, 100, x, y);
                    if p[0] < 100 && p[1] < 100 && p[2] < 100 {
                        count += 1;
                    }
                }
            }
            count
        };
        assert!(dark_in(2, 25, 27, 42) > 0, "left Chinese label is not visible");
        assert!(dark_in(52, 75, 26, 40) > 0, "middle Chinese label is not visible");
        assert!(dark_in(76, 96, 1, 12) > 0, "right Chinese label is not visible");
    }

    #[test]
    fn color_import_sanity() {
        let _ = Color::BLACK;
    }

    #[test]
    fn gradient_and_hline_mapping() {
        // 回归：渐变在像素左上角采样（t = y/h），1px 线恰好落在自己的行。
        // 垂直黑→白渐变 20x10：y=0 → 0，y=9 → 230（t=0.9）。
        let rgba = rgba_of("flexlib.skins.__GradientProbe", 20, 10, &[("probeKind", StyleValue::Number(0.0))]);
        assert_eq!(px(&rgba, 20, 10, 0), [0, 0, 0, 255]);
        assert_eq!(px(&rgba, 20, 10, 5), [128, 128, 128, 255]);
        assert_eq!(px(&rgba, 20, 10, 9), [230, 230, 230, 255]);
        // 水平黑→白渐变 20x10：x=0 → 0，x=10 → 128，x=19 → 243（t=0.95）。
        let rgba = rgba_of("flexlib.skins.__GradientProbe", 20, 10, &[("probeKind", StyleValue::Number(1.0))]);
        assert_eq!(px(&rgba, 20, 0, 5), [0, 0, 0, 255]);
        assert_eq!(px(&rgba, 20, 10, 5), [128, 128, 128, 255]);
        assert_eq!(px(&rgba, 20, 19, 5), [243, 243, 243, 255]);
        // 红色 1px hline @ y=1，20x4：仅 y=1 为纯红。
        let rgba = rgba_of("flexlib.skins.__GradientProbe", 20, 4, &[("probeKind", StyleValue::Number(2.0))]);
        assert_eq!(px(&rgba, 20, 10, 0), [0, 0, 255, 255]);
        assert_eq!(px(&rgba, 20, 10, 1), [255, 0, 0, 255]);
        assert_eq!(px(&rgba, 20, 10, 2), [0, 0, 255, 255]);
    }

    #[test]
    fn button_icon_and_selected_skin_render_pixels() {
        let rgba = rgba_of(
            "mx.controls.Button",
            25,
            23,
            &[("icon", StyleValue::Str("zoom_in".into()))],
        );
        let mut colored = 0;
        let mut warm = 0;
        for y in 0..23 {
            for x in 0..25 {
                let p = px(&rgba, 25, x, y);
                let r = p[0] as i32;
                let g = p[1] as i32;
                let b = p[2] as i32;
                if (r - g).abs() > 30 || (b - r).abs() > 30 {
                    colored += 1;
                }
                if r > g + 50 && r > b + 60 {
                    warm += 1;
                }
            }
        }
        assert!(colored > 30, "zoom icon should draw blue/warm pixels");
        assert!(warm > 4, "zoom icon should include the orange handle");

        let selected = rgba_of(
            "mx.controls.Button",
            60,
            23,
            &[("skinSelected", StyleValue::Bool(true))],
        );
        let center = px(&selected, 60, 30, 11);
        assert!(center[2] > center[0] + 40, "selected button should paint blue gradient");
    }

    #[test]
    fn bitmap_draw_op_scales_and_blends_pixels() {
        let img = Rc::new(rustflash_render::bitmap::BitmapData {
            width: 2,
            height: 2,
            pixels: vec![0xFFFF_0000, 0xFF00_FF00, 0x8000_00FF, 0x00FF_FFFF],
        });
        let mut tree = Tree::new();
        let id = tree.add_node("mx.controls.Image");
        {
            let n = tree.node_mut(id);
            n.actual = crate::core::Size::new(20.0, 20.0);
            n.visible = true;
            n.custom_draw = Some(DrawScene::new(vec![DrawOp::Bitmap {
                x: 0.0,
                y: 0.0,
                w: 20.0,
                h: 20.0,
                image: img,
            }]));
        }
        let mut target = CpuTarget::new(20, 20);
        target.background = 0xFFFF_FFFF;
        let rgba = paint_cpu_rgba(&tree, id, &target);
        assert_eq!(px(&rgba, 20, 5, 5), [255, 0, 0, 255]);
        assert_eq!(px(&rgba, 20, 15, 5), [0, 255, 0, 255]);
        let blend = px(&rgba, 20, 5, 15);
        assert!(blend[2] >= 250 && (120..=136).contains(&blend[0]) && (120..=136).contains(&blend[1]),
            "semi-transparent blue should blend with white: {blend:?}");
        assert_eq!(px(&rgba, 20, 15, 15), [255, 255, 255, 255]);
    }
}
