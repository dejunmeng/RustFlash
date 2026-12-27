//! Clean-room model of the AS3/AVM2 2D geometry value types:
//! `flash.geom.Point`, `flash.geom.Rectangle`, and
//! `flash.geom.Matrix` (2D affine), plus the `Vector3D` triple
//! used by `Matrix.copyRow*` / `copyColumn*`.
//!
//! The semantics are a verbatim port of Ruffle's ActionScript
//! implementations (`tools/ruffle_ref/core/src/avm2/globals/
//! flash/geom/{Point,Rectangle,Matrix}.as`), verified against
//! the `point`, `rectangle`, and `matrix` corpus outputs.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_geom_math.rs`.

use std::fmt;

/// Format an `f64` the way ActionScript's `Number.toString()`
/// does: `NaN`, `Infinity`, `-Infinity`, and the shortest
/// round-trip decimal otherwise (Rust's `Display` for `f64`
/// already produces the same digits).
pub fn flash_number(value: f64) -> String {
    if value.is_nan() {
        "NaN".to_string()
    } else if value == f64::INFINITY {
        "Infinity".to_string()
    } else if value == f64::NEG_INFINITY {
        "-Infinity".to_string()
    } else {
        format!("{value}")
    }
}

// ---------------------------------------------------------------------------
// Point
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }

    pub fn length(&self) -> f64 {
        (self.x * self.x + self.y * self.y).sqrt()
    }

    pub fn add(&self, other: &Point) -> Point {
        Point::new(self.x + other.x, self.y + other.y)
    }

    pub fn subtract(&self, other: &Point) -> Point {
        Point::new(self.x - other.x, self.y - other.y)
    }

    pub fn clone(&self) -> Point {
        *self
    }

    pub fn copy_from(&mut self, source: &Point) {
        self.x = source.x;
        self.y = source.y;
    }

    pub fn equals(&self, other: &Point) -> bool {
        self.x == other.x && self.y == other.y
    }

    pub fn normalize(&mut self, thickness: f64) {
        let len = self.length();
        if len > 0.0 {
            let inv_d = thickness / len;
            self.x *= inv_d;
            self.y *= inv_d;
        }
    }

    pub fn offset(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }

    pub fn set_to(&mut self, x: f64, y: f64) {
        self.x = x;
        self.y = y;
    }

    pub fn distance(pt1: &Point, pt2: &Point) -> f64 {
        pt2.subtract(pt1).length()
    }

    pub fn interpolate(pt1: &Point, pt2: &Point, f: f64) -> Point {
        Point::new(
            pt2.x - (pt2.x - pt1.x) * f,
            pt2.y - (pt2.y - pt1.y) * f,
        )
    }

    pub fn polar(len: f64, angle: f64) -> Point {
        Point::new(len * angle.cos(), len * angle.sin())
    }
}

impl fmt::Display for Point {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "(x={}, y={})",
            flash_number(self.x),
            flash_number(self.y)
        )
    }
}

