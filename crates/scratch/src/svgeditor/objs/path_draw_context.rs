//! `PathDrawContext.as`：由线段点列推导二次贝塞尔控制点的累积上下文。
//!
//! AS3 的 `curves` 每项是 `{p: Point, c: Point}` 的无类型对象；这里用
//! [`BezierCurve`] 表示（`c` 控制点，`p` 段终点）。

use crate::flash::Point;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BezierCurve {
    pub c: Point,
    pub p: Point,
}

#[derive(Clone, Debug, Default)]
pub struct PathDrawContext {
    pub curves: Vec<BezierCurve>,
    pub a_curve: bool,
    pub last_cxy: Option<Point>,
}

impl PathDrawContext {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn acurve(&self) -> bool {
        self.a_curve
    }

    pub fn set_acurve(&mut self, v: bool) {
        self.a_curve = v;
    }

    pub fn lastcxy(&self) -> Option<Point> {
        self.last_cxy
    }

    pub fn set_lastcxy(&mut self, p: Point) {
        self.last_cxy = Some(p);
    }
}
