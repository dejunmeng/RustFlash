//! `caurina.transitions.properties.CurveModifiers`：贝塞尔曲线修改器。
//!
//! `_bezier` 修改器把补间标量 `t` 映射为三次贝塞尔曲线上的点：
//! 目标 `x`/`y` 按曲线位置推进。提供二次/三次贝塞尔求值与
//! [`BezierModifier`]（控制点链）。

pub type Point = (f64, f64);

pub fn quadratic_bezier(p0: Point, p1: Point, p2: Point, t: f64) -> Point {
    let u = 1.0 - t;
    (
        u * u * p0.0 + 2.0 * u * t * p1.0 + t * t * p2.0,
        u * u * p0.1 + 2.0 * u * t * p1.1 + t * t * p2.1,
    )
}

pub fn cubic_bezier(p0: Point, p1: Point, p2: Point, p3: Point, t: f64) -> Point {
    let u = 1.0 - t;
    (
        u * u * u * p0.0 + 3.0 * u * u * t * p1.0 + 3.0 * u * t * t * p2.0 + t * t * t * p3.0,
        u * u * u * p0.1 + 3.0 * u * u * t * p1.1 + 3.0 * u * t * t * p2.1 + t * t * t * p3.1,
    )
}

#[derive(Clone, Debug)]
pub struct BezierModifier {
    pub points: Vec<Point>,
}

impl BezierModifier {
    pub fn new(points: Vec<Point>) -> Self {
        Self { points }
    }
    /// 在曲线上取参数 `t`（0..=1）处的点；少于 2 点返回原点。
    pub fn position_at(&self, t: f64) -> Point {
        if self.points.len() < 2 {
            return (0.0, 0.0);
        }
        if t <= 0.0 {
            return self.points[0];
        }
        if t >= 1.0 {
            return *self.points.last().unwrap();
        }
        if self.points.len() == 2 {
            let (x0, y0) = self.points[0];
            let (x1, y1) = self.points[1];
            return (x0 + (x1 - x0) * t, y0 + (y1 - y0) * t);
        }
        if self.points.len() == 3 {
            return quadratic_bezier(self.points[0], self.points[1], self.points[2], t);
        }
        // 多控制点：分段三次贝塞尔，每段 4 个控制点且共享端点
        let segments = (self.points.len() - 1) / 3;
        let scaled = (t.clamp(0.0, 1.0) * segments as f64).clamp(0.0, segments as f64 - 1e-9);
        let seg = scaled.floor() as usize;
        let local = scaled - seg as f64;
        let base = seg * 3;
        cubic_bezier(
            self.points[base],
            self.points[base + 1],
            self.points[base + 2],
            self.points[base + 3],
            local,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bezier_endpoints_and_midpoint() {
        let m = BezierModifier::new(vec![(0.0, 0.0), (0.0, 100.0), (100.0, 100.0), (100.0, 0.0)]);
        assert_eq!(m.position_at(0.0), (0.0, 0.0));
        assert_eq!(m.position_at(1.0), (100.0, 0.0));
        assert_eq!(m.position_at(0.5), (50.0, 75.0));
        assert_eq!(
            quadratic_bezier((0.0, 0.0), (0.0, 10.0), (10.0, 0.0), 0.5),
            (2.5, 5.0)
        );
    }
}