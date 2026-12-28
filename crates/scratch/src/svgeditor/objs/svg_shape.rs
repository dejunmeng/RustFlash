//! `SVGShape.as`：矢量路径造型对象与「线段点列 -> 二次贝塞尔曲线」算法。
//!
//! `drawSegment` / `getQuadraticBezierPoints` / `bezierSplit` / `controlPoint`
//! 与 AS3 原版逐行对应，包括 `Point.interpolate` 中点、容差 1 像素与
//! `0.666` 控制点缩放系数。无 Flash `Graphics`，绘制操作不落像素，返回
//! [`PathDrawContext`] 供调用方生成 `<path d="...">`。

use crate::flash::{Matrix, Point, Rectangle};
use crate::svgutils::{SvgElement, SvgRenderedPath};
use super::{BezierCurve, PathDrawContext, SvgEditable};

const TOLERANCE: f64 = 1.0;

#[derive(Clone, Debug)]
pub struct SVGShape {
    pub element: SvgElement,
    pub transform: Matrix,
    /// 最近一次 `redraw()` 通过 `SVGPath::render` 得到的结果。
    pub rendered_path: Option<SvgRenderedPath>,
}

impl SVGShape {
    pub fn new(element: SvgElement) -> Self {
        Self {
            element,
            transform: Matrix::identity(),
            rendered_path: None,
        }
    }

    pub fn clone_obj(&self) -> SVGShape {
        let mut c = SVGShape::new(self.element.clone_element());
        c.transform = self.transform;
        c.redraw();
        c
    }

    /// 对应 `getAttribute("points")`：优先读取 `SvgValue::Points`；若缺失则由
    /// `path` 命令的保存点合成（原版 `getAttribute` 对 `points` 是动态数组）。
    pub fn points(&self) -> Vec<Point> {
        match self.element.get_attribute("points") {
            Some(crate::svgutils::SvgValue::Points(pts)) => {
                pts.iter().map(|&(x, y)| Point::new(x, y)).collect()
            }
            Some(crate::svgutils::SvgValue::String(s)) => {
                // 若 points 仍是字符串（convertToPath 怪癖），尝试解析成坐标对
                let nums = self.element.extract_numeric_args(s);
                nums.chunks_exact(2)
                    .map(|c| Point::new(c[0], c[1]))
                    .collect()
            }
            _ => self
                .element
                .path
                .iter()
                .map(|c| {
                    let (x, y) = c.saved_point();
                    Point::new(x, y)
                })
                .collect(),
        }
    }

    /// 对应 `fromLinesToCurves()`。
    ///
    /// 原版还会清空 `graphics` 并向其中描边/填充；这里只保留对元素的写回
    /// （`kind="editable"`）与返回的贝塞尔路径上下文。`fill` 默认值规则：
    /// 首尾点距离 >= 10 时 `"none"`，否则 `"black"`。
    pub fn from_lines_to_curves(&mut self) -> PathDrawContext {
        let pts = self.points();
        if pts.is_empty() {
            return PathDrawContext::new();
        }
        self.element.set_attribute("kind", "editable");

        // 原版先根据 stroke/fill 配置设置 graphics.lineStyle / beginFill；
        // 这些参数在无像素渲染的移植中不再使用，但默认 fill 的判定仍保留。
        let last = *pts.last().unwrap();
        let first = pts[0];
        let default_fill = if distance(&last, &first) >= 10.0 {
            "none"
        } else {
            "black"
        };
        let fill = self
            .element
            .get_attribute("fill")
            .cloned()
            .unwrap_or_else(|| crate::svgutils::SvgValue::String(default_fill.to_string()));
        let _fill_is_none = fill.as_str() == Some("none");
        self.draw_bezier_points()
    }

