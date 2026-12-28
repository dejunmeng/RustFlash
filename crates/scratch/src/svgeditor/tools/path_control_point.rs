//! `PathControlPoint.as`：路径编辑模式下可拖拽/点击删除的控制点手柄。
//!
//! 无 Flash 事件，仅保留几何、选中高亮与 `was_moved` 状态及绘制参数常量。

use crate::flash::Point;

pub const H_FILL: u32 = 13421772;
pub const FILL: u32 = 16777215;
pub const STROKE: u32 = 2663898;
pub const H_OPACITY: f64 = 1.0;
pub const OPACITY: f64 = 0.6;
pub const RADIUS: f64 = 5.0;

#[derive(Clone, Debug)]
pub struct PathControlPoint {
    pub index: u32,
    pub x: f64,
    pub y: f64,
    pub was_moved: bool,
    pub highlighted: bool,
    pub fill_color: u32,
    pub stroke_color: u32,
    pub opacity: f64,
    pub radius: f64,
}

impl PathControlPoint {
    pub fn new(index: u32) -> Self {
        let mut p = Self {
            index,
            x: 0.0,
            y: 0.0,
            was_moved: false,
            highlighted: false,
            fill_color: FILL,
            stroke_color: STROKE,
            opacity: OPACITY,
            radius: RADIUS,
        };
        p.render(false);
        p
    }

    /// 对应 `render(highlight)`。
    pub fn render(&mut self, highlight: bool) {
        self.highlighted = highlight;
        self.fill_color = if highlight { H_FILL } else { FILL };
        self.opacity = if highlight { H_OPACITY } else { OPACITY };
        self.stroke_color = STROKE;
        self.radius = RADIUS;
    }

    pub fn toggle_highlight(&mut self, over: bool) {
        self.render(over);
    }

    pub fn toggle_highlight_event(&mut self, is_mouse_over: bool) {
        self.render(is_mouse_over);
    }

    /// 鼠标按下：清零 `was_moved` 并开始拖拽。
    pub fn mouse_down(&mut self) {
        self.was_moved = false;
    }

    /// 拖拽移动：记录 `was_moved = true`。
    pub fn mouse_move(&mut self, point: Point) {
        self.x = point.x;
        self.y = point.y;
        self.was_moved = true;
    }

    pub fn position(&self) -> Point {
        Point::new(self.x, self.y)
    }

    /// 对应 `hitTestPoint` 的圆形命中测试（半径取 5）。
    pub fn hit_test(&self, point: Point) -> bool {
        let dx = point.x - self.x;
        let dy = point.y - self.y;
        dx * dx + dy * dy <= self.radius * self.radius
    }

    /// 鼠标松开：若期间未移动则返回 `true`（调用方应删除该点）。
    pub fn mouse_up_wants_remove(&self) -> bool {
        !self.was_moved
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn control_point_highlight_and_click_without_move() {
        let mut p = PathControlPoint::new(2);
        assert_eq!(p.index, 2);
        assert_eq!(p.fill_color, FILL);
        assert!((p.opacity - OPACITY).abs() < 1e-9);
        p.toggle_highlight(true);
        assert_eq!(p.fill_color, H_FILL);
        assert_eq!(p.opacity, H_OPACITY);
        p.x = 10.0;
        p.y = 5.0;
        assert!(p.hit_test(Point::new(12.0, 7.0)));
        assert!(!p.hit_test(Point::new(20.0, 5.0)));
        p.mouse_down();
        assert!(p.mouse_up_wants_remove());
        p.mouse_move(Point::new(1.0, 2.0));
        assert!(!p.mouse_up_wants_remove());
        assert_eq!(p.position(), Point::new(1.0, 2.0));
    }
}
