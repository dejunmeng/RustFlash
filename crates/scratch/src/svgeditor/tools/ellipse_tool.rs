//! `EllipseTool.as`：拖拽绘制椭圆（Shift 约束为正圆）。

use crate::flash::Point;
use crate::svgutils::{ShapeProperties, SvgElement};
use crate::svgeditor::objs::SvgEditable;
use crate::svgeditor::objs::SVGShape;

#[derive(Clone, Debug, Default)]
pub struct EllipseTool {
    pub selection_origin: Option<Point>,
    pub new_element: Option<SvgElement>,
    pub new_object: Option<SVGShape>,
    pub is_quick: bool,
}

impl EllipseTool {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn mouse_down(&mut self, point: Point, props: &ShapeProperties) {
        self.selection_origin = Some(point);
        let mut elem = SvgElement::new("ellipse", "");
        elem.set_attribute("cx", point.x);
        elem.set_attribute("cy", point.y);
        elem.apply_shape_props(props, false);
        let shape = SVGShape::new(elem.clone());
        self.new_element = Some(elem);
        self.new_object = Some(shape);
    }

    pub fn mouse_move(&mut self, point: Point, shift_key: bool) {
        let Some(origin) = self.selection_origin else {
            return;
        };
        let delta = Point::new(origin.x - point.x, origin.y - point.y);
        let mut rx = delta.x.abs();
        let mut ry = delta.y.abs();
        if shift_key {
            let m = rx.max(ry);
            // 原版把 _loc_4/_loc_3 都设为 max（注意这里按赋值顺序最终均为 max）
            ry = rx.max(ry);
            rx = m;
        }
        if let Some(elem) = &mut self.new_element {
            elem.set_attribute("rx", rx);
            elem.set_attribute("ry", ry);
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
    fn ellipse_center_radii_and_shift() {
        let mut tool = EllipseTool::new();
        let props = ShapeProperties::default();
        tool.mouse_down(Point::new(50.0, 60.0), &props);
        let el = tool.new_element.as_ref().unwrap();
        assert_eq!(el.get_number("cx", 0.0), 50.0);
        assert_eq!(el.get_number("cy", 0.0), 60.0);
        tool.mouse_move(Point::new(40.0, 50.0), false);
        let el = tool.new_element.as_ref().unwrap();
        assert_eq!(el.get_number("rx", 0.0), 10.0);
        assert_eq!(el.get_number("ry", 0.0), 10.0);
        tool.mouse_move(Point::new(30.0, 55.0), true);
        let el = tool.new_element.as_ref().unwrap();
        // dx=20 dy=5 -> 均变为 20
        assert_eq!(el.get_number("rx", 0.0), 20.0);
        assert_eq!(el.get_number("ry", 0.0), 20.0);
    }
}
