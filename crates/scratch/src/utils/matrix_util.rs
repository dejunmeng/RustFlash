//! `mx.utils.MatrixUtil`（依赖垫片，原文件夹未包含，但 `BitmapAsset` 通过
//! `ApplicationDomain` 查找并调用它的 `transformSize`）。
//!
//! Flex 运行时中 `BitmapAsset.width/height` 在启用高级布局特性后依赖
//! `MatrixUtil.transformSize(layoutWidth, _height, transform.matrix)` 计算
//! 变换后的宽高，这里实现其等价语义：把局部矩形 `(0, 0, width, height)` 的
//! 四个角点用矩阵变换后取轴对齐包围盒尺寸（返回值与平移无关）。

use crate::flash::{Matrix, Point};

pub struct MatrixUtil;

impl MatrixUtil {
    /// AS3 `MatrixUtil.transformSize(width:Number, height:Number, m:Matrix):Point`。
    ///
    /// 单位矩阵直接返回 `(width, height)`（与 Flex 实现一致的快路径）。
    /// 其余情况返回变换后包围盒的宽高；`width`/`height` 为 0 时对应分量为 0。
    pub fn transform_size(width: f64, height: f64, m: &Matrix) -> Point {
        if m.a == 1.0 && m.b == 0.0 && m.c == 0.0 && m.d == 1.0 {
            return Point::new(width, height);
        }
        let corners = [
            Point::new(0.0, 0.0),
            Point::new(width, 0.0),
            Point::new(width, height),
            Point::new(0.0, height),
        ];
        let mut min_x = f64::INFINITY;
        let mut min_y = f64::INFINITY;
        let mut max_x = f64::NEG_INFINITY;
        let mut max_y = f64::NEG_INFINITY;
        for c in corners {
            let p = m.transform_point(c);
            min_x = min_x.min(p.x);
            min_y = min_y.min(p.y);
            max_x = max_x.max(p.x);
            max_y = max_y.max(p.y);
        }
        Point::new(max_x - min_x, max_y - min_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::Matrix;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "expected {b}, got {a}");
    }

    #[test]
    fn identity_fast_path() {
        let p = MatrixUtil::transform_size(10.0, 20.0, &Matrix::identity());
        assert_eq!(p, Point::new(10.0, 20.0));
    }

    #[test]
    fn translation_does_not_change_size() {
        let mut m = Matrix::identity();
        m.translate(100.0, -50.0);
        let p = MatrixUtil::transform_size(10.0, 20.0, &m);
        approx(p.x, 10.0);
        approx(p.y, 20.0);
    }

    #[test]
    fn scale_and_rotation_bbox() {
        let mut m = Matrix::identity();
        m.scale(2.0, 3.0);
        let p = MatrixUtil::transform_size(10.0, 10.0, &m);
        approx(p.x, 20.0);
        approx(p.y, 30.0);

        let mut r = Matrix::identity();
        r.rotate(std::f64::consts::FRAC_PI_4);
        let p = MatrixUtil::transform_size(10.0, 10.0, &r);
        let expected = 10.0 * std::f64::consts::SQRT_2;
        approx(p.x, expected);
        approx(p.y, expected);
    }

    #[test]
    fn mirrored_matrix_size_is_positive() {
        let mut m = Matrix::identity();
        m.scale(-2.0, 3.0);
        let p = MatrixUtil::transform_size(10.0, 5.0, &m);
        approx(p.x, 20.0);
        approx(p.y, 15.0);
    }

    #[test]
    fn zero_dimensions() {
        let mut m = Matrix::identity();
        m.scale(2.0, 2.0);
        let p = MatrixUtil::transform_size(0.0, 4.0, &m);
        approx(p.x, 0.0);
        approx(p.y, 8.0);
    }
}