    /// 对应 `saveCurves(param1:PathDrawContext)`。
    pub fn save_curves(&mut self, ctx: &PathDrawContext) {
        let pts = self.points();
        if pts.is_empty() {
            return;
        }
        let mut d = format!("M{},{}", num(pts[0].x), num(pts[0].y));
        if ctx.curves.is_empty() {
            if pts.len() > 1 {
                d.push_str(&format!(" L{},{}", num(pts[1].x), num(pts[1].y)));
            }
        } else {
            d.push_str(" Q");
            for c in &ctx.curves {
                d.push_str(&format!(
                    "{},{} {},{} ",
                    num(c.c.x),
                    num(c.c.y),
                    num(c.p.x),
                    num(c.p.y)
                ));
            }
        }
        self.element.set_path(&d);
    }

    /// 对应 `drawBezierPoints(param1:Graphics)`；返回生成的 [`PathDrawContext`]。
    pub fn draw_bezier_points(&mut self) -> PathDrawContext {
        let pts = self.points();
        let mut ctx = PathDrawContext::new();
        if pts.is_empty() {
            return ctx;
        }
        if pts.len() < 3 {
            // 原版只有 moveTo + lineTo（两点时 lineTo 第二个点；一点时可能越界）
            return ctx;
        }
        let first = pts[0];
        let mut i = 1usize;
        while i < pts.len() - 1 {
            draw_segment(pts[i - 1], pts[i], pts[i + 1], &mut ctx);
            i += 1;
        }
        let last = *pts.last().unwrap();
        let closes = distance(&last, &first) < 10.0;
        if closes {
            draw_segment(pts[pts.len() - 2], last, first, &mut ctx);
        } else {
            draw_segment(pts[pts.len() - 2], last, last, &mut ctx);
        }
        ctx
    }

    /// 对应 `SVGShape.drawSegment`。
    pub fn draw_segment(p1: Point, p2: Point, p3: Point, ctx: &mut PathDrawContext) {
        draw_segment(p1, p2, p3, ctx);
    }
}

fn num(v: f64) -> String {
    crate::value::number_to_string(v)
}

fn distance(a: &Point, b: &Point) -> f64 {
    ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
}

fn sub(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}

fn add(a: Point, b: Point) -> Point {
    Point::new(a.x + b.x, a.y + b.y)
}

fn length(a: Point) -> f64 {
    (a.x * a.x + a.y * a.y).sqrt()
}

fn normalize(mut p: Point, len: f64) -> Point {
    let cur = length(p);
    // AS3 Point.normalize：当前长度为 0 时保持零向量
    if cur != 0.0 {
        let scale = len / cur;
        p.x *= scale;
        p.y *= scale;
    }
    p
}

fn interpolate(p1: Point, p2: Point, f: f64) -> Point {
    Point::new(p2.x * f + p1.x * (1.0 - f), p2.y * f + p1.y * (1.0 - f))
}

fn draw_segment(p1: Point, p2: Point, p3: Point, ctx: &mut PathDrawContext) {
    // AS3: param2=p1, param3=p2, param4=p3
    // _loc_6 = |p1 - p2|, _loc_7 = |p2 - p3|, _loc_8 = |p1 - p3|
    let l6 = distance(&p1, &p2);
    let l7 = distance(&p2, &p3);
    let l8 = distance(&p1, &p3);
    let ratio = l8 / (l6 + l7);
    let min_len = l6.min(l7);
    let v = sub(p2, p1);
    let mut ctrl = control_point(p1, p2, p3);
    let scale = ratio * ratio * min_len * 0.666;
    ctrl.x *= scale;
    ctrl.y *= scale;
    let prev_ctrl = if ctx.acurve() {
        add(p1, sub(p1, ctx.lastcxy().unwrap_or(p1)))
    } else {
        p1
    };
    let ctrl2 = add(p1, sub(v, ctrl));
    get_quadratic_bezier_points(p1, prev_ctrl, ctrl2, p2, ctx);
    ctx.set_acurve(true);
    ctx.set_lastcxy(ctrl2);
}

