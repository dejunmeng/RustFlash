//! `PathEditTool.as`：路径节点编辑工具（移动/添加/删除控制点）。
//!
//! 原版通过把路径画到 `BitmapData` 上做像素命中测试（线宽 `stroke-width + 2`）；
//! Rust 侧用点到折线/二次贝塞尔曲线的几何距离近似同一命中阈值，并把鼠标坐标
//! 统一视为对象局部坐标（原版为舞台坐标经 `globalToLocal` 转换）。

use crate::flash::Point;
use crate::svgutils::{SvgElement, SvgValue};
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::objs::{PathDrawContext, SVGShape};
use super::path_control_point::PathControlPoint;

const EPS: f64 = 1e-9;

#[derive(Clone, Debug, Default)]
pub struct PathEditTool {
    pub path_elem: Option<SvgElement>,
    pub points: Option<Vec<Point>>,
    pub control_points: Vec<PathControlPoint>,
    pub path_ctx: Option<PathDrawContext>,
    pub moving_index: i32,
    pub moving_closure: bool,
    pub object: Option<SVGShape>,
    pub edit_tags: Option<Vec<String>>,
    pub changes: usize,
    pub discarded: bool,
    pub stroke_width_hint: Option<f64>,
}

impl PathEditTool {
    pub fn new() -> Self {
        Self {
            path_elem: None,
            points: None,
            control_points: Vec::new(),
            path_ctx: None,
            moving_index: -1,
            moving_closure: false,
            object: None,
            edit_tags: Some(vec![
                "path".to_string(),
                "rect".to_string(),
                "ellipse".to_string(),
                "circle".to_string(),
            ]),
            changes: 0,
            discarded: false,
            stroke_width_hint: None,
        }
    }

    pub fn take_changes(&mut self) -> usize {
        let n = self.changes;
        self.changes = 0;
        n
    }

    pub fn reset(&mut self) {
        self.path_elem = None;
        self.points = None;
        self.path_ctx = None;
        self.control_points.clear();
        self.moving_index = -1;
        self.moving_closure = false;
        self.discarded = false;
    }

    pub fn get_object(&self) -> Option<&SVGShape> {
        self.object.as_ref()
    }

    /// 对应切换 `object` 的 `edit(param1)`：先保存旧对象的曲线，再初始化新对象。
    pub fn edit_object(&mut self, new_object: Option<SVGShape>) {
        if let Some(mut old) = self.object.take() {
            if let Some(ctx) = &self.path_ctx {
                old.save_curves(ctx);
            }
            self.discarded = false;
            self.reset();
            // 保留旧对象更新结果？这里丢弃引用（调用方通过 get_object 保存）
        }
        let Some(mut shape) = new_object else {
            return;
        };
        let tag = shape.element.tag.clone();
        let allowed = match &self.edit_tags {
            Some(tags) => tags.iter().any(|t| t == &tag),
            None => true,
        };
        if !allowed {
            return;
        }
        if shape.element.tag != "path" {
            shape.element.convert_to_path();
            shape.redraw();
        }
        let mut a = shape.element.clone();
        // 确保 points 存在
        let has_points = matches!(a.get_attribute("points"), Some(SvgValue::Points(_)));
        if !has_points {
            a.save_points_from_path();
        }
        let pts = match a.get_attribute("points") {
            Some(SvgValue::Points(p)) => p.iter().map(|&(x, y)| Point::new(x, y)).collect(),
            _ => Vec::new(),
        };
        shape.element = a.clone();
        self.path_elem = Some(a);
        self.points = Some(pts);
        self.path_ctx = None;
        self.object = Some(shape);
        self.show_path_points();
    }

    /// 对应 `showPathPoints()`：按当前 points 重建控制点列表。
    pub fn show_path_points(&mut self) {
        self.control_points.clear();
        let Some(pts) = &self.points else {
            return;
        };
        for (i, p) in pts.iter().enumerate() {
            let mut cp = PathControlPoint::new(i as u32);
            cp.x = p.x;
            cp.y = p.y;
            self.control_points.push(cp);
        }
    }

    fn stroke_width(&self) -> f64 {
        if let Some(w) = self.stroke_width_hint {
            return w;
        }
        self.path_elem
            .as_ref()
            .map(|e| e.get_number("stroke-width", 1.0))
            .unwrap_or(1.0)
    }

    fn hit_tolerance(&self) -> f64 {
        // lineStyle(stroke-width + 2) 的线宽一半；额外 0.5 近似抗锯齿阈值
        (self.stroke_width() + 2.0) / 2.0 + 0.5
    }

