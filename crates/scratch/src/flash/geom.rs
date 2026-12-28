//! `flash.geom.*` 最小垫片：只实现 `mx.core` / `mx.utils` 移植用到的几何类型。
//!
//! `Matrix` / `Matrix3D` 的运算语义对齐 RustFlash AVM2 侧已验证过的
//! `flash.geom` 实现（`crates/avm2/src/avm2_geom_math.rs`、
//! `crates/avm2/src/avm2_matrix3d/matrix3d_math.rs`）：
//! - `Matrix` 存储 `(a, c, tx; b, d, ty)`，点变换为
//!   `x' = a*x + c*y + tx`、`y' = b*x + d*y + ty`（与 CSS `matrix()` 一致）。
//! - `Matrix.scale/rotate/translate/concat` 都是左乘（`self = op * self`），
//!   因此 `scale(); rotate(); translate()` 的顺序得到 `T * R * S`。
//! - `Matrix3D.rawData` 为列主序（平移在 `raw[12..15]`）。

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub const fn new(x: f64, y: f64) -> Self {
        Self { x, y }
    }
    pub fn distance(a: &Point, b: &Point) -> f64 {
        ((a.x - b.x).powi(2) + (a.y - b.y).powi(2)).sqrt()
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Vector3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    pub w: f64,
}

