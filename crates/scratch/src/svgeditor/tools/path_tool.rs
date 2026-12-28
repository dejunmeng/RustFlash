//! `PathTool.as`：自由手绘铅笔工具，含补点、平滑与去重算法。
//!
//! 所有算法（`fillWithPoints` 每轮在距离 >5 的线段间插中点、`smoothPoints`
//! 半径 2 均值滤波、`deletePoints` 按夹角余弦 > -0.9 或边长 >20 保留点）
//! 与原版一致；`Graphics` 即时描线仅作为数据过程，不生成像素。

use crate::flash::Point;
use crate::svgutils::{ShapeProperties, SvgElement, SvgValue};
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::objs::{SVGShape, PathDrawContext};

#[derive(Clone, Debug)]
pub struct PathTool {
    pub drawn_pts: Option<Vec<Point>>,
    pub new_element: Option<SvgElement>,
    pub new_object: Option<SVGShape>,
    /// 正在绘制的工作对象（mouseUp 后清空）。
    pub svg_shape: Option<SVGShape>,
    pub shift_down: bool,
    pub cursor_bm_name: Option<String>,
    pub cursor_hotspot: Option<Point>,
    pub discarded: bool,
    /// 最近一次 `mouse_up` 得到的曲线上下文。
    pub last_curves: Option<PathDrawContext>,
}

impl Default for PathTool {
    fn default() -> Self {
        Self::new()
    }
}

impl PathTool {
    pub fn new() -> Self {
        Self {
            drawn_pts: None,
            new_element: None,
            new_object: None,
            svg_shape: None,
            shift_down: false,
            cursor_bm_name: Some("pencilCursor".to_string()),
            cursor_hotspot: Some(Point::new(0.0, 16.0)),
            discarded: false,
            last_curves: None,
        }
    }

    /// 对应 `mouseDown(point)`。
    pub fn mouse_down(&mut self, point: Point, props: &ShapeProperties, shift_key: bool) {
        self.drawn_pts = Some(vec![point]);
        let mut elem = SvgElement::new("path", "");
        elem.set_attribute("d", " ");
        elem.apply_shape_props(props, false);
        let mut shape = SVGShape::new(elem.clone());
        shape.redraw();
        self.new_element = Some(elem);
        self.svg_shape = Some(shape.clone());
        self.new_object = Some(shape);
        self.shift_down = shift_key;
        self.discarded = false;
        self.last_curves = None;
    }

    /// 对应 `mouseMove(point)`；`shift_down` 时仅临时连线，不把点加入 `drawnPts`。
    pub fn mouse_move(&mut self, point: Point, shift_down: bool) {
        self.shift_down = shift_down;
        if shift_down {
            // 原版清空 gfx 后按 drawnPts + point 重画临时折线；不修改 drawnPts
            return;
        }
        if let Some(pts) = &mut self.drawn_pts {
            pts.push(point);
        }
    }

    /// 对应 `mouseUp(point)`，返回 finalized 造型（若有效）。
    pub fn mouse_up(&mut self, point: Point, shift_down: bool) -> Option<SVGShape> {
        self.shift_down = shift_down;
        let mut pts = self.drawn_pts.take()?;
        if pts.is_empty() {
            return None;
        }
        pts.push(point);
        if let Some(elem) = &mut self.new_element {
            elem.set_attribute("points", SvgValue::Points(pts.iter().map(|p| (p.x, p.y)).collect()));
        }
        // new_element 与 svg_shape.element 在原版是同一对象引用，这里需同步
        if let (Some(elem), Some(shape)) = (&self.new_element, &mut self.svg_shape) {
            shape.element = elem.clone();
        }
        let mut result = self.process_path();
        if let Some(shape) = &mut self.svg_shape {
            shape.redraw();
            if !self.discarded {
                result = Some(shape.clone());
                self.new_object = Some(shape.clone());
            }
        }
        self.drawn_pts = None;
        self.new_element = None;
        self.svg_shape = None;
        result
    }

    /// 对应 `onKeyRelease`：若正在绘制，重复压入末点并触发一次 mouseMove。
    pub fn on_key_release(&mut self, shift_key: bool, mouse_point: Point) {
        self.shift_down = shift_key;
        if let Some(pts) = &mut self.drawn_pts {
            if let Some(last) = pts.last().copied() {
                pts.push(last);
            }
            self.mouse_move(mouse_point, shift_key);
        }
    }