    fn sync_points_to_elem(&mut self) {
        let Some(pts) = &self.points else {
            return;
        };
        let val = SvgValue::Points(pts.iter().map(|p| (p.x, p.y)).collect());
        if let Some(el) = &mut self.path_elem {
            el.set_attribute("points", val);
        }
        if let Some(obj) = &mut self.object {
            obj.element.set_attribute(
                "points",
                SvgValue::Points(pts.iter().map(|p| (p.x, p.y)).collect()),
            );
        }
    }

    /// 对应 `redrawObj(silent = false)`。
    pub fn redraw_obj(&mut self, silent: bool) {
        let Some(pts) = self.points.clone() else {
            return;
        };
        self.sync_points_to_elem();
        let d = self
            .path_elem
            .as_ref()
            .map(|e| e.get_string("d", ""))
            .unwrap_or_default();
        let is_line = !d.contains(" L");
        if is_line {
            // 曲线模式：fromLinesToCurves + saveCurves
            let mut shape = match self.object.clone() {
                Some(s) => s,
                None => SVGShape::new(self.path_elem.clone().unwrap_or_else(|| SvgElement::new("path", ""))),
            };
            if let Some(el) = &self.path_elem {
                shape.element = el.clone();
            }
            let ctx = shape.from_lines_to_curves();
            shape.save_curves(&ctx);
            if let Some(el) = &mut self.path_elem {
                el.set_attribute(
                    "d",
                    shape.element.get_string("d", ""),
                );
            }
            self.path_ctx = Some(ctx);
            self.object = Some(shape);
            if let Some(obj) = &mut self.object {
                obj.redraw();
            }
        } else {
            // 直线模式：M p0 L p1 L ...
            if let Some(&first) = pts.first() {
                let mut s = format!("M{},{}", first.x, first.y);
                for p in pts.iter().skip(1) {
                    s.push_str(&format!(" L{},{}", p.x, p.y));
                }
                if let Some(el) = &mut self.path_elem {
                    el.set_path(&s);
                }
                if let Some(obj) = &mut self.object {
                    obj.element = self.path_elem.clone().unwrap();
                    obj.redraw();
                }
            }
        }
        if !silent {
            self.changes += 1;
        }
    }

    /// 对应 `movePoint(index, point, finished = false)`。
    /// 坐标使用对象局部坐标空间；`closure_hit` 可选地覆盖自动闭合命中测试。
    pub fn move_point(
        &mut self,
        index: usize,
        point: Point,
        finished: bool,
        closure_hit: Option<bool>,
    ) {
        let Some(pts) = &mut self.points else {
            return;
        };
        if pts.is_empty() {
            return;
        }
        let len = pts.len();
        if index >= len {
            return;
        }
        if index as i32 != self.moving_index {
            self.moving_index = index as i32;
            self.moving_closure = false;
            if index == 0 || index == len - 1 {
                let other = if index == 0 { len - 1 } else { 0 };
                let hit = closure_hit.unwrap_or_else(|| {
                    let dx = point.x - pts[other].x;
                    let dy = point.y - pts[other].y;
                    (dx * dx + dy * dy).sqrt() <= 5.0
                });
                if hit {
                    self.moving_closure = true;
                }
            }
        }
        pts[index] = point;
        if index == 0 || index == len - 1 {
            let other = if index == 0 { len - 1 } else { 0 };
            if self.moving_closure {
                pts[other] = point;
                if let Some(cp) = self.control_points.get_mut(other) {
                    cp.x = point.x;
                    cp.y = point.y;
                }
            }
        }
        if let Some(cp) = self.control_points.get_mut(index) {
            cp.x = point.x;
            cp.y = point.y;
            cp.was_moved = true;
        }
        self.redraw_obj(!finished);
    }

    /// 对应 `removePoint(index)`。
    pub fn remove_point(&mut self, index: usize) {
        let Some(pts) = &mut self.points else {
            return;
        };
        if index >= pts.len() {
            return;
        }
        pts.remove(index);
        if index < self.control_points.len() {
            self.control_points.remove(index);
        }
        for (i, cp) in self.control_points.iter_mut().enumerate() {
            cp.index = i as u32;
        }
        self.redraw_obj(false);
        self.moving_index = -1;
    }

    /// 对应 `addPoint(index, point)`。
    pub fn add_point(&mut self, index: usize, point: Point) {
        let Some(pts) = &mut self.points else {
            return;
        };
        if index > pts.len() {
            return;
        }
        pts.insert(index, point);
        let mut cp = PathControlPoint::new(index as u32);
        cp.x = point.x;
        cp.y = point.y;
        if index <= self.control_points.len() {
            self.control_points.insert(index, cp);
        } else {
            self.control_points.push(cp);
        }
        for (i, cp) in self.control_points.iter_mut().enumerate() {
            cp.index = i as u32;
        }
        self.sync_points_to_elem();
        self.redraw_obj(false);
        self.moving_index = -1;
    }

