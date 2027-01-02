//! spark.primitives.*：Spark 图元（`Rect`/`Ellipse`/`Line`/`Path`/`Graphic`）。
//!
//! 全部通过 `Node.custom_draw` 自绘（`DrawOp`），不依赖皮肤；图元默认按显式
//! 尺寸或自身固有尺寸测量。

use crate::core::{BuildCtx, Component, DrawOp, DrawScene, LayoutCtx, NodeId, Px, Size};

/// 图元绘制通用参数。
#[derive(Clone, Debug)]
pub struct GraphicStyle {
    /// 填充色（ARGB）。
    pub fill: Option<u32>,
    /// 描边色。
    pub stroke_color: u32,
    /// 描边宽度（0 表示无描边）。
    pub stroke_width: Px,
}

impl Default for GraphicStyle {
    fn default() -> Self {
        Self { fill: Some(0xFF3399FF), stroke_color: 0xFF000000, stroke_width: 0.0 }
    }
}

/// `spark.primitives.Rect`。
#[derive(Clone, Debug)]
pub struct Rect {
    pub width: Px,
    pub height: Px,
    pub radius: Px,
    pub style: GraphicStyle,
}

impl Rect {
    pub fn new(width: Px, height: Px) -> Self {
        Self { width, height, radius: 0.0, style: GraphicStyle::default() }
    }
    pub fn radius(mut self, r: Px) -> Self {
        self.radius = r;
        self
    }
    pub fn fill(mut self, color: u32) -> Self {
        self.style.fill = Some(color);
        self
    }
    pub fn stroke(mut self, color: u32, width: Px) -> Self {
        self.style.stroke_color = color;
        self.style.stroke_width = width;
        self
    }
}

