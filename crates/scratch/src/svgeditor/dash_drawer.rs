//! `DashDrawer.as`：选框/路径编辑虚线绘制。
//!
//! 原版把 `Sprite` 光栅化成 `BitmapData` 并用 `beginBitmapFill` 画四条边。
//! 无 Graphics 运行时，这里用 [`DashFill`] 记录每次位图填充的位图、矩阵与
//! 多边形顶点，宿主可直接消费这些记录渲染。

use crate::flash::{BitmapData, Matrix, Point, Rectangle};
use std::cell::RefCell;
use std::collections::HashMap;

thread_local! {
    static LINE_BITMAPS: RefCell<HashMap<(i32, i32), BitmapData>> = RefCell::new(HashMap::new());
}

/// 单次虚线位图填充记录（对应 `beginBitmapFill` + 多边形路径）。
#[derive(Clone, Debug)]
pub struct DashFill {
    pub bitmap: BitmapData,
    pub matrix: Matrix,
    pub points: Vec<Point>,
}

pub struct DashDrawer;

impl DashDrawer {
    /// 对应 `getDashBitmap(param1, param2)`：按 `"len color"` 缓存。
    /// 原版反编译先调用一次 `generateDashBitmap` 再缓存另一次调用结果；
    /// 两者确定性相同，这里只生成一次。
    pub fn get_dash_bitmap(length: i32, color: i32) -> BitmapData {
        let key = (length, color);
        if let Some(b) = LINE_BITMAPS.with(|m| m.borrow().get(&key).cloned()) {
            return b;
        }
        let bmp = Self::generate_dash_bitmap(length, color);
        LINE_BITMAPS.with(|m| {
            m.borrow_mut().insert(key, bmp.clone());
        });
        bmp
    }

    /// 对应 `generateDashBitmap`：宽 `length*2`、高 1 的位图，从 `(0,0)` 到
    /// `(length,0)` 画 2px 宽线段；这里将前 `length` 列填为不透明颜色。
    pub fn generate_dash_bitmap(length: i32, color: i32) -> BitmapData {
        let w = (length * 2).max(0) as u32;
        let mut bmp = BitmapData::new(w, 1);
        let argb = 0xFF00_0000 | (color as u32 & 0x00FF_FFFF);
        for x in 0..(length.max(0) as u32).min(w) {
            bmp.pixels[x as usize] = argb;
        }
        bmp
    }

    /// 对应 `drawBox(graphics, rect, length, color)`。
    ///
    /// 注意原版反编译的怪癖：`var _loc_6 = new Matrix(); new Matrix().rotate(...)`
    /// 旋转的是临时矩阵，`_loc_6` 实际保持单位矩阵，因此左右两边也用单位矩阵
    /// 填充（这里保留该行为）。
    pub fn draw_box(rect: &Rectangle, length: i32, color: i32) -> Vec<DashFill> {
        let bmp = Self::get_dash_bitmap(length, color);
        let identity = Matrix::identity();
        let mut out = Vec::with_capacity(4);
        // 上边
        out.push(DashFill {
            bitmap: bmp.clone(),
            matrix: identity,
            points: vec![
                Point::new(rect.x, rect.y),
                Point::new(rect.right(), rect.y),
                Point::new(rect.right(), rect.y + 1.0),
                Point::new(rect.x, rect.y + 1.0),
            ],
        });
        // 下边
        out.push(DashFill {
            bitmap: bmp.clone(),
            matrix: identity,
            points: vec![
                Point::new(rect.x, rect.bottom()),
                Point::new(rect.right(), rect.bottom()),
                Point::new(rect.right(), rect.bottom() + 1.0),
                Point::new(rect.x, rect.bottom() + 1.0),
            ],
        });
        // 左边（原版旋转矩阵未生效 -> 单位矩阵）
        out.push(DashFill {
            bitmap: bmp.clone(),
            matrix: identity,
            points: vec![
                Point::new(rect.x, rect.y),
                Point::new(rect.x + 1.0, rect.y),
                Point::new(rect.x + 1.0, rect.bottom()),
                Point::new(rect.x, rect.bottom()),
            ],
        });
        // 右边
        out.push(DashFill {
            bitmap: bmp,
            matrix: identity,
            points: vec![
                Point::new(rect.right(), rect.y),
                Point::new(rect.right() + 1.0, rect.y),
                Point::new(rect.right() + 1.0, rect.bottom()),
                Point::new(rect.right(), rect.bottom()),
            ],
        });
        out
    }

    /// 对应 `drawLine(graphics, p2, p3, length, color)`。
    pub fn draw_line(p2: Point, p3: Point, length: i32, color: i32) -> DashFill {
        let bmp = Self::get_dash_bitmap(length, color);
        let mut m = Matrix::identity();
        let delta = Point::new(p3.x - p2.x, p3.y - p2.y);
        m.rotate(delta.y.atan2(delta.x));
        let offset = m.transform_point(Point::new(0.0, 1.0));
        DashFill {
            bitmap: bmp,
            matrix: m,
            points: vec![
                p2,
                p3,
                Point::new(p3.x + offset.x, p3.y + offset.y),
                Point::new(p2.x + offset.x, p2.y + offset.y),
            ],
        }
    }

    /// 对应 `drawPoly(graphics, points, length, color)`：每条边产生一次填充。
    pub fn draw_poly(points: &[Point], length: i32, color: i32) -> Vec<DashFill> {
        let mut out = Vec::new();
        for i in 0..points.len() {
            let p = points[i];
            let q = if i < points.len() - 1 {
                points[i + 1]
            } else {
                points[0]
            };
            out.push(Self::draw_line(p, q, length, color));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dash_bitmap_cache_and_box_line_poly() {
        let bmp = DashDrawer::get_dash_bitmap(4, 0x00FF0000);
        assert_eq!(bmp.width, 8);
        assert_eq!(bmp.height, 1);
        assert_eq!(bmp.pixels[0], 0xFFFF0000);
        assert_eq!(bmp.pixels[3], 0xFFFF0000);
        assert_eq!(bmp.pixels[4], 0);
        let rect = Rectangle::new(1.0, 2.0, 10.0, 20.0);
        let fills = DashDrawer::draw_box(&rect, 4, 0x00FF0000);
        assert_eq!(fills.len(), 4);
        assert_eq!(fills[0].points[0], Point::new(1.0, 2.0));
        // 原版左右边矩阵为单位矩阵
        assert_eq!(fills[2].matrix, Matrix::identity());
        let line = DashDrawer::draw_line(
            Point::new(0.0, 0.0),
            Point::new(10.0, 0.0),
            4,
            0x00FF0000,
        );
        // 水平线旋转 0：offset = (0,1)
        assert!((line.points[2].x - 10.0).abs() < 1e-9);
        assert!((line.points[2].y - 1.0).abs() < 1e-9);
        let poly = DashDrawer::draw_poly(
            &[
                Point::new(0.0, 0.0),
                Point::new(10.0, 0.0),
                Point::new(10.0, 10.0),
            ],
            4,
            0,
        );
        assert_eq!(poly.len(), 3);
    }
}