    /// 对应 `edit(param2)` 在已有 object 时插入节点；返回是否新增。
    pub fn edit_at_point(&mut self, point: Point) -> bool {
        let Some(pts) = &self.points else {
            return false;
        };
        let d = self
            .path_elem
            .as_ref()
            .map(|e| e.get_string("d", ""))
            .unwrap_or_default();
        let idx = if !d.contains(" L") {
            self.hit_place_bezier(point)
        } else {
            self.hit_place_line(point)
        };
        if idx < 0 || idx as usize > pts.len() {
            return false;
        }
        self.add_point(idx as usize, point);
        true
    }

    /// 对应 `hitPlaceBezier`：返回命中的段索引（1..len-2）或 -1。
    pub fn hit_place_bezier(&self, point: Point) -> i32 {
        let Some(pts) = &self.points else {
            return -1;
        };
        if pts.len() < 3 {
            return self.hit_place_line(point);
        }
        let tol = self.hit_tolerance();
        let last = pts.len() - 1;
        for i in 1..last {
            let mut ctx = PathDrawContext::new();
            SVGShape::draw_segment(pts[i - 1], pts[i], pts[i + 1], &mut ctx);
            let mut cur = pts[i - 1];
            for curve in &ctx.curves {
                if point_near_quadratic(point, cur, curve.c, curve.p, tol) {
                    return i as i32;
                }
                cur = curve.p;
            }
        }
        -1
    }

    /// 对应 `hitPlaceLine`：返回命中折线段索引或关闭段索引。
    pub fn hit_place_line(&self, point: Point) -> i32 {
        let Some(pts) = &self.points else {
            return -1;
        };
        let len = pts.len();
        if len < 2 {
            return -1;
        }
        let tol = self.hit_tolerance();
        let last = len - 1;
        let mut cur = pts[0];
        let mut i = 1usize;
        while i < last {
            if point_near_segment(point, cur, pts[i], tol) {
                return i as i32;
            }
            cur = pts[i];
            i += 1;
        }
        // 原版循环结束后 lineTo(points[0])：从上一条线终点连回起点，命中返回 last
        if point_near_segment(point, cur, pts[0], tol) {
            return last as i32;
        }
        -1
    }

    /// 获取当前 points 副本。
    pub fn points_vec(&self) -> Vec<Point> {
        self.points.clone().unwrap_or_default()
    }

    /// 返回最终对象（带最新 element）。
    pub fn finalize(mut self) -> Option<SVGShape> {
        let obj = self.object.take()?;
        let mut out = obj;
        if let Some(el) = &self.path_elem {
            out.element = el.clone();
        }
        Some(out)
    }
}

fn point_near_segment(p: Point, a: Point, b: Point, tol: f64) -> bool {
    let abx = b.x - a.x;
    let aby = b.y - a.y;
    let denom = abx * abx + aby * aby;
    if denom < EPS {
        return ((p.x - a.x).powi(2) + (p.y - a.y).powi(2)).sqrt() <= tol;
    }
    let t = (((p.x - a.x) * abx + (p.y - a.y) * aby) / denom).clamp(0.0, 1.0);
    let cx = a.x + t * abx;
    let cy = a.y + t * aby;
    ((p.x - cx).powi(2) + (p.y - cy).powi(2)).sqrt() <= tol
}