fn get_quadratic_bezier_points(
    p1: Point,
    p2: Point,
    p3: Point,
    p4: Point,
    ctx: &mut PathDrawContext,
) {
    let inter = intersect_2_lines(p1, p2, p3, p4);
    if let Some(i) = inter {
        if !i.x.is_nan() && !i.y.is_nan() {
            let ax = (p1.x + p4.x + i.x * 4.0 - (p2.x + p3.x) * 3.0) * 0.125;
            let ay = (p1.y + p4.y + i.y * 4.0 - (p2.y + p3.y) * 3.0) * 0.125;
            if ax * ax + ay * ay <= TOLERANCE * TOLERANCE {
                ctx.curves.push(BezierCurve { p: p4, c: i });
                return;
            }
        }
    } else {
        let mid = interpolate(p1, p4, 0.5);
        if distance(&p1, &mid) <= TOLERANCE {
            ctx.curves.push(BezierCurve { p: p4, c: mid });
            return;
        }
    }
    let split = bezier_split(p1, p2, p3, p4);
    let b0 = split.0;
    let b1 = split.1;
    get_quadratic_bezier_points(p1, b0.1, b0.2, b0.3, ctx);
    get_quadratic_bezier_points(b1.0, b1.1, b1.2, p4, ctx);
}

fn intersect_2_lines(p1: Point, p2: Point, p3: Point, p4: Point) -> Option<Point> {
    let x1 = p1.x;
    let y1 = p1.y;
    let x2 = p4.x;
    let y2 = p4.y;
    let a = p2.x - x1;
    let b = p3.x - x2;
    if a == 0.0 && b == 0.0 {
        return None;
    }
    let m1 = (p2.y - y1) / a;
    let m2 = (p3.y - y2) / b;
    if a == 0.0 {
        return Some(Point::new(x1, m2 * (x1 - x2) + y2));
    }
    if b == 0.0 {
        return Some(Point::new(x2, m1 * (x2 - x1) + y1));
    }
    let x = ((-m2) * x2 + y2 + m1 * x1 - y1) / (m1 - m2);
    let y = m1 * (x - x1) + y1;
    Some(Point::new(x, y))
}

/// 对应 `bezierSplit`，返回 `(b0, b1)`，每个是 `(a,b,c,d)` 四控制点。
fn bezier_split(
    p1: Point,
    p2: Point,
    p3: Point,
    p4: Point,
) -> ((Point, Point, Point, Point), (Point, Point, Point, Point)) {
    let l5 = interpolate(p1, p2, 0.5);
    let l6 = interpolate(p2, p3, 0.5);
    let l7 = interpolate(p3, p4, 0.5);
    let l8 = interpolate(l5, l6, 0.5);
    let l9 = interpolate(l6, l7, 0.5);
    let l10 = interpolate(l8, l9, 0.5);
    ((p1, l5, l8, l10), (l10, l9, l7, p4))
}

fn control_point(p1: Point, p2: Point, p3: Point) -> Point {
    let d1 = normalize(sub(p1, p2), 1.0);
    let d2 = normalize(sub(p3, p2), 1.0);
    let sum = add(d1, d2);
    let mut v = Point::new(-sum.y, sum.x);
    if v.x * d2.x + v.y * d2.y < 0.0 {
        v = Point::new(-v.x, -v.y);
    }
    v
}

impl SvgEditable for SVGShape {
    fn get_element(&mut self) -> SvgElement {
        self.element.transform = Some(self.transform);
        self.element.clone_element()
    }

    fn redraw(&mut self) {
        self.element.update_path();
        self.rendered_path = crate::svgutils::SVGPath::render(&self.element);
    }

    fn clone_editable(&self) -> Box<dyn SvgEditable> {
        Box::new(self.clone_obj())
    }