    fn process_path(&mut self) -> Option<SVGShape> {
        self.add_points();
        self.smooth_points();
        self.delete_points();
        let len = self
            .new_element
            .as_ref()
            .and_then(|e| e.get_attribute("points"))
            .and_then(|v| match v {
                SvgValue::Points(p) => Some(p.len()),
                _ => None,
            })
            .unwrap_or(0);
        if len > 1 {
            if let Some(elem) = &mut self.new_element {
                elem.set_attribute("fill", "none");
            }
            let (ctx, shape_clone, elem_clone) = {
                let shape = self.svg_shape.as_mut()?;
                if let Some(elem) = &self.new_element {
                    shape.element = elem.clone();
                }
                let ctx = shape.from_lines_to_curves();
                shape.save_curves(&ctx);
                (ctx, shape.clone(), shape.element.clone())
            };
            self.new_element = Some(elem_clone);
            self.last_curves = Some(ctx);
            Some(shape_clone)
        } else {
            // contentLayer.removeChild(svgShape)
            self.discarded = true;
            None
        }
    }

    fn get_points(&self) -> Vec<Point> {
        self.new_element
            .as_ref()
            .and_then(|e| e.get_attribute("points"))
            .and_then(|v| match v {
                SvgValue::Points(p) => Some(
                    p.iter()
                        .map(|&(x, y)| Point::new(x, y))
                        .collect::<Vec<_>>(),
                ),
                _ => None,
            })
            .unwrap_or_default()
    }

    fn set_points(&mut self, pts: &[Point]) {
        if let Some(elem) = &mut self.new_element {
            elem.set_attribute(
                "points",
                SvgValue::Points(pts.iter().map(|p| (p.x, p.y)).collect()),
            );
        }
    }

    fn add_points(&mut self) {
        let mut count = 0;
        loop {
            let cont = self.fill_with_points();
            count += 1;
            if count > 10 {
                return;
            }
            if !cont {
                break;
            }
        }
    }

    fn fill_with_points(&mut self) -> bool {
        let pts = self.get_points();
        let len = pts.len();
        if len == 0 {
            return false;
        }
        let mut out = Vec::new();
        let mut i = 1usize;
        let mut changed = false;
        out.push(pts[0]);
        while i < len - 1 {
            let cur = pts[i];
            let next = pts[i + 1];
            let d = point_length(sub(next, cur));
            out.push(cur);
            if d > 5.0 {
                out.push(interpolate(cur, next, 0.5));
                changed = true;
            }
            i += 1;
        }
        out.push(pts[len - 1]);
        self.set_points(&out);
        changed
    }

    fn smooth_points(&mut self) {
        let pts = self.get_points();
        let len = pts.len();
        if len == 0 {
            return;
        }
        let radius = 2i32;
        let mut out = Vec::new();
        let last = len - 1;
        let mut i = 0usize;
        while i < last {
            let mut sx = 0.0;
            let mut sy = 0.0;
            let mut j = -radius;
            while j <= radius {
                let idx = (i as i32 + j).max(0) as usize;
                let idx = idx.min(last);
                sx += pts[idx].x;
                sy += pts[idx].y;
                j += 1;
            }
            let denom = (radius * 2 + 1) as f64;
            out.push(Point::new(sx / denom, sy / denom));
            i += 1;
        }
        out.push(pts[last]);
        self.set_points(&out);
    }

    fn delete_points(&mut self) {
        let pts = self.get_points();
        let len = pts.len();
        if len == 0 {
            return;
        }
        if len == 1 {
            self.set_points(&pts);
            return;
        }
        let mut out = Vec::new();
        out.push(pts[0]);
        let mut prev_idx = 0usize;
        let mut i = 1usize;
        while i < len - 1 {
            let prev = pts[prev_idx];
            let cur = pts[i];
            let next = pts[i + 1];
            let v1 = sub(prev, cur);
            let v2 = sub(next, cur);
            let l1 = point_length(v1);
            let l2 = point_length(v2);
            let mut prod = l1 * l2;
            if prod == 0.0 {
                prod = 0.01;
            }
            let cos = (v1.x * v2.x + v1.y * v2.y) / prod;
            if cos > -0.9 || l2 > 20.0 || l1 > 20.0 {
                out.push(pts[i]);
                prev_idx = i;
            }
            i += 1;
        }
        let prev_last = pts[len - 2];
        let last = pts[len - 1];
        if point_length(sub(prev_last, last)) < 3.0 {
            out.pop();
        }
        out.push(last);
        self.set_points(&out);
    }
}