// ---------------------------------------------------------------------------
// Rectangle
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rectangle {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rectangle {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Rectangle {
        Rectangle {
            x,
            y,
            width,
            height,
        }
    }

    pub fn left(&self) -> f64 {
        self.x
    }

    pub fn set_left(&mut self, value: f64) {
        self.width += self.x - value;
        self.x = value;
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn set_right(&mut self, value: f64) {
        self.width = value - self.x;
    }

    pub fn top(&self) -> f64 {
        self.y
    }

    pub fn set_top(&mut self, value: f64) {
        self.height += self.y - value;
        self.y = value;
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn set_bottom(&mut self, value: f64) {
        self.height = value - self.y;
    }

    pub fn top_left(&self) -> Point {
        Point::new(self.x, self.y)
    }

    pub fn set_top_left(&mut self, value: &Point) {
        self.width += self.x - value.x;
        self.height += self.y - value.y;
        self.x = value.x;
        self.y = value.y;
    }

    pub fn bottom_right(&self) -> Point {
        Point::new(self.right(), self.bottom())
    }

    pub fn set_bottom_right(&mut self, value: &Point) {
        self.width = value.x - self.x;
        self.height = value.y - self.y;
    }

    pub fn size(&self) -> Point {
        Point::new(self.width, self.height)
    }

    pub fn set_size(&mut self, value: &Point) {
        self.width = value.x;
        self.height = value.y;
    }

    pub fn clone(&self) -> Rectangle {
        *self
    }

    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }

    pub fn set_empty(&mut self) {
        self.x = 0.0;
        self.y = 0.0;
        self.width = 0.0;
        self.height = 0.0;
    }

    pub fn inflate(&mut self, dx: f64, dy: f64) {
        self.x -= dx;
        self.width += 2.0 * dx;
        self.y -= dy;
        self.height += 2.0 * dy;
    }

    pub fn inflate_point(&mut self, point: &Point) {
        self.x -= point.x;
        self.width += 2.0 * point.x;
        self.y -= point.y;
        self.height += 2.0 * point.y;
    }

    pub fn offset(&mut self, dx: f64, dy: f64) {
        self.x += dx;
        self.y += dy;
    }

    pub fn offset_point(&mut self, point: &Point) {
        self.x += point.x;
        self.y += point.y;
    }

    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }

    pub fn contains_point(&self, point: &Point) -> bool {
        self.contains(point.x, point.y)
    }

    pub fn contains_rect(&self, rect: &Rectangle) -> bool {
        let r1 = rect.x + rect.width;
        let b1 = rect.y + rect.height;
        let r2 = self.x + self.width;
        let b2 = self.y + self.height;
        rect.x >= self.x
            && rect.x < r2
            && rect.y >= self.y
            && rect.y < b2
            && r1 > self.x
            && r1 <= r2
            && b1 > self.y
            && b1 <= b2
    }

    pub fn intersection(&self, to_intersect: &Rectangle) -> Rectangle {
        let mut result = Rectangle::default();
        if self.is_empty() || to_intersect.is_empty() {
            result.set_empty();
            return result;
        }
        result.x = self.x.max(to_intersect.x);
        result.y = self.y.max(to_intersect.y);
        result.width = (self.x + self.width).min(to_intersect.x + to_intersect.width) - result.x;
        result.height = (self.y + self.height).min(to_intersect.y + to_intersect.height) - result.y;
        if result.width <= 0.0 || result.height <= 0.0 {
            result.set_empty();
        }
        result
    }

    pub fn intersects(&self, to_intersect: &Rectangle) -> bool {
        if self.is_empty() || to_intersect.is_empty() {
            return false;
        }
        let result_x = self.x.max(to_intersect.x);
        let result_y = self.y.max(to_intersect.y);
        let result_width = (self.x + self.width).min(to_intersect.x + to_intersect.width) - result_x;
        let result_height = (self.y + self.height).min(to_intersect.y + to_intersect.height) - result_y;
        result_width > 0.0 && result_height > 0.0
    }

    pub fn union(&self, to_union: &Rectangle) -> Rectangle {
        if self.is_empty() {
            return to_union.clone();
        }
        if to_union.is_empty() {
            return self.clone();
        }
        let mut r = Rectangle::default();
        r.x = self.x.min(to_union.x);
        r.y = self.y.min(to_union.y);
        r.width = (self.x + self.width).max(to_union.x + to_union.width) - r.x;
        r.height = (self.y + self.height).max(to_union.y + to_union.height) - r.y;
        r
    }

    pub fn equals(&self, other: &Rectangle) -> bool {
        other.x == self.x
            && other.y == self.y
            && other.width == self.width
            && other.height == self.height
    }

    pub fn copy_from(&mut self, source: &Rectangle) {
        self.x = source.x;
        self.y = source.y;
        self.width = source.width;
        self.height = source.height;
    }

    pub fn set_to(&mut self, x: f64, y: f64, width: f64, height: f64) {
        self.x = x;
        self.y = y;
        self.width = width;
        self.height = height;
    }
}

impl fmt::Display for Rectangle {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "(x={}, y={}, w={}, h={})",
            flash_number(self.x),
            flash_number(self.y),
            flash_number(self.width),
            flash_number(self.height)
        )
    }
}