    fn matrix(&self) -> Matrix {
        self.transform
    }
    fn set_matrix(&mut self, m: Matrix) {
        self.transform = m;
    }
    fn element(&self) -> &SvgElement {
        &self.element
    }
    fn element_mut(&mut self) -> &mut SvgElement {
        &mut self.element
    }
    fn local_bounds(&self) -> Rectangle {
        let mut tmp = self.element.clone_element();
        if tmp.path.is_empty() {
            tmp.update_path();
        }
        if let Some(r) = crate::svgutils::path_bounds(&tmp.path) {
            return r;
        }
        // 没有 path 时退化为 points 的包围盒
        let pts = self.points();
        if pts.is_empty() {
            return Rectangle::new(0.0, 0.0, 0.0, 0.0);
        }
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for p in pts {
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        Rectangle::new(min_x, min_y, max_x - min_x, max_y - min_y)
    }
    fn is_shape(&self) -> bool {
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::SvgValue;

    fn make_shape(points: Vec<(f64, f64)>) -> SVGShape {
        let mut el = SvgElement::new("path", "p1");
        el.set_attribute("points", SvgValue::Points(points));
        SVGShape::new(el)
    }

    #[test]
    fn intersect_and_bezier_split_basic() {
        let i = intersect_2_lines(
            Point::new(0.0, 0.0),
            Point::new(10.0, 10.0),
            Point::new(0.0, 10.0),
            Point::new(10.0, 0.0),
        )
        .unwrap();
        assert!((i.x - 5.0).abs() < 1e-9 && (i.y - 5.0).abs() < 1e-9);
        // 两条竖线 -> None
        assert!(intersect_2_lines(
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(2.0, 0.0),
            Point::new(2.0, 10.0),
        )
        .is_none());
        let (b0, b1) = bezier_split(
            Point::new(0.0, 0.0),
            Point::new(0.0, 10.0),
            Point::new(10.0, 10.0),
            Point::new(10.0, 0.0),
        );
        // 中点 de Casteljau：x=5, y=(7.5+7.5)/2=7.5
        assert!((b0.3.x - 5.0).abs() < 1e-9 && (b0.3.y - 7.5).abs() < 1e-9);
        assert!((b1.0.x - 5.0).abs() < 1e-9 && (b1.0.y - 7.5).abs() < 1e-9);
    }

    #[test]
    fn draw_segment_generates_curves_and_save_curves_roundtrip() {
        // 折线三角形：首尾距离 <10 视为闭合；drawBezierPoints 应产生曲线
        let mut shape = make_shape(vec![(0.0, 0.0), (20.0, 0.0), (10.0, 15.0)]);
        let ctx = shape.draw_bezier_points();
        assert!(!ctx.curves.is_empty());
        assert!(ctx.acurve());
        shape.save_curves(&ctx);
        let d = shape.element.get_string("d", "");
        assert!(d.starts_with("M0,0 Q"));
        // 只有两个点时 curves 为空，saveCurves 写出 L 第二点
        let mut line = make_shape(vec![(0.0, 0.0), (50.0, 20.0)]);
        let ctx2 = line.from_lines_to_curves();
        assert!(ctx2.curves.is_empty());
        line.save_curves(&ctx2);
        assert_eq!(line.element.get_string("d", ""), "M0,0 L50,20");
        assert_eq!(line.element.get_string("kind", ""), "editable");
    }

    #[test]
    fn clone_and_get_element_sync_transform() {
        let mut shape = make_shape(vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]);
        shape.transform = Matrix::new(1.0, 0.0, 0.0, 1.0, 5.0, 6.0);
        shape.element.set_path("M0,0 L10,0 L10,10 Z");
        let mut el = shape.get_element();
        assert_eq!(el.transform.map(|m| m.tx), Some(5.0));
        el.set_attribute("fill", "#FF0000");
        let mut clone = shape.clone_obj();
        let cel = clone.get_element();
        assert_eq!(cel.get_string("fill", ""), "");
        // redraw 会计算 rendered_path
        clone.redraw();
        assert!(clone.rendered_path.is_some());
    }
}