fn sub(a: Point, b: Point) -> Point {
    Point::new(a.x - b.x, a.y - b.y)
}
fn point_length(p: Point) -> f64 {
    (p.x * p.x + p.y * p.y).sqrt()
}
fn interpolate(p1: Point, p2: Point, f: f64) -> Point {
    Point::new(p2.x * f + p1.x * (1.0 - f), p2.y * f + p1.y * (1.0 - f))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn props() -> ShapeProperties {
        let mut p = ShapeProperties::default();
        p.stroke_color = 0;
        p.stroke_width = 2.0;
        p
    }

    #[test]
    fn draw_freehand_smooths_and_saves_curves() {
        let mut tool = PathTool::new();
        tool.mouse_down(Point::new(0.0, 0.0), &props(), false);
        tool.mouse_move(Point::new(10.0, 0.0), false);
        tool.mouse_move(Point::new(10.0, 10.0), false);
        let shape = tool.mouse_up(Point::new(0.0, 10.0), false).unwrap();
        assert!(!tool.discarded);
        let el = shape.element;
        // 处理后填充归 none，且写入 d
        assert_eq!(el.get_string("fill", ""), "none");
        let d = el.get_string("d", "");
        assert!(d.starts_with('M'));
        assert!(d.contains(" Q"));
        assert!(tool.last_curves.is_some());
    }

    #[test]
    fn fill_smooth_delete_algorithms_match_quirks() {
        // fillWithPoints: 循环 i=1..len-2，两点(11,0) 不经循环直接返回 false；
        // 三点时第二段 11 > 5 -> 插入中点 16.5
        let mut tool = PathTool::new();
        tool.new_element = Some(SvgElement::new("path", ""));
        tool.set_points(&[Point::new(0.0, 0.0), Point::new(11.0, 0.0)]);
        assert!(!tool.fill_with_points());
        assert_eq!(tool.get_points().len(), 2);
        tool.set_points(&[
            Point::new(0.0, 0.0),
            Point::new(11.0, 0.0),
            Point::new(22.0, 0.0),
        ]);
        assert!(tool.fill_with_points());
        let pts = tool.get_points();
        assert_eq!(pts.len(), 4);
        assert!((pts[2].x - 16.5).abs() < 1e-9);
        // smoothPoints: 5 点均值（边缘 clamp）
        tool.set_points(&[
            Point::new(0.0, 0.0),
            Point::new(1.0, 0.0),
            Point::new(2.0, 0.0),
            Point::new(3.0, 0.0),
            Point::new(4.0, 0.0),
        ]);
        tool.smooth_points();
        let pts = tool.get_points();
        // i=0: clamp indices 0,0,0,1,2 -> (0+0+0+1+2)/5 = 0.6
        assert!((pts[0].x - 0.6).abs() < 1e-9);
        // 最后一点保持 4
        assert_eq!(pts[4].x, 4.0);
        // deletePoints: 折返点 cos < -0.9 且边长 <=20 被删；末点与前点距离<3 时去掉前一保留点
        tool.set_points(&[
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(0.0, 0.0), // 折返 -> 删除? prev=(0,0) cur=(10,0) next=(0,0): v1=(-10,0),v2=(-10,0) cos=1 -> 保留
            Point::new(0.0, 10.0),
        ]);
        tool.delete_points();
        let pts = tool.get_points();
        assert_eq!(pts.len(), 4);
        // 构造尖点：prev(0,0),cur(5,0.1),next(10,0) 反向? v1=(-5,-0.1),v2=(5,-0.1),cos~-0.999 -> 若边长<=20删除
        tool.set_points(&[
            Point::new(0.0, 0.0),
            Point::new(5.0, 0.1),
            Point::new(10.0, 0.0),
            Point::new(10.0, 0.5),
        ]);
        tool.delete_points();
        let pts = tool.get_points();
        // 尖点(5,0.1)被删；随后 (10,0) 被保留；末两点距离 0.5<3 -> out.pop()
        // 去掉刚保留的 (10,0)，最终剩首点与末点
        assert_eq!(pts.len(), 2);
        assert_eq!(pts[0], Point::new(0.0, 0.0));
        assert_eq!(pts[1], Point::new(10.0, 0.5));
    }

    #[test]
    fn shift_move_does_not_append_points_and_key_release_pushes_last() {
        let mut tool = PathTool::new();
        tool.mouse_down(Point::new(0.0, 0.0), &props(), false);
        tool.mouse_move(Point::new(5.0, 5.0), true);
        assert_eq!(tool.drawn_pts.as_ref().unwrap().len(), 1);
        tool.mouse_move(Point::new(5.0, 5.0), false);
        assert_eq!(tool.drawn_pts.as_ref().unwrap().len(), 2);
        // 按键释放：duplicate 末点 + mouseMove（shift=false 再追加 mouse_point）
        tool.on_key_release(false, Point::new(7.0, 7.0));
        let pts = tool.drawn_pts.as_ref().unwrap();
        assert_eq!(pts.len(), 4);
        assert_eq!(pts[2], Point::new(5.0, 5.0));
        assert_eq!(pts[3], Point::new(7.0, 7.0));
    }
}