// ---------------------------------------------------------------------------
// Matrix
// ---------------------------------------------------------------------------

/// The `Vector3D` triple used by `Matrix.copyRow*` /
/// `copyColumn*`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
}

impl Vector3D {
    pub fn new(x: f64, y: f64, z: f64) -> Vector3D {
        Vector3D { x, y, z }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Default for Matrix {
    fn default() -> Matrix {
        Matrix {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
}

impl Matrix {
    pub fn new(a: f64, b: f64, c: f64, d: f64, tx: f64, ty: f64) -> Matrix {
        Matrix {
            a,
            b,
            c,
            d,
            tx,
            ty,
        }
    }

    pub fn clone(&self) -> Matrix {
        *self
    }

    pub fn concat(&mut self, m: &Matrix) {
        let a = m.a * self.a + m.c * self.b;
        let b = m.b * self.a + m.d * self.b;
        let c = m.a * self.c + m.c * self.d;
        let d = m.b * self.c + m.d * self.d;
        let tx = m.a * self.tx + m.c * self.ty + m.tx;
        let ty = m.b * self.tx + m.d * self.ty + m.ty;
        self.a = a;
        self.b = b;
        self.c = c;
        self.d = d;
        self.tx = tx;
        self.ty = ty;
    }

    /// FP BUG in Flash: identical to `copy_row_from`.
    pub fn copy_column_from(&mut self, column: u32, vector: &Vector3D) {
        self.copy_row_from(column, vector);
    }

    pub fn copy_column_to(&self, column: u32, vector: &mut Vector3D) {
        match column {
            0 => {
                vector.x = self.a;
                vector.y = self.b;
                vector.z = 0.0;
            }
            1 => {
                vector.x = self.c;
                vector.y = self.d;
                vector.z = 0.0;
            }
            2 => {
                vector.x = self.tx;
                vector.y = self.ty;
                vector.z = 1.0;
            }
            _ => {}
        }
    }

    pub fn copy_from(&mut self, source: &Matrix) {
        self.a = source.a;
        self.b = source.b;
        self.c = source.c;
        self.d = source.d;
        self.tx = source.tx;
        self.ty = source.ty;
    }

    pub fn copy_row_from(&mut self, row: u32, vector: &Vector3D) {
        match row {
            0 => {
                self.a = vector.x;
                self.c = vector.y;
                self.tx = vector.z;
            }
            1 => {
                self.b = vector.x;
                self.d = vector.y;
                self.ty = vector.z;
            }
            _ => {}
        }
    }

    pub fn copy_row_to(&self, row: u32, vector: &mut Vector3D) {
        match row {
            0 => {
                vector.x = self.a;
                vector.y = self.c;
                vector.z = self.tx;
            }
            1 => {
                vector.x = self.b;
                vector.y = self.d;
                vector.z = self.ty;
            }
            2 => {
                vector.x = 0.0;
                vector.y = 0.0;
                vector.z = 1.0;
            }
            _ => {}
        }
    }

    pub fn create_box(&mut self, scale_x: f64, scale_y: f64, rotation: f64, tx: f64, ty: f64) {
        self.identity();
        self.rotate(rotation);
        self.scale(scale_x, scale_y);
        self.translate(tx, ty);
    }

    pub fn create_gradient_box(&mut self, width: f64, height: f64, rotation: f64, tx: f64, ty: f64) {
        self.create_box(
            width / 1638.4,
            height / 1638.4,
            rotation,
            tx + width / 2.0,
            ty + height / 2.0,
        );
    }

    pub fn delta_transform_point(&self, point: &Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y,
            self.b * point.x + self.d * point.y,
        )
    }

    pub fn identity(&mut self) {
        self.a = 1.0;
        self.b = 0.0;
        self.c = 0.0;
        self.d = 1.0;
        self.tx = 0.0;
        self.ty = 0.0;
    }

    pub fn invert(&mut self) {
        let det = self.a * self.d - self.c * self.b;
        let tx = (self.d * self.tx - self.c * self.ty) / -det;
        let ty = (self.b * self.tx - self.a * self.ty) / det;
        let a = self.d / det;
        let b = self.b / -det;
        let c = self.c / -det;
        let d = self.a / det;
        self.a = a;
        self.b = b;
        self.c = c;
        self.d = d;
        self.tx = tx;
        self.ty = ty;
    }

    pub fn rotate(&mut self, angle: f64) {
        let sin = angle.sin();
        let cos = angle.cos();
        let a = cos * self.a + (-sin) * self.b;
        let b = sin * self.a + cos * self.b;
        let c = cos * self.c + (-sin) * self.d;
        let d = sin * self.c + cos * self.d;
        let tx = cos * self.tx + (-sin) * self.ty;
        let ty = sin * self.tx + cos * self.ty;
        self.a = a;
        self.b = b;
        self.c = c;
        self.d = d;
        self.tx = tx;
        self.ty = ty;
    }

    pub fn scale(&mut self, sx: f64, sy: f64) {
        self.a *= sx;
        self.b *= sy;
        self.c *= sx;
        self.d *= sy;
        self.tx *= sx;
        self.ty *= sy;
    }

    pub fn set_to(&mut self, a: f64, b: f64, c: f64, d: f64, tx: f64, ty: f64) {
        self.a = a;
        self.b = b;
        self.c = c;
        self.d = d;
        self.tx = tx;
        self.ty = ty;
    }

    pub fn transform_point(&self, point: &Point) -> Point {
        Point::new(
            self.a * point.x + self.c * point.y + self.tx,
            self.b * point.x + self.d * point.y + self.ty,
        )
    }

    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.tx += dx;
        self.ty += dy;
    }

    pub fn equals(&self, other: &Matrix) -> bool {
        self.a == other.a
            && self.b == other.b
            && self.c == other.c
            && self.d == other.d
            && self.tx == other.tx
            && self.ty == other.ty
    }
}

impl fmt::Display for Matrix {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "(a={}, b={}, c={}, d={}, tx={}, ty={})",
            flash_number(self.a),
            flash_number(self.b),
            flash_number(self.c),
            flash_number(self.d),
            flash_number(self.tx),
            flash_number(self.ty)
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(actual: f64, expected: f64) {
        assert!(
            (actual - expected).abs() < 1e-12,
            "expected {expected}, got {actual}"
        );
    }

    // ---- Point ----

    #[test]
    fn point_constructors_and_tostring() {
        assert_eq!(Point::new(0.0, 0.0).to_string(), "(x=0, y=0)");
        assert_eq!(Point::new(1.0, 0.0).to_string(), "(x=1, y=0)");
        assert_eq!(Point::new(1.0, 2.0).to_string(), "(x=1, y=2)");
        assert_eq!(Point::new(f64::NAN, 2.0).to_string(), "(x=NaN, y=2)");
    }

    #[test]
    fn point_add_subtract_distance() {
        let point = Point::new(0.0, 0.0);
        assert_eq!(point.add(&Point::new(1.0, 2.0)), Point::new(1.0, 2.0));
        assert_eq!(point.subtract(&Point::new(1.0, 2.0)), Point::new(-1.0, -2.0));
        assert_eq!(Point::distance(&Point::new(0.0, 0.0), &Point::new(0.0, 0.0)), 0.0);
        assert_eq!(
            Point::distance(&Point::new(-100.0, 200.0), &Point::new(100.0, 200.0)),
            200.0
        );
    }

    #[test]
    fn point_length_normalize_offset_equals() {
        assert_eq!(Point::new(3.0, 4.0).length(), 5.0);
        let mut p = Point::new(3.0, 4.0);
        p.normalize(10.0);
        approx(p.x, 6.0);
        approx(p.y, 8.0);
        let mut zero = Point::new(0.0, 0.0);
        zero.normalize(10.0);
        assert_eq!(zero, Point::new(0.0, 0.0));
        let mut p = Point::new(1.0, 1.0);
        p.offset(2.0, 3.0);
        assert_eq!(p, Point::new(3.0, 4.0));
        assert!(Point::new(1.0, 2.0).equals(&Point::new(1.0, 2.0)));
        assert!(!Point::new(1.0, 2.0).equals(&Point::new(1.0, 3.0)));
        assert!(!Point::new(f64::NAN, 0.0).equals(&Point::new(f64::NAN, 0.0)));
        p.set_to(-1.0, -2.0);
        assert_eq!(p, Point::new(-1.0, -2.0));
        let mut q = Point::new(0.0, 0.0);
        q.copy_from(&Point::new(5.0, 6.0));
        assert_eq!(q, Point::new(5.0, 6.0));
    }

    #[test]
    fn point_polar_and_interpolate() {
        let p = Point::polar(2.0, 0.0);
        assert_eq!(p, Point::new(2.0, 0.0));
        let p = Point::interpolate(&Point::new(0.0, 0.0), &Point::new(10.0, 20.0), 0.5);
        approx(p.x, 5.0);
        approx(p.y, 10.0);
        let p = Point::interpolate(&Point::new(0.0, 0.0), &Point::new(10.0, 20.0), 1.0);
        approx(p.x, 0.0);
        approx(p.y, 0.0);
    }

    // ---- Rectangle ----

    #[test]
    fn rectangle_constructors() {
        let r = Rectangle::new(0.0, 0.0, 0.0, 0.0);
        assert_eq!(r.to_string(), "(x=0, y=0, w=0, h=0)");
        assert_eq!(r.right(), 0.0);
        assert_eq!(r.bottom(), 0.0);
        let r = Rectangle::new(1.0, 2.0, 3.0, 4.0);
        assert_eq!(r.left(), 1.0);
        assert_eq!(r.right(), 4.0);
        assert_eq!(r.top(), 2.0);
        assert_eq!(r.bottom(), 6.0);
        assert_eq!(r.top_left(), Point::new(1.0, 2.0));
        assert_eq!(r.bottom_right(), Point::new(4.0, 6.0));
        assert_eq!(r.size(), Point::new(3.0, 4.0));
    }

    #[test]
    fn rectangle_edge_setters() {
        // Each case starts from a fresh rect, as in the corpus.
        let mut r = Rectangle::new(1.0, 3.0, 5.0, 7.0);
        r.set_top(0.0);
        assert_eq!(r.height, 10.0);
        let mut r = Rectangle::new(1.0, 3.0, 5.0, 7.0);
        r.set_top(100.0);
        assert_eq!(r.height, -90.0);
        let mut r = Rectangle::new(1.0, 3.0, 5.0, 7.0);
        r.set_top(f64::NAN);
        assert!(r.height.is_nan());
        let mut r = Rectangle::new(1.0, 3.0, 5.0, 7.0);
        r.set_top(-200.0);
        assert_eq!(r.height, 210.0);
        let mut r = Rectangle::new(1.0, 2.0, 3.0, 4.0);
        r.set_left(0.0);
        assert_eq!((r.x, r.width), (0.0, 4.0));
        r.set_right(10.0);
        assert_eq!(r.width, 10.0);
        r.set_bottom(20.0);
        assert_eq!(r.height, 18.0);
        r.set_top_left(&Point::new(5.0, 5.0));
        assert_eq!((r.x, r.y), (5.0, 5.0));
        r.set_bottom_right(&Point::new(9.0, 9.0));
        assert_eq!((r.width, r.height), (4.0, 4.0));
        r.set_size(&Point::new(2.0, 3.0));
        assert_eq!((r.width, r.height), (2.0, 3.0));
    }

    #[test]
    fn rectangle_contains_and_empty() {
        let r = Rectangle::new(1.0, 2.0, 3.0, 4.0);
        assert!(r.contains(1.0, 2.0));
        assert!(r.contains(3.9, 5.9));
        assert!(!r.contains(4.0, 3.0));
        assert!(!r.contains(0.9, 3.0));
        assert!(r.contains_point(&Point::new(2.0, 3.0)));
        assert!(r.contains_rect(&Rectangle::new(1.0, 2.0, 3.0, 4.0)));
        assert!(!r.contains_rect(&Rectangle::new(0.0, 2.0, 3.0, 4.0)));
        assert!(!Rectangle::new(0.0, 0.0, 0.0, 0.0).is_empty() == false);
        assert!(Rectangle::new(0.0, 0.0, 0.0, 0.0).is_empty());
        assert!(Rectangle::new(0.0, 0.0, -1.0, 5.0).is_empty());
        let mut r = Rectangle::new(5.0, 6.0, 7.0, 8.0);
        r.set_empty();
        assert_eq!(r, Rectangle::default());
    }

    #[test]
    fn rectangle_union_intersection_intersects() {
        let a = Rectangle::new(0.0, 0.0, 2.0, 2.0);
        let b = Rectangle::new(1.0, 1.0, 2.0, 2.0);
        assert_eq!(a.union(&b), Rectangle::new(0.0, 0.0, 3.0, 3.0));
        assert_eq!(a.intersection(&b), Rectangle::new(1.0, 1.0, 1.0, 1.0));
        assert!(a.intersects(&b));
        let far = Rectangle::new(10.0, 10.0, 1.0, 1.0);
        assert!(!a.intersects(&far));
        assert_eq!(a.intersection(&far), Rectangle::default());
        // Empty operands: union returns the other clone.
        assert_eq!(Rectangle::default().union(&a), a);
        assert_eq!(a.union(&Rectangle::default()), a);
        // Touching edges do not intersect.
        assert!(!a.intersects(&Rectangle::new(2.0, 0.0, 2.0, 2.0)));
    }

    #[test]
    fn rectangle_inflate_offset_equals() {
        let mut r = Rectangle::new(10.0, 10.0, 10.0, 10.0);
        r.inflate(2.0, 3.0);
        assert_eq!(r, Rectangle::new(8.0, 7.0, 14.0, 16.0));
        r.inflate_point(&Point::new(1.0, 1.0));
        assert_eq!(r, Rectangle::new(7.0, 6.0, 16.0, 18.0));
        r.offset(5.0, -5.0);
        assert_eq!((r.x, r.y), (12.0, 1.0));
        r.offset_point(&Point::new(1.0, 2.0));
        assert_eq!((r.x, r.y), (13.0, 3.0));
        assert!(r.equals(&r.clone()));
        assert!(!r.equals(&Rectangle::default()));
        r.set_to(1.0, 2.0, 3.0, 4.0);
        assert_eq!(r, Rectangle::new(1.0, 2.0, 3.0, 4.0));
        let mut q = Rectangle::default();
        q.copy_from(&r);
        assert_eq!(q, r);
    }

    // ---- Matrix ----

    #[test]
    fn matrix_constructors_and_identity() {
        assert_eq!(Matrix::default().to_string(), "(a=1, b=0, c=0, d=1, tx=0, ty=0)");
        assert_eq!(
            Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0).to_string(),
            "(a=1, b=2, c=3, d=4, tx=5, ty=6)"
        );
        let mut m = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        m.identity();
        assert_eq!(m, Matrix::default());
    }

    #[test]
    fn matrix_scale_rotate_translate() {
        let mut m = Matrix::default();
        m.scale(3.0, 5.0);
        assert_eq!(m, Matrix::new(3.0, 0.0, 0.0, 5.0, 0.0, 0.0));
        let mut m = Matrix::new(2.0, 0.0, 0.0, 2.0, 100.0, 100.0);
        m.scale(7.0, 11.0);
        assert_eq!(m, Matrix::new(14.0, 0.0, 0.0, 22.0, 700.0, 1100.0));
        let mut m = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        m.scale(13.0, 17.0);
        assert_eq!(m, Matrix::new(13.0, 34.0, 39.0, 68.0, 65.0, 102.0));
        let mut m = Matrix::default();
        m.rotate(0.5);
        approx(m.a, 0.8775825618903728);
        approx(m.b, 0.479425538604203);
        approx(m.c, -0.479425538604203);
        approx(m.d, 0.8775825618903728);
        let mut m = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        m.rotate(std::f64::consts::FRAC_PI_2);
        approx(m.a, -2.0);
        approx(m.b, 1.0000000000000002);
        approx(m.c, -4.0);
        approx(m.d, 3.0000000000000004);
        approx(m.tx, -6.0);
        approx(m.ty, 5.0);
        let mut m = Matrix::default();
        m.translate(10.0, 20.0);
        assert_eq!((m.tx, m.ty), (10.0, 20.0));
    }

    #[test]
    fn matrix_transform_and_delta() {
        let m = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        assert_eq!(m.transform_point(&Point::new(1.0, 1.0)), Point::new(9.0, 12.0));
        assert_eq!(m.delta_transform_point(&Point::new(1.0, 1.0)), Point::new(4.0, 6.0));
    }

    #[test]
    fn matrix_invert() {
        let mut m = Matrix::new(2.0, 0.0, 0.0, 2.0, 10.0, 20.0);
        m.invert();
        approx(m.a, 0.5);
        approx(m.d, 0.5);
        approx(m.tx, -5.0);
        approx(m.ty, -10.0);
        // Round-trip: invert(invert(m)) == m.
        let mut m2 = m.clone();
        m2.invert();
        assert!(m2.equals(&Matrix::new(2.0, 0.0, 0.0, 2.0, 10.0, 20.0)));
    }

    #[test]
    fn matrix_create_box_and_gradient() {
        let mut m = Matrix::new(9.0, 9.0, 9.0, 9.0, 9.0, 9.0);
        m.create_box(2.0, 3.0, 0.0, 10.0, 20.0);
        assert_eq!(m, Matrix::new(2.0, 0.0, 0.0, 3.0, 10.0, 20.0));
        let mut m = Matrix::default();
        m.create_gradient_box(1638.4, 1638.4, 0.0, 0.0, 0.0);
        approx(m.a, 1.0);
        approx(m.d, 1.0);
        approx(m.tx, 819.2);
        approx(m.ty, 819.2);
    }

    #[test]
    fn matrix_concat_copy_and_rows() {
        let mut m = Matrix::default();
        m.concat(&Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0));
        assert_eq!(m, Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0));
        let mut m = Matrix::new(2.0, 0.0, 0.0, 2.0, 10.0, 20.0);
        m.concat(&Matrix::new(1.0, 0.0, 0.0, 1.0, 5.0, 5.0));
        assert_eq!(m, Matrix::new(2.0, 0.0, 0.0, 2.0, 15.0, 25.0));
        let mut v = Vector3D::default();
        let m = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        m.copy_row_to(0, &mut v);
        assert_eq!(v, Vector3D::new(1.0, 3.0, 5.0));
        m.copy_row_to(1, &mut v);
        assert_eq!(v, Vector3D::new(2.0, 4.0, 6.0));
        m.copy_row_to(2, &mut v);
        assert_eq!(v, Vector3D::new(0.0, 0.0, 1.0));
        m.copy_column_to(0, &mut v);
        assert_eq!(v, Vector3D::new(1.0, 2.0, 0.0));
        m.copy_column_to(1, &mut v);
        assert_eq!(v, Vector3D::new(3.0, 4.0, 0.0));
        m.copy_column_to(2, &mut v);
        assert_eq!(v, Vector3D::new(5.0, 6.0, 1.0));
        let mut m2 = Matrix::default();
        m2.copy_row_from(0, &Vector3D::new(7.0, 8.0, 9.0));
        assert_eq!((m2.a, m2.c, m2.tx), (7.0, 8.0, 9.0));
        // FP bug compatibility: copyColumnFrom acts like copyRowFrom.
        m2.copy_column_from(1, &Vector3D::new(11.0, 12.0, 13.0));
        assert_eq!((m2.b, m2.d, m2.ty), (11.0, 12.0, 13.0));
        let mut m3 = Matrix::default();
        m3.copy_from(&m);
        assert_eq!(m3, m);
        m3.set_to(0.0, 1.0, 2.0, 3.0, 4.0, 5.0);
        assert_eq!(m3, Matrix::new(0.0, 1.0, 2.0, 3.0, 4.0, 5.0));
    }

    #[test]
    fn flash_number_formatting() {
        assert_eq!(flash_number(f64::NAN), "NaN");
        assert_eq!(flash_number(f64::INFINITY), "Infinity");
        assert_eq!(flash_number(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(flash_number(1.0), "1");
        assert_eq!(flash_number(0.8775825618903728), "0.8775825618903728");
    }
}