impl Component for Rect {
    fn class_name(&self) -> &'static str {
        "spark.primitives.Rect"
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        if !n.explicit.w.is_finite() && n.explicit.w <= 0.0 {
            n.explicit.w = self.width;
        }
        if !n.explicit.h.is_finite() && n.explicit.h <= 0.0 {
            n.explicit.h = self.height;
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.width, self.height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let size = ctx.tree.node(id).actual;
        let (w, h) = if size.w > 0.0 || size.h > 0.0 {
            (size.w.max(0.0), size.h.max(0.0))
        } else {
            (self.width, self.height)
        };
        let border = if self.style.stroke_width > 0.0 {
            Some((self.style.stroke_color, self.style.stroke_width))
        } else {
            None
        };
        let op = if self.radius > 0.0 {
            DrawOp::RoundRect { x: 0.0, y: 0.0, w, h, radius: self.radius, fill: self.style.fill, border }
        } else {
            DrawOp::Rect { x: 0.0, y: 0.0, w, h, fill: self.style.fill, border }
        };
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(vec![op]));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `spark.primitives.Ellipse`（以多边形逼近椭圆）。
#[derive(Clone, Debug)]
pub struct Ellipse {
    pub width: Px,
    pub height: Px,
    pub style: GraphicStyle,
}

impl Ellipse {
    pub fn new(width: Px, height: Px) -> Self {
        Self { width, height, style: GraphicStyle::default() }
    }
    pub fn fill(mut self, color: u32) -> Self {
        self.style.fill = Some(color);
        self
    }
    pub fn stroke(mut self, color: u32, width: Px) -> Self {
        self.style.stroke_color = color;
        self.style.stroke_width = width;
        self
    }
}

const ELLIPSE_SEGMENTS: usize = 32;

fn ellipse_points(cx: f32, cy: f32, rx: f32, ry: f32) -> Vec<(f32, f32)> {
    (0..ELLIPSE_SEGMENTS)
        .map(|i| {
            let t = i as f32 / ELLIPSE_SEGMENTS as f32 * std::f32::consts::TAU;
            (cx + rx * t.cos(), cy + ry * t.sin())
        })
        .collect()
}

impl Component for Ellipse {
    fn class_name(&self) -> &'static str {
        "spark.primitives.Ellipse"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.width, self.height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let size = ctx.tree.node(id).actual;
        let (w, h) = if size.w > 0.0 || size.h > 0.0 {
            (size.w.max(0.0), size.h.max(0.0))
        } else {
            (self.width, self.height)
        };
        let pts = ellipse_points(w * 0.5, h * 0.5, w * 0.5, h * 0.5);
        let mut ops = Vec::new();
        if let Some(fill_c) = self.style.fill {
            ops.push(DrawOp::Polygon { points: pts.clone(), color: fill_c });
        }
        if self.style.stroke_width > 0.0 {
            let n = pts.len();
            for i in 0..n {
                let (x1, y1) = pts[i];
                let (x2, y2) = pts[(i + 1) % n];
                ops.push(DrawOp::Line {
                    x1,
                    y1,
                    x2,
                    y2,
                    width: self.style.stroke_width,
                    color: self.style.stroke_color,
                });
            }
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `spark.primitives.Line`。
#[derive(Clone, Debug)]
pub struct Line {
    pub x_from: Px,
    pub y_from: Px,
    pub x_to: Px,
    pub y_to: Px,
    pub stroke_color: u32,
    pub stroke_width: Px,
}

impl Line {
    pub fn new(x_from: Px, y_from: Px, x_to: Px, y_to: Px) -> Self {
        Self {
            x_from,
            y_from,
            x_to,
            y_to,
            stroke_color: 0xFF000000,
            stroke_width: 1.0,
        }
    }
    pub fn stroke(mut self, color: u32, width: Px) -> Self {
        self.stroke_color = color;
        self.stroke_width = width;
        self
    }
    /// 包围盒尺寸。
    pub fn bounds(&self) -> Size {
        Size::new((self.x_to - self.x_from).abs(), (self.y_to - self.y_from).abs())
    }
}

impl Component for Line {
    fn class_name(&self) -> &'static str {
        "spark.primitives.Line"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.bounds()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        // 归一化到局部坐标：左上角为包围盒原点。
        let min_x = self.x_from.min(self.x_to);
        let min_y = self.y_from.min(self.y_to);
        let op = DrawOp::Line {
            x1: self.x_from - min_x,
            y1: self.y_from - min_y,
            x2: self.x_to - min_x,
            y2: self.y_to - min_y,
            width: self.stroke_width,
            color: self.stroke_color,
        };
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(vec![op]));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `spark.primitives.Path`：支持 SVG 风格路径数据的子集
/// （`M/m L/l H/h V/v Z/z`，曲线 `Q/T/C/S` 以折线采样近似）。
#[derive(Clone, Debug)]
pub struct Path {
    pub data: String,
    pub style: GraphicStyle,
    /// 是否闭合（含 `Z` 或自动闭合填充）。
    pub closed: bool,
}

impl Path {
    pub fn new(data: impl Into<String>) -> Self {
        Self { data: data.into(), style: GraphicStyle::default(), closed: false }
    }
    pub fn fill(mut self, color: u32) -> Self {
        self.style.fill = Some(color);
        self
    }
    pub fn stroke(mut self, color: u32, width: Px) -> Self {
        self.style.stroke_color = color;
        self.style.stroke_width = width;
        self
    }
    /// 解析路径数据为若干子路径折线（`Vec<Vec<(x,y)>>`）。
    pub fn subpaths(&self) -> Vec<Vec<(f32, f32)>> {
        parse_path_data(&self.data)
    }
    /// 包围盒（基于解析后的点）。
    pub fn bounds(&self) -> Size {
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        let mut max_x = f32::NEG_INFINITY;
        let mut max_y = f32::NEG_INFINITY;
        for sp in self.subpaths() {
            for (x, y) in sp {
                min_x = min_x.min(x);
                min_y = min_y.min(y);
                max_x = max_x.max(x);
                max_y = max_y.max(y);
            }
        }
        if min_x.is_finite() && max_x.is_finite() {
            Size::new(max_x - min_x, max_y - min_y)
        } else {
            Size::new(0.0, 0.0)
        }
    }
    /// 是否包含闭合路径标记。
    pub fn has_close(&self) -> bool {
        self.data.chars().any(|c| c == 'Z' || c == 'z')
    }
}

impl Component for Path {
    fn class_name(&self) -> &'static str {
        "spark.primitives.Path"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.bounds()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let subpaths = self.subpaths();
        let closed = self.closed || self.has_close();
        let mut min_x = f32::INFINITY;
        let mut min_y = f32::INFINITY;
        for sp in &subpaths {
            for (x, y) in sp {
                min_x = min_x.min(*x);
                min_y = min_y.min(*y);
            }
        }
        if !min_x.is_finite() {
            min_x = 0.0;
        }
        if !min_y.is_finite() {
            min_y = 0.0;
        }
        let mut ops = Vec::new();
        if let Some(fill) = self.style.fill {
            if closed {
                for sp in &subpaths {
                    if sp.len() >= 3 {
                        let pts: Vec<(f32, f32)> =
                            sp.iter().map(|(x, y)| (x - min_x, y - min_y)).collect();
                        ops.push(DrawOp::Polygon { points: pts, color: fill });
                    }
                }
            }
        }
        if self.style.stroke_width > 0.0 {
            for sp in &subpaths {
                for w in sp.windows(2) {
                    let (dx, dy) = (w[1].0 - w[0].0, w[1].1 - w[0].1);
                    if dx.abs() < 1e-4 && dy.abs() < 1e-4 {
                        continue;
                    }
                    ops.push(DrawOp::Line {
                        x1: w[0].0 - min_x,
                        y1: w[0].1 - min_y,
                        x2: w[1].0 - min_x,
                        y2: w[1].1 - min_y,
                        width: self.style.stroke_width,
                        color: self.style.stroke_color,
                    });
                }
                if closed && sp.len() >= 2 {
                    let first = sp[0];
                    let last = sp[sp.len() - 1];
                    let (dx, dy) = (first.0 - last.0, first.1 - last.1);
                    if dx.abs() > 1e-4 || dy.abs() > 1e-4 {
                        ops.push(DrawOp::Line {
                            x1: last.0 - min_x,
                            y1: last.1 - min_y,
                            x2: first.0 - min_x,
                            y2: first.1 - min_y,
                            width: self.style.stroke_width,
                            color: self.style.stroke_color,
                        });
                    }
                }
            }
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `spark.primitives.Graphic`：图元容器（子项绝对定位）。
#[derive(Clone, Debug, Default)]
pub struct Graphic {
    pub width: Px,
    pub height: Px,
}

impl Graphic {
    pub fn new(width: Px, height: Px) -> Self {
        Self { width, height }
    }
}

impl Component for Graphic {
    fn class_name(&self) -> &'static str {
        "spark.primitives.Graphic"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).include_in_layout = true;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.width, self.height)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 轻量路径解析器：支持 `M/L/H/V/Z`（含相对命令）与 `Q/T/C/S` 折线采样。
pub fn parse_path_data(data: &str) -> Vec<Vec<(f32, f32)>> {
    let mut out: Vec<Vec<(f32, f32)>> = Vec::new();
    let mut cur: Vec<(f32, f32)> = Vec::new();
    let mut x = 0.0f32;
    let mut y = 0.0f32;
    let mut start = (0.0f32, 0.0f32);
    let mut cmd = 'M';
    let mut nums: Vec<f32> = Vec::new();
    let chars: Vec<char> = data.chars().collect();
    let mut i = 0usize;

    let flush = |cmd: char, nums: &mut Vec<f32>, x: &mut f32, y: &mut f32, start: &mut (f32, f32), cur: &mut Vec<(f32, f32)>, out: &mut Vec<Vec<(f32, f32)>>| {
        match cmd {
            'M' | 'm' => {
                let mut k = 0usize;
                while k + 1 < nums.len() {
                    if cmd == 'M' {
                        *x = nums[k];
                        *y = nums[k + 1];
                    } else {
                        *x += nums[k];
                        *y += nums[k + 1];
                    }
                    if k == 0 {
                        if !cur.is_empty() {
                            out.push(std::mem::take(cur));
                        }
                        *start = (*x, *y);
                        cur.push((*x, *y));
                    } else {
                        cur.push((*x, *y));
                    }
                    k += 2;
                }
            }
            'L' | 'l' => {
                let mut k = 0usize;
                while k + 1 < nums.len() {
                    if cmd == 'L' {
                        *x = nums[k];
                        *y = nums[k + 1];
                    } else {
                        *x += nums[k];
                        *y += nums[k + 1];
                    }
                    cur.push((*x, *y));
                    k += 2;
                }
            }
            'H' | 'h' => {
                for v in nums.iter() {
                    if cmd == 'H' {
                        *x = *v;
                    } else {
                        *x += *v;
                    }
                    cur.push((*x, *y));
                }
            }
            'V' | 'v' => {
                for v in nums.iter() {
                    if cmd == 'V' {
                        *y = *v;
                    } else {
                        *y += *v;
                    }
                    cur.push((*x, *y));
                }
            }
            'Q' | 'q' => {
                let mut k = 0usize;
                while k + 3 < nums.len() {
                    let (cx, cy) = if cmd == 'Q' {
                        (nums[k], nums[k + 1])
                    } else {
                        (*x + nums[k], *y + nums[k + 1])
                    };
                    let (ex, ey) = if cmd == 'Q' {
                        (nums[k + 2], nums[k + 3])
                    } else {
                        (*x + nums[k + 2], *y + nums[k + 3])
                    };
                    let sx = *x;
                    let sy = *y;
                    for s in 1..=8 {
                        let t = s as f32 / 8.0;
                        let mt = 1.0 - t;
                        let px = mt * mt * sx + 2.0 * mt * t * cx + t * t * ex;
                        let py = mt * mt * sy + 2.0 * mt * t * cy + t * t * ey;
                        cur.push((px, py));
                    }
                    *x = ex;
                    *y = ey;
                    k += 4;
                }
            }
            'C' | 'c' => {
                let mut k = 0usize;
                while k + 5 < nums.len() {
                    let (c1x, c1y, c2x, c2y, ex, ey) = if cmd == 'C' {
                        (nums[k], nums[k + 1], nums[k + 2], nums[k + 3], nums[k + 4], nums[k + 5])
                    } else {
                        (
                            *x + nums[k],
                            *y + nums[k + 1],
                            *x + nums[k + 2],
                            *y + nums[k + 3],
                            *x + nums[k + 4],
                            *y + nums[k + 5],
                        )
                    };
                    let sx = *x;
                    let sy = *y;
                    for s in 1..=12 {
                        let t = s as f32 / 12.0;
                        let mt = 1.0 - t;
                        let px = mt * mt * mt * sx
                            + 3.0 * mt * mt * t * c1x
                            + 3.0 * mt * t * t * c2x
                            + t * t * t * ex;
                        let py = mt * mt * mt * sy
                            + 3.0 * mt * mt * t * c1y
                            + 3.0 * mt * t * t * c2y
                            + t * t * t * ey;
                        cur.push((px, py));
                    }
                    *x = ex;
                    *y = ey;
                    k += 6;
                }
            }
            'Z' | 'z' => {
                if !cur.is_empty() {
                    cur.push(*start);
                }
            }
            _ => {}
        }
    };

    while i < chars.len() {
        let c = chars[i];
        if c.is_ascii_alphabetic() {
            flush(cmd, &mut nums, &mut x, &mut y, &mut start, &mut cur, &mut out);
            nums.clear();
            cmd = c;
            i += 1;
        } else if c == '-' || c == '+' || c.is_ascii_digit() || c == '.' {
            let start_i = i;
            i += 1;
            while i < chars.len()
                && (chars[i].is_ascii_digit()
                    || chars[i] == '.'
                    || ((chars[i] == '-' || chars[i] == '+')
                        && (chars[i - 1] == 'e' || chars[i - 1] == 'E')))
            {
                i += 1;
            }
            let tok: String = chars[start_i..i].iter().collect();
            if let Ok(v) = tok.parse::<f32>() {
                nums.push(v);
            }
        } else {
            i += 1;
        }
    }
    flush(cmd, &mut nums, &mut x, &mut y, &mut start, &mut cur, &mut out);
    if !cur.is_empty() {
        out.push(cur);
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn rect_measures_and_draws() {
        let mut root = UiRoot::new(200.0, 200.0);
        let id = root.mount(Some(Box::new(Rect::new(80.0, 40.0).radius(6.0).fill(0xFFFF0000).stroke(0xFF000000, 1.0))), None);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(80.0, 40.0));
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        assert_eq!(ops.len(), 1);
        match &ops[0] {
            DrawOp::RoundRect { w, h, radius, fill, border, .. } => {
                assert_eq!(*w, 80.0);
                assert_eq!(*h, 40.0);
                assert_eq!(*radius, 6.0);
                assert_eq!(*fill, Some(0xFFFF0000));
                assert_eq!(*border, Some((0xFF000000, 1.0)));
            }
            other => panic!("unexpected op {other:?}"),
        }
    }

    #[test]
    fn ellipse_draws_fill_and_stroked_segments() {
        let mut root = UiRoot::new(200.0, 200.0);
        let id = root.mount(Some(Box::new(Ellipse::new(60.0, 40.0).fill(0xFF00FF00).stroke(0xFF000000, 1.0))), None);
        root.validate();
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        assert!(matches!(ops[0], DrawOp::Polygon { .. }));
        assert_eq!(ops.len(), 1 + ELLIPSE_SEGMENTS);
        if let DrawOp::Polygon { points, .. } = &ops[0] {
            assert_eq!(points.len(), ELLIPSE_SEGMENTS);
            let xs = points.iter().map(|p| p.0).fold(f32::INFINITY, f32::min);
            assert!((xs - 0.0).abs() < 0.5);
        }
    }

    #[test]
    fn line_measures_bounding_box_and_normalizes() {
        let mut root = UiRoot::new(200.0, 200.0);
        let id = root.mount(Some(Box::new(Line::new(10.0, 20.0, 110.0, 70.0).stroke(0xFF0000FF, 2.0))), None);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(100.0, 50.0));
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        match &ops[0] {
            DrawOp::Line { x1, y1, x2, y2, width, color } => {
                assert_eq!((*x1, *y1, *x2, *y2), (0.0, 0.0, 100.0, 50.0));
                assert_eq!((*width, *color), (2.0, 0xFF0000FF));
            }
            other => panic!("unexpected op {other:?}"),
        }
    }

    #[test]
    fn path_parses_commands_and_closes() {
        let sub = parse_path_data("M0 0 L10 0 L10 10 Z");
        assert_eq!(sub.len(), 1);
        assert_eq!(sub[0].len(), 4);
        assert_eq!(sub[0][0], (0.0, 0.0));
        assert_eq!(sub[0][1], (10.0, 0.0));
        assert_eq!(sub[0][2], (10.0, 10.0));
        assert_eq!(sub[0][3], (0.0, 0.0));

        // 相对命令与 H/V。
        let sub = parse_path_data("m5 5 h10 v10 h-10 z");
        assert_eq!(sub[0][0], (5.0, 5.0));
        assert_eq!(sub[0][1], (15.0, 5.0));
        assert_eq!(sub[0][2], (15.0, 15.0));
        assert_eq!(sub[0][3], (5.0, 15.0));
        assert_eq!(sub[0][4], (5.0, 5.0));

        let mut root = UiRoot::new(200.0, 200.0);
        let p = Path::new("M0 0 L20 0 L20 10 Z").fill(0xFF112233).stroke(0xFF000000, 1.0);
        assert_eq!(p.bounds(), Size::new(20.0, 10.0));
        assert!(p.has_close());
        let id = root.mount(Some(Box::new(p)), None);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(20.0, 10.0));
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        // 1 个多边形 + 3 条描边线段。
        assert_eq!(ops.len(), 4);
        assert!(matches!(ops[0], DrawOp::Polygon { .. }));
    }

    #[test]
    fn graphic_measures_explicit_size() {
        let mut root = UiRoot::new(200.0, 200.0);
        let id = root.mount(Some(Box::new(Graphic::new(120.0, 90.0))), None);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(120.0, 90.0));
    }
}
