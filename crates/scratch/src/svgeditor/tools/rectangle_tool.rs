//! `RectangleTool.as`：拖拽绘制矩形（Shift 约束为正方形）。

use crate::flash::Point;
use crate::svgutils::{ShapeProperties, SvgElement};
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::objs::SVGShape;

#[derive(Clone, Debug, Default)]
pub struct RectangleTool {
    pub selection_origin: Option<Point>,
    pub new_element: Option<SvgElement>,
    pub new_object: Option<SVGShape>,
    pub is_quick: bool,
}

impl RectangleTool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mouse_down(&mut self, point: Point, props: &ShapeProperties) {
        self.selection_origin = Some(point);
        let mut elem = SvgElement::new("rect", "");
        elem.apply_shape_props(props, false);
        let shape = SVGShape::new(elem.clone());
        self.new_element = Some(elem);
        self.new_object = Some(shape);
    }

    /// 对应 `mouseMove(point)`；`shift_key` 时把 dx/dy 都设为较大值并把顶点
    /// 移到原点另一侧（保留原版用 `selectionOrigin - point` 的方向判定）。
    pub fn mouse_move(&mut self, mut point: Point, shift_key: bool) {
        let Some(origin) = self.selection_origin else {
            return;
        };
        let delta = Point::new(origin.x - point.x, origin.y - point.y);
        let mut dx = delta.x.abs();
        let mut dy = delta.y.abs();
        if shift_key {
            let m = dx.max(dy);
            dy = dx.max(dy);
            dx = m;
            point.x = origin.x + if delta.x < 0.0 { dx } else { -dx };
            point.y = origin.y + if delta.y < 0.0 { dy } else { -dy };
        }
        if let Some(elem) = &mut self.new_element {
            elem.set_attribute("x", point.x.min(origin.x));
            elem.set_attribute("y", point.y.min(origin.y));
            elem.set_attribute("width", dx);
            elem.set_attribute("height", dy);
        }
        if let Some(shape) = &mut self.new_object {
            shape.element = self.new_element.clone().unwrap();
            shape.redraw();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rect_draw_and_shift_square() {
        let mut tool = RectangleTool::new();
        let props = ShapeProperties::default();
        tool.mouse_down(Point::new(20.0, 30.0), &props);
        tool.mouse_move(Point::new(5.0, 10.0), false);
        let el = tool.new_element.as_ref().unwrap();
        assert_eq!(el.get_number("x", 0.0), 5.0);
        assert_eq!(el.get_number("y", 0.0), 10.0);
        assert_eq!(el.get_number("width", 0.0), 15.0);
        assert_eq!(el.get_number("height", 0.0), 20.0);
        // shift: delta=origin-point=(15,20) both positive -> 取 max=20，顶点变为 (0,10)
        tool.mouse_move(Point::new(5.0, 10.0), true);
        let el = tool.new_element.as_ref().unwrap();
        assert_eq!(el.get_number("width", 0.0), 20.0);
        assert_eq!(el.get_number("height", 0.0), 20.0);
        assert_eq!(el.get_number("x", 0.0), 0.0);
        assert_eq!(el.get_number("y", 0.0), 10.0);
        // 反向拖动（point 在 origin 右下方）
        tool.mouse_down(Point::new(10.0, 10.0), &props);
        tool.mouse_move(Point::new(20.0, 15.0), false);
        let el = tool.new_element.as_ref().unwrap();
        assert_eq!(el.get_number("x", 0.0), 10.0);
        assert_eq!(el.get_number("y", 0.0), 10.0);
        assert_eq!(el.get_number("width", 0.0), 10.0);
        assert_eq!(el.get_number("height", 0.0), 5.0);
    }
}