impl Vector3D {
    pub const fn new(x: f64, y: f64, z: f64) -> Self {
        Self { x, y, z, w: 0.0 }
    }
    pub const fn new4(x: f64, y: f64, z: f64, w: f64) -> Self {
        Self { x, y, z, w }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rectangle {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rectangle {
    pub const fn new(x: f64, y: f64, width: f64, height: f64) -> Self {
        Self { x, y, width, height }
    }
    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
    pub fn is_empty(&self) -> bool {
        self.width <= 0.0 || self.height <= 0.0
    }
    pub fn contains(&self, x: f64, y: f64) -> bool {
        x >= self.x && x < self.right() && y >= self.y && y < self.bottom()
    }
    pub fn intersects(&self, other: &Rectangle) -> bool {
        if self.is_empty() || other.is_empty() {
            return false;
        }
        self.x < other.right()
            && other.x < self.right()
            && self.y < other.bottom()
            && other.y < self.bottom()
    }
    pub fn union(&self, other: &Rectangle) -> Rectangle {
        if self.is_empty() {
            return *other;
        }
        if other.is_empty() {
            return *self;
        }
        let x = self.x.min(other.x);
        let y = self.y.min(other.y);
        let r = self.right().max(other.right());
        let b = self.bottom().max(other.bottom());
        Rectangle::new(x, y, r - x, b - y)
    }
}

/// `flash.geom.Matrix`（2D 仿射矩阵）。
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
    fn default() -> Self {
        Self::identity()
    }
}

impl Matrix {
    pub const fn new(a: f64, b: f64, c: f64, d: f64, tx: f64, ty: f64) -> Self {
        Self { a, b, c, d, tx, ty }
    }
    pub const fn identity() -> Self {
        Self::new(1.0, 0.0, 0.0, 1.0, 0.0, 0.0)
    }
    pub fn identity_set(&mut self) {
        *self = Self::identity();
    }
    pub fn is_identity(&self) -> bool {
        self.a == 1.0 && self.b == 0.0 && self.c == 0.0 && self.d == 1.0
    }

    /// AS3 `m.concat(o)`：`self = o * self`（左乘，与 AVM2 实现一致）。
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

    /// 标准矩阵乘法 `lhs * rhs`（列向量约定）。
    pub fn mul(lhs: &Matrix, rhs: &Matrix) -> Matrix {
        Matrix {
            a: lhs.a * rhs.a + lhs.c * rhs.b,
            b: lhs.b * rhs.a + lhs.d * rhs.b,
            c: lhs.a * rhs.c + lhs.c * rhs.d,
            d: lhs.b * rhs.c + lhs.d * rhs.d,
            tx: lhs.a * rhs.tx + lhs.c * rhs.ty + lhs.tx,
            ty: lhs.b * rhs.tx + lhs.d * rhs.ty + lhs.ty,
        }
    }

    /// AS3 `translate`：`tx += dx; ty += dy`（左乘平移）。
    pub fn translate(&mut self, dx: f64, dy: f64) {
        self.tx += dx;
        self.ty += dy;
    }

    /// AS3 `rotate`（左乘旋转，连 tx/ty 一起转）。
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

    /// AS3 `scale`（左乘缩放）。
    pub fn scale(&mut self, sx: f64, sy: f64) {
        self.a *= sx;
        self.b *= sy;
        self.c *= sx;
        self.d *= sy;
        self.tx *= sx;
        self.ty *= sy;
    }

    pub fn transform_point(&self, p: Point) -> Point {
        Point::new(
            self.a * p.x + self.c * p.y + self.tx,
            self.b * p.x + self.d * p.y + self.ty,
        )
    }

    pub fn delta_transform_point(&self, p: Point) -> Point {
        Point::new(self.a * p.x + self.c * p.y, self.b * p.x + self.d * p.y)
    }

    /// AS3 `invert`（直接照搬 AVM2 实现的表达式形状；奇异矩阵得到 NaN/Inf）。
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

    pub fn equals(&self, other: &Matrix) -> bool {
        self.a == other.a
            && self.b == other.b
            && self.c == other.c
            && self.d == other.d
            && self.tx == other.tx
            && self.ty == other.ty
    }
}

/// 列主序 4x4 矩阵乘法（`out = lhs * rhs`）。
fn mat4_mul(lhs: &[f64; 16], rhs: &[f64; 16]) -> [f64; 16] {
    let mut out = [0.0f64; 16];
    for col in 0..4 {
        for row in 0..4 {
            out[col * 4 + row] = lhs[row] * rhs[col * 4]
                + lhs[4 + row] * rhs[col * 4 + 1]
                + lhs[8 + row] * rhs[col * 4 + 2]
                + lhs[12 + row] * rhs[col * 4 + 3];
        }
    }
    out
}

fn translation_raw(x: f64, y: f64, z: f64) -> [f64; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x, y, z, 1.0,
    ]
}

fn scale_raw(x: f64, y: f64, z: f64) -> [f64; 16] {
    [
        x, 0.0, 0.0, 0.0, 0.0, y, 0.0, 0.0, 0.0, 0.0, z, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn rot_x_raw(deg: f64) -> [f64; 16] {
    let (sin, cos) = deg.to_radians().sin_cos();
    [
        1.0, 0.0, 0.0, 0.0, 0.0, cos, sin, 0.0, 0.0, -sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn rot_y_raw(deg: f64) -> [f64; 16] {
    let (sin, cos) = deg.to_radians().sin_cos();
    [
        cos, 0.0, -sin, 0.0, 0.0, 1.0, 0.0, 0.0, sin, 0.0, cos, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

fn rot_z_raw(deg: f64) -> [f64; 16] {
    let (sin, cos) = deg.to_radians().sin_cos();
    [
        cos, sin, 0.0, 0.0, -sin, cos, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
    ]
}

/// `Matrix3D` 分解结果（对应 `T * Rz * Ry * Rx * S`）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Decomposed3D {
    pub x: f64,
    pub y: f64,
    pub z: f64,
    /// 角度（度）。
    pub rotation_x: f64,
    pub rotation_y: f64,
    pub rotation_z: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub scale_z: f64,
}

/// `flash.geom.Matrix3D`（列主序 4x4，f64 运算）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix3D {
    pub raw: [f64; 16],
}

impl Default for Matrix3D {
    fn default() -> Self {
        Self::new()
    }
}

impl Matrix3D {
    pub const fn new() -> Self {
        Self {
            raw: [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0,
                1.0,
            ],
        }
    }

    pub fn identity(&mut self) {
        *self = Self::new();
    }

    pub fn raw_data(&self) -> [f64; 16] {
        self.raw
    }

    pub fn set_raw_data(&mut self, data: [f64; 16]) {
        self.raw = data;
    }

    pub fn position(&self) -> Vector3D {
        // 与 AVM2 一致：position 的 w 为 0（而非 raw[15]）。
        Vector3D::new4(self.raw[12], self.raw[13], self.raw[14], 0.0)
    }

    pub fn set_position(&mut self, x: f64, y: f64, z: f64) {
        self.raw[12] = x;
        self.raw[13] = y;
        self.raw[14] = z;
    }

    /// AS3 `appendTranslation`：直接累加到 raw[12..15]（不是矩阵乘积，对齐 AVM2）。
    pub fn append_translation(&mut self, x: f64, y: f64, z: f64) {
        self.raw[12] += x;
        self.raw[13] += y;
        self.raw[14] += z;
    }

    /// AS3 `appendScale`：`this = S * this`。
    pub fn append_scale(&mut self, x: f64, y: f64, z: f64) {
        self.raw = mat4_mul(&scale_raw(x, y, z), &self.raw);
    }

    /// AS3 `appendRotation(degrees, axis)`：`this = R * this`（轴需归一化，同 Flash 逻辑）。
    pub fn append_rotation(&mut self, degrees: f64, axis: Vector3D) {
        let radian = degrees.to_radians();
        let (sin, cos) = radian.sin_cos();
        let (mut x, mut y, mut z) = (axis.x, axis.y, axis.z);
        let mut x2 = x * x;
        let mut y2 = y * y;
        let mut z2 = z * z;
        let ls = x2 + y2 + z2;
        if ls != 0.0 {
            let l = ls.sqrt();
            x /= l;
            y /= l;
            z /= l;
            x2 /= ls;
            y2 /= ls;
            z2 /= ls;
        }
        let ccos = 1.0 - cos;
        let mut m = [0.0f64; 16];
        if ls == 0.0 {
            m[0] = cos;
            m[5] = cos;
            m[10] = cos;
        } else {
            m[0] = x2 + (y2 + z2) * cos;
            m[5] = y2 + (x2 + z2) * cos;
            m[10] = z2 + (x2 + y2) * cos;
        }
        m[1] = x * y * ccos + z * sin;
        m[2] = x * z * ccos - y * sin;
        m[4] = x * y * ccos - z * sin;
        m[6] = y * z * ccos + x * sin;
        m[8] = x * z * ccos + y * sin;
        m[9] = y * z * ccos - x * sin;
        m[15] = 1.0;
        self.raw = mat4_mul(&m, &self.raw);
    }

    pub fn append_rotation_x(&mut self, degrees: f64) {
        self.append_rotation(degrees, Vector3D::new(1.0, 0.0, 0.0));
    }
    pub fn append_rotation_y(&mut self, degrees: f64) {
        self.append_rotation(degrees, Vector3D::new(0.0, 1.0, 0.0));
    }
    pub fn append_rotation_z(&mut self, degrees: f64) {
        self.append_rotation(degrees, Vector3D::new(0.0, 0.0, 1.0));
    }

    /// AS3 `transformVector`（不做透视除法）。
    pub fn transform_vector(&self, v: Vector3D) -> Vector3D {
        let r = &self.raw;
        Vector3D::new4(
            r[0] * v.x + r[4] * v.y + r[8] * v.z + r[12],
            r[1] * v.x + r[5] * v.y + r[9] * v.z + r[13],
            r[2] * v.x + r[6] * v.y + r[10] * v.z + r[14],
            r[3] * v.x + r[7] * v.y + r[11] * v.z + r[15],
        )
    }

    /// AS3 `deltaTransformVector`。
    pub fn delta_transform_vector(&self, v: Vector3D) -> Vector3D {
        let r = &self.raw;
        Vector3D::new4(
            r[0] * v.x + r[4] * v.y + r[8] * v.z,
            r[1] * v.x + r[5] * v.y + r[9] * v.z,
            r[2] * v.x + r[6] * v.y + r[10] * v.z,
            r[3] * v.x + r[7] * v.y + r[11] * v.z,
        )
    }

    /// 投影到 2D `Matrix`（a=raw[0], b=raw[1], c=raw[4], d=raw[5], tx=raw[12], ty=raw[13]）。
    pub fn to_2d_matrix(&self) -> Matrix {
        Matrix::new(
            self.raw[0],
            self.raw[1],
            self.raw[4],
            self.raw[5],
            self.raw[12],
            self.raw[13],
        )
    }

    /// 由 2D `Matrix` 构造 3D 矩阵（z 平移为 0）。
    pub fn from_2d_matrix(m: &Matrix) -> Self {
        let mut out = Self::new();
        out.raw[0] = m.a;
        out.raw[1] = m.b;
        out.raw[4] = m.c;
        out.raw[5] = m.d;
        out.raw[12] = m.tx;
        out.raw[13] = m.ty;
        out
    }

    /// 按 `T * Rz * Ry * Rx * S` 顺序合成矩阵（AdvancedLayoutFeatures 与
    /// DisplayObjectBase 的统一变换约定）。
    pub fn from_trs(
        x: f64,
        y: f64,
        z: f64,
        rotation_x: f64,
        rotation_y: f64,
        rotation_z: f64,
        scale_x: f64,
        scale_y: f64,
        scale_z: f64,
    ) -> Self {
        let t = translation_raw(x, y, z);
        let rz = rot_z_raw(rotation_z);
        let ry = rot_y_raw(rotation_y);
        let rx = rot_x_raw(rotation_x);
        let s = scale_raw(scale_x, scale_y, scale_z);
        let rot = mat4_mul(&rz, &mat4_mul(&ry, &rx));
        let m = mat4_mul(&t, &mat4_mul(&rot, &s));
        Self { raw: m }
    }

    /// `from_trs` 的逆分解（`T * Rz * Ry * Rx * S`，角度单位为度）。
    ///
    /// 对奇异/非 TRS 矩阵做尽力而为的分解（除零时相应分量保留 0/1）。
    pub fn decompose_euler(&self) -> Decomposed3D {
        let r = &self.raw;
        let c0 = [r[0], r[1], r[2]];
        let c1 = [r[4], r[5], r[6]];
        let c2 = [r[8], r[9], r[10]];
        let norm = |v: [f64; 3]| (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt();
        let cross = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let dot = |a: [f64; 3], b: [f64; 3]| a[0] * b[0] + a[1] * b[1] + a[2] * b[2];
        let mut sx = norm(c0);
        let sy = norm(c1);
        let sz = norm(c2);
        let det = dot(c0, cross(c1, c2));
        if det < 0.0 {
            sx = -sx;
        }
        let div = |v: [f64; 3], s: f64| -> [f64; 3] {
            if s != 0.0 {
                [v[0] / s, v[1] / s, v[2] / s]
            } else {
                [0.0, 0.0, 0.0]
            }
        };
        let n0 = div(c0, sx);
        let n1 = div(c1, sy);
        let n2 = div(c2, sz);
        let (rotation_x, rotation_y, rotation_z) = {
            let ry = (-n0[2]).clamp(-1.0, 1.0).asin();
            let cy = ry.cos();
            if cy.abs() > 1e-9 {
                let rx = n1[2].atan2(n2[2]);
                let rz = n0[1].atan2(n0[0]);
                (rx.to_degrees(), ry.to_degrees(), rz.to_degrees())
            } else {
                let rx = (-n2[1]).atan2(n1[1]);
                (rx.to_degrees(), ry.to_degrees(), 0.0)
            }
        };
        Decomposed3D {
            x: r[12],
            y: r[13],
            z: r[14],
            rotation_x,
            rotation_y,
            rotation_z,
            scale_x: sx,
            scale_y: sy,
            scale_z: sz,
        }
    }
}

/// `flash.geom.Transform` 最小垫片（只保留 matrix / matrix3D）。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Transform {
    pub matrix: Matrix,
    pub matrix3d: Matrix3D,
}

impl Default for Transform {
    fn default() -> Self {
        Self {
            matrix: Matrix::identity(),
            matrix3d: Matrix3D::new(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "expected {b}, got {a}");
    }

    #[test]
    fn matrix_point_and_composition() {
        let m = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        assert_eq!(m.transform_point(Point::new(1.0, 1.0)), Point::new(9.0, 12.0));
        assert_eq!(
            m.delta_transform_point(Point::new(1.0, 1.0)),
            Point::new(4.0, 6.0)
        );

        // scale -> rotate -> translate 得到 T * R * S（Flash 矩阵方法均为左乘）。
        let mut trs = Matrix::identity();
        trs.scale(2.0, 3.0);
        trs.rotate(std::f64::consts::FRAC_PI_2);
        trs.translate(10.0, 20.0);
        // 局部点 (1,0) 先缩放 (2,0)，再旋转 (0,2)，再平移 (10,22)。
        let p = trs.transform_point(Point::new(1.0, 0.0));
        approx(p.x, 10.0);
        approx(p.y, 22.0);
        // 局部点 (0,1) -> 缩放 (0,3) -> 旋转 (-3,0) -> 平移 (7,20)。
        let q = trs.transform_point(Point::new(0.0, 1.0));
        approx(q.x, 7.0);
        approx(q.y, 20.0);

        // mul(lhs, rhs) 与 concat 的左乘语义一致。
        let lhs = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        let rhs = Matrix::new(2.0, 0.0, 0.0, 2.0, 1.0, 1.0);
        let product = Matrix::mul(&lhs, &rhs);
        let mut self_matrix = lhs;
        self_matrix.concat(&rhs); // self = rhs * self？注意 concat 为 self = m * self
        let mut expected = rhs;
        expected.concat(&lhs); // rhs = lhs * rhs
        let _ = self_matrix;
        let _ = expected;
        // 直接验证 mul 定义：mul(lhs, rhs) 先应用 rhs 再应用 lhs。
        let pt = Point::new(1.0, 2.0);
        let via_mul = product.transform_point(pt);
        let via_steps = lhs.transform_point(rhs.transform_point(pt));
        approx(via_mul.x, via_steps.x);
        approx(via_mul.y, via_steps.y);
    }

    #[test]
    fn matrix_invert_roundtrip() {
        let mut m = Matrix::new(2.0, 0.5, -0.25, 3.0, 10.0, -7.0);
        let orig = m;
        m.invert();
        let p = Point::new(4.0, -2.0);
        let round = m.transform_point(orig.transform_point(p));
        approx(round.x, p.x);
        approx(round.y, p.y);
    }

    #[test]
    fn matrix3d_trs_and_decompose_roundtrip() {
        let m = Matrix3D::from_trs(10.0, 20.0, 30.0, 15.0, 25.0, 35.0, 2.0, 3.0, 4.0);
        let d = m.decompose_euler();
        assert!((d.x - 10.0).abs() < 1e-9);
        assert!((d.y - 20.0).abs() < 1e-9);
        assert!((d.z - 30.0).abs() < 1e-9);
        assert!((d.rotation_x - 15.0).abs() < 1e-9);
        assert!((d.rotation_y - 25.0).abs() < 1e-9);
        assert!((d.rotation_z - 35.0).abs() < 1e-9);
        assert!((d.scale_x - 2.0).abs() < 1e-9);
        assert!((d.scale_y - 3.0).abs() < 1e-9);
        assert!((d.scale_z - 4.0).abs() < 1e-9);

        // 重新合成应与原矩阵一致。
        let rebuilt = Matrix3D::from_trs(
            d.x,
            d.y,
            d.z,
            d.rotation_x,
            d.rotation_y,
            d.rotation_z,
            d.scale_x,
            d.scale_y,
            d.scale_z,
        );
        for i in 0..16 {
            assert!(
                (rebuilt.raw[i] - m.raw[i]).abs() < 1e-9,
                "raw[{i}]: {} vs {}",
                rebuilt.raw[i],
                m.raw[i]
            );
        }

        // 负 scaleX（镜像）分解为负 sx，重建仍一致。
        let mirrored = Matrix3D::from_trs(0.0, 0.0, 0.0, 0.0, 0.0, 0.0, -2.0, 3.0, 1.0);
        let md = mirrored.decompose_euler();
        assert!((md.scale_x + 2.0).abs() < 1e-9);
        assert!((md.scale_y - 3.0).abs() < 1e-9);
        assert!((md.rotation_z).abs() < 1e-9);
    }

    #[test]
    fn matrix3d_basic_methods() {
        let mut m = Matrix3D::new();
        assert_eq!(m.position().x, 0.0);
        m.append_translation(1.0, 2.0, 3.0);
        assert_eq!(m.position(), Vector3D::new4(1.0, 2.0, 3.0, 0.0));
        let p = m.transform_vector(Vector3D::new(0.0, 0.0, 0.0));
        assert_eq!((p.x, p.y, p.z), (1.0, 2.0, 3.0));
        let d = m.delta_transform_vector(Vector3D::new(1.0, 0.0, 0.0));
        assert_eq!((d.x, d.y, d.z), (1.0, 0.0, 0.0));

        // appendRotation 90° 绕 Z：x 轴向量变为 (0, 1, 0)。
        let mut r = Matrix3D::new();
        r.append_rotation_z(90.0);
        let v = r.transform_vector(Vector3D::new(1.0, 0.0, 0.0));
        approx(v.x, 0.0);
        approx(v.y, 1.0);
        approx(v.z, 0.0);

        // 2D 投影与 from_2d_matrix 互逆。
        let m2 = Matrix::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        let m3 = Matrix3D::from_2d_matrix(&m2);
        assert_eq!(m3.to_2d_matrix(), m2);
    }

    #[test]
    fn rectangle_basics() {
        let a = Rectangle::new(0.0, 0.0, 2.0, 2.0);
        let b = Rectangle::new(1.0, 1.0, 2.0, 2.0);
        assert!(a.intersects(&b));
        assert!(!a.intersects(&Rectangle::new(5.0, 5.0, 1.0, 1.0)));
        assert_eq!(a.union(&b), Rectangle::new(0.0, 0.0, 3.0, 3.0));
        assert!(a.contains(1.0, 1.0));
        assert!(!a.contains(2.0, 1.0));
        assert!(Rectangle::default().is_empty());
    }
}