fn point_near_quadratic(p: Point, a: Point, c: Point, b: Point, tol: f64) -> bool {
    // 采样 24 段近似到二次贝塞尔的距离
    let steps = 24;
    let mut prev = a;
    for i in 1..=steps {
        let t = i as f64 / steps as f64;
        let mt = 1.0 - t;
        let q = Point::new(
            mt * mt * a.x + 2.0 * mt * t * c.x + t * t * b.x,
            mt * mt * a.y + 2.0 * mt * t * c.y + t * t * b.y,
        );
        if point_near_segment(p, prev, q, tol) {
            return true;
        }
        prev = q;
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::svgutils::ShapeProperties;

    fn make_rect_shape() -> SVGShape {
        let mut p = ShapeProperties::default();
        p.stroke_width = 2.0;
        let mut el = SvgElement::new("rect", "");
        el.set_attribute("x", 0.0);
        el.set_attribute("y", 0.0);
        el.set_attribute("width", 20.0);
        el.set_attribute("height", 10.0);
        el.apply_shape_props(&p, false);
        SVGShape::new(el)
    }

    #[test]
    fn edit_rect_converts_to_path_and_manages_points() {
        let mut tool = PathEditTool::new();
        tool.edit_object(Some(make_rect_shape()));
        let el = tool.path_elem.as_ref().unwrap();
        assert_eq!(el.tag, "path");
        assert!(!el.path.is_empty());
        let pts = tool.points.as_ref().unwrap();
        // rect 转 path 后 savePointsFromPath 应给出 5 个点（M+4L，多边形首点重复）
        assert!(pts.len() >= 4);
        assert_eq!(tool.control_points.len(), pts.len());
        // 添加点
        let before = pts.len();
        tool.add_point(1, Point::new(10.0, 0.0));
        assert_eq!(tool.points.as_ref().unwrap().len(), before + 1);
        assert_eq!(tool.control_points[1].position(), Point::new(10.0, 0.0));
        // 移动点并静默/非静默事件
        tool.take_changes();
        // movePoint 非 finished(false) 时 redrawObj(true) 静默，不派发 CHANGE
        tool.move_point(1, Point::new(10.0, 1.0), false, None);
        assert_eq!(tool.take_changes(), 0);
        tool.move_point(1, Point::new(10.0, 2.0), true, None);
        assert_eq!(tool.points.as_ref().unwrap()[1], Point::new(10.0, 2.0));
        assert_eq!(tool.take_changes(), 1);
        // 删除点
        let n = tool.points.as_ref().unwrap().len();
        tool.remove_point(1);
        assert_eq!(tool.points.as_ref().unwrap().len(), n - 1);
        // 控制点 index 重排
        for (i, cp) in tool.control_points.iter().enumerate() {
            assert_eq!(cp.index as usize, i);
        }
    }

    #[test]
    fn closing_drag_moves_both_endpoints() {
        let mut tool = PathEditTool::new();
        let mut el = SvgElement::new("path", "");
        el.set_attribute(
            "points",
            SvgValue::Points(vec![
                (0.0, 0.0),
                (10.0, 0.0),
                (10.0, 10.0),
                (0.0, 10.0),
                (0.0, 0.0),
            ]),
        );
        el.set_attribute("d", "M0,0 L10,0 L10,10 L0,10 L0,0");
        el.set_path("M0,0 L10,0 L10,10 L0,10 L0,0");
        el.set_attribute("points", SvgValue::Points(vec![
            (0.0, 0.0),
            (10.0, 0.0),
            (10.0, 10.0),
            (0.0, 10.0),
            (0.0, 0.0),
        ]));
        tool.edit_object(Some(SVGShape::new(el)));
        // 拖动第一个点并命中闭合（显式 closure_hit=true）
        tool.move_point(0, Point::new(1.0, 1.0), false, Some(true));
        let pts = tool.points.as_ref().unwrap();
        assert_eq!(pts[0], Point::new(1.0, 1.0));
        assert_eq!(pts[4], Point::new(1.0, 1.0));
        // 再移到同索引时 moving_closure 保持
        tool.move_point(0, Point::new(2.0, 2.0), false, None);
        assert_eq!(tool.points.as_ref().unwrap()[4], Point::new(2.0, 2.0));
    }

    #[test]
    fn hit_test_line_and_bezier() {
        let mut tool = PathEditTool::new();
        let mut el = SvgElement::new("path", "");
        el.apply_shape_props(&ShapeProperties::default(), false);
        el.set_attribute("stroke-width", 2.0);
        el.set_path("M0,0 L10,0 L10,10");
        el.set_attribute(
            "points",
            SvgValue::Points(vec![(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)]),
        );
        tool.edit_object(Some(SVGShape::new(el)));
        // 命中第 1 段 p0->p1 附近
        assert_eq!(tool.hit_place_line(Point::new(5.0, 1.0)), 1);
        // 循环只画到 i<last(2)：i=1 一段，然后关闭段 p1->p0 -> 返回 last=2
        assert_eq!(tool.hit_place_line(Point::new(5.0, -1.0)), 1);
        // 点击 p2 附近不在绘制线段内
        assert_eq!(tool.hit_place_line(Point::new(10.0, 10.0)), -1);
        // 曲线命中
        let mut pts = vec![
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            Point::new(10.0, 10.0),
        ];
        tool.points = Some(pts.clone());
        assert!(tool.hit_place_bezier(Point::new(7.0, 1.0)) >= 0);
        // 编辑插入节点
        let hit = Point::new(5.0, 1.0);
        assert!(tool.edit_at_point(hit));
        pts = tool.points.clone().unwrap();
        assert_eq!(pts.len(), 4);
    }
}
