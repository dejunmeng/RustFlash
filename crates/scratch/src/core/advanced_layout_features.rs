//! `mx.core.AdvancedLayoutFeatures`：`IAssetLayoutFeatures` 的 Flex 4 具体实现。
//!
//! 原版位于 Flex 框架 SWC 中（不在 Scratch2 源码目录内），`BitmapAsset` 在
//! 需要 RTL 镜像或高级布局特性时通过 `ApplicationDomain` 查找并实例化它。
//! 本 crate 直接内置该实现（即查找总是成功）。
//!
//! ## 计算矩阵约定
//! - 2D：`computedMatrix = T(layoutX + transformX, layoutY + transformY)
//!   * Rz(layoutRotationZ) * S(layoutScaleX * stretchX * (mirror ? -1 : 1),
//!   layoutScaleY * stretchY)`；若 `is3D()` 为真则取 `computedMatrix3D` 的 2D 投影。
//! - 3D：`computedMatrix3D = T(layoutX + transformX, layoutY + transformY,
//!   layoutZ + transformZ) * Rz * Ry * Rx * S(同上, layoutScaleZ)`（角度为度）。
//! - `layoutMatrix` / `layoutMatrix3D` 的 setter 会把矩阵分解回布局字段：
//!   - `layoutMatrix`：提取平移/旋转/缩放与镜像（行列式 < 0 时 `mirror = true`，
//!     旋转剔除镜像引入的 180° 偏移），并退出 3D（rotationX/Y=0、scaleZ=1、z=0）。
//!   - `layoutMatrix3D`：按 `T*Rz*Ry*Rx*S` 欧拉分解，`scaleX < 0` 时归入
//!     `mirror = true`，并置 `is3D = true`。
//! - 原版内部缓存 `_layoutMatrix` / `_layoutMatrix3D`；本移植每次按字段重算
//!   （语义等价，无缓存失效问题）。
//!
//! ## `is3D` 推导（原接口只有 getter）
//! 设置 `layoutRotationX/Y != 0`、`layoutScaleZ != 1`、`layoutZ != 0` 或调用
//! `layoutMatrix3D` setter 后 `is3D` 变为 true；调用 `layoutMatrix` setter 后
//! 回到 false。也提供 [`AdvancedLayoutFeatures::set_is_3d`] 供宿主显式指定。

use super::iasset_layout_features::IAssetLayoutFeatures;
use crate::flash::{Matrix, Matrix3D};

#[derive(Clone, Debug, PartialEq)]
pub struct AdvancedLayoutFeatures {
    layout_x: f64,
    layout_y: f64,
    layout_z: f64,
    transform_x: f64,
    transform_y: f64,
    transform_z: f64,
    layout_width: f64,
    layout_rotation_x: f64,
    layout_rotation_y: f64,
    layout_rotation_z: f64,
    layout_scale_x: f64,
    layout_scale_y: f64,
    layout_scale_z: f64,
    is_3d: bool,
    mirror: bool,
    stretch_x: f64,
    stretch_y: f64,
}

impl Default for AdvancedLayoutFeatures {
    fn default() -> Self {
        Self::new()
    }
}

impl AdvancedLayoutFeatures {
    pub fn new() -> Self {
        Self {
            layout_x: 0.0,
            layout_y: 0.0,
            layout_z: 0.0,
            transform_x: 0.0,
            transform_y: 0.0,
            transform_z: 0.0,
            layout_width: 0.0,
            layout_rotation_x: 0.0,
            layout_rotation_y: 0.0,
            layout_rotation_z: 0.0,
            layout_scale_x: 1.0,
            layout_scale_y: 1.0,
            layout_scale_z: 1.0,
            is_3d: false,
            mirror: false,
            stretch_x: 1.0,
            stretch_y: 1.0,
        }
    }

    /// 显式指定 `is3D` 状态（原接口只有 getter，Rust 侧供宿主/测试设置）。
    pub fn set_is_3d(&mut self, value: bool) {
        self.is_3d = value;
    }
}

impl IAssetLayoutFeatures for AdvancedLayoutFeatures {
    fn layout_x(&self) -> f64 {
        self.layout_x
    }
    fn set_layout_x(&mut self, value: f64) {
        self.layout_x = value;
    }
    fn layout_y(&self) -> f64 {
        self.layout_y
    }
    fn set_layout_y(&mut self, value: f64) {
        self.layout_y = value;
    }
    fn layout_z(&self) -> f64 {
        self.layout_z
    }
    fn set_layout_z(&mut self, value: f64) {
        self.layout_z = value;
        if value != 0.0 {
            self.is_3d = true;
        }
    }

    fn transform_x(&self) -> f64 {
        self.transform_x
    }
    fn set_transform_x(&mut self, value: f64) {
        self.transform_x = value;
    }
    fn transform_y(&self) -> f64 {
        self.transform_y
    }
    fn set_transform_y(&mut self, value: f64) {
        self.transform_y = value;
    }
    fn transform_z(&self) -> f64 {
        self.transform_z
    }
    fn set_transform_z(&mut self, value: f64) {
        self.transform_z = value;
    }

    fn layout_width(&self) -> f64 {
        self.layout_width
    }
    fn set_layout_width(&mut self, value: f64) {
        self.layout_width = value;
    }

    fn layout_rotation_x(&self) -> f64 {
        self.layout_rotation_x
    }
    fn set_layout_rotation_x(&mut self, value: f64) {
        self.layout_rotation_x = value;
        if value != 0.0 {
            self.is_3d = true;
        }
    }
    fn layout_rotation_y(&self) -> f64 {
        self.layout_rotation_y
    }
    fn set_layout_rotation_y(&mut self, value: f64) {
        self.layout_rotation_y = value;
        if value != 0.0 {
            self.is_3d = true;
        }
    }
    fn layout_rotation_z(&self) -> f64 {
        self.layout_rotation_z
    }
    fn set_layout_rotation_z(&mut self, value: f64) {
        self.layout_rotation_z = value;
    }

    fn layout_scale_x(&self) -> f64 {
        self.layout_scale_x
    }
    fn set_layout_scale_x(&mut self, value: f64) {
        self.layout_scale_x = value;
    }
    fn layout_scale_y(&self) -> f64 {
        self.layout_scale_y
    }
    fn set_layout_scale_y(&mut self, value: f64) {
        self.layout_scale_y = value;
    }
    fn layout_scale_z(&self) -> f64 {
        self.layout_scale_z
    }
    fn set_layout_scale_z(&mut self, value: f64) {
        self.layout_scale_z = value;
        if value != 1.0 {
            self.is_3d = true;
        }
    }

    fn layout_matrix(&self) -> Matrix {
        self.computed_matrix()
    }

    fn set_layout_matrix(&mut self, value: Matrix) {
        let det = value.a * value.d - value.b * value.c;
        let mirror = det < 0.0;
        // 镜像时 (a, b) 被取反：旋转需用 (-a, -b) 还原，避免得到 +180° 偏差。
        let rot_deg = if mirror {
            (-value.b).atan2(-value.a)
        } else {
            value.b.atan2(value.a)
        }
        .to_degrees();
        let sx = (value.a * value.a + value.b * value.b).sqrt();
        let sy = (value.c * value.c + value.d * value.d).sqrt();
        self.mirror = mirror;
        self.layout_x = value.tx - self.transform_x;
        self.layout_y = value.ty - self.transform_y;
        self.layout_z = 0.0;
        self.layout_rotation_x = 0.0;
        self.layout_rotation_y = 0.0;
        self.layout_rotation_z = if value.a == 0.0 && value.b == 0.0 { 0.0 } else { rot_deg };
        self.layout_scale_x = if self.stretch_x != 0.0 { sx / self.stretch_x } else { sx };
        self.layout_scale_y = if self.stretch_y != 0.0 { sy / self.stretch_y } else { sy };
        self.layout_scale_z = 1.0;
        self.is_3d = false;
    }

    fn layout_matrix3d(&self) -> Matrix3D {
        self.computed_matrix3d()
    }

    fn set_layout_matrix3d(&mut self, value: Matrix3D) {
        let d = value.decompose_euler();
        self.mirror = d.scale_x < 0.0;
        self.layout_x = d.x - self.transform_x;
        self.layout_y = d.y - self.transform_y;
        self.layout_z = d.z - self.transform_z;
        self.layout_rotation_x = d.rotation_x;
        self.layout_rotation_y = d.rotation_y;
        self.layout_rotation_z = d.rotation_z;
        let sx = d.scale_x.abs();
        let sy = d.scale_y.abs();
        self.layout_scale_x = if self.stretch_x != 0.0 { sx / self.stretch_x } else { sx };
        self.layout_scale_y = if self.stretch_y != 0.0 { sy / self.stretch_y } else { sy };
        self.layout_scale_z = d.scale_z.abs();
        self.is_3d = true;
    }

    fn is_3d(&self) -> bool {
        self.is_3d
    }
    fn layout_is_3d(&self) -> bool {
        self.is_3d
    }

    fn mirror(&self) -> bool {
        self.mirror
    }
    fn set_mirror(&mut self, value: bool) {
        self.mirror = value;
    }

    fn stretch_x(&self) -> f64 {
        self.stretch_x
    }
    fn set_stretch_x(&mut self, value: f64) {
        self.stretch_x = value;
    }
    fn stretch_y(&self) -> f64 {
        self.stretch_y
    }
    fn set_stretch_y(&mut self, value: f64) {
        self.stretch_y = value;
    }

    fn computed_matrix(&self) -> Matrix {
        if self.is_3d {
            return self.computed_matrix3d().to_2d_matrix();
        }
        let mut m = Matrix::identity();
        if self.mirror {
            m.scale(-1.0, 1.0);
        }
        m.scale(
            self.layout_scale_x * self.stretch_x,
            self.layout_scale_y * self.stretch_y,
        );
        m.rotate(self.layout_rotation_z.to_radians());
        m.translate(
            self.layout_x + self.transform_x,
            self.layout_y + self.transform_y,
        );
        m
    }

    fn computed_matrix3d(&self) -> Matrix3D {
        let sx = self.layout_scale_x
            * self.stretch_x
            * if self.mirror { -1.0 } else { 1.0 };
        let sy = self.layout_scale_y * self.stretch_y;
        Matrix3D::from_trs(
            self.layout_x + self.transform_x,
            self.layout_y + self.transform_y,
            self.layout_z + self.transform_z,
            self.layout_rotation_x,
            self.layout_rotation_y,
            self.layout_rotation_z,
            sx,
            sy,
            self.layout_scale_z,
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::flash::{Matrix, Matrix3D, Point};

    fn approx(a: f64, b: f64) {
        assert!((a - b).abs() < 1e-9, "expected {b}, got {a}");
    }

    fn approx_matrix(a: &Matrix, b: &Matrix) {
        approx(a.a, b.a);
        approx(a.b, b.b);
        approx(a.c, b.c);
        approx(a.d, b.d);
        approx(a.tx, b.tx);
        approx(a.ty, b.ty);
    }

    #[test]
    fn defaults() {
        let lf = AdvancedLayoutFeatures::new();
        assert_eq!(lf.layout_x(), 0.0);
        assert_eq!(lf.layout_y(), 0.0);
        assert_eq!(lf.layout_z(), 0.0);
        assert_eq!(lf.transform_x(), 0.0);
        assert_eq!(lf.transform_y(), 0.0);
        assert_eq!(lf.transform_z(), 0.0);
        assert_eq!(lf.layout_width(), 0.0);
        assert_eq!(lf.layout_rotation_x(), 0.0);
        assert_eq!(lf.layout_rotation_y(), 0.0);
        assert_eq!(lf.layout_rotation_z(), 0.0);
        assert_eq!(lf.layout_scale_x(), 1.0);
        assert_eq!(lf.layout_scale_y(), 1.0);
        assert_eq!(lf.layout_scale_z(), 1.0);
        assert_eq!(lf.stretch_x(), 1.0);
        assert_eq!(lf.stretch_y(), 1.0);
        assert!(!lf.is_3d());
        assert!(!lf.layout_is_3d());
        assert!(!lf.mirror());
        assert_eq!(lf.computed_matrix(), Matrix::identity());
    }

    #[test]
    fn computed_matrix_translation_rotation_scale() {
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_x(10.0);
        lf.set_layout_y(20.0);
        lf.set_layout_scale_x(2.0);
        lf.set_layout_scale_y(3.0);
        lf.set_layout_rotation_z(90.0);

        let m = lf.computed_matrix();
        let origin = m.transform_point(Point::new(0.0, 0.0));
        approx(origin.x, 10.0);
        approx(origin.y, 20.0);
        // 局部 (1,0) -> 缩放 (2,0) -> 旋转 90° (0,2) -> 平移 (10,22)
        let p = m.transform_point(Point::new(1.0, 0.0));
        approx(p.x, 10.0);
        approx(p.y, 22.0);
        // 局部 (0,1) -> 缩放 (0,3) -> 旋转 (-3,0) -> 平移 (7,20)
        let q = m.transform_point(Point::new(0.0, 1.0));
        approx(q.x, 7.0);
        approx(q.y, 20.0);
    }

    #[test]
    fn transform_offsets_and_stretch() {
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_x(5.0);
        lf.set_transform_x(2.0);
        lf.set_transform_y(-3.0);
        lf.set_stretch_x(2.0);
        lf.set_stretch_y(4.0);
        let m = lf.computed_matrix();
        // 平移 = layout + transform；缩放 = layoutScale * stretch。
        assert_eq!((m.tx, m.ty), (7.0, -3.0));
        approx(m.a, 2.0);
        approx(m.d, 4.0);

        let m3 = lf.computed_matrix3d();
        assert_eq!(m3.raw[12], 7.0);
        assert_eq!(m3.raw[13], -3.0);
        assert_eq!(m3.raw[0], 2.0);
        assert_eq!(m3.raw[5], 4.0);
    }

    #[test]
    fn mirror_negates_x() {
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_x(10.0);
        lf.set_layout_scale_x(2.0);
        lf.set_mirror(true);
        let m = lf.computed_matrix();
        approx(m.a, -2.0);
        approx(m.d, 1.0);
        // 原点仍在 layoutX，正方向翻转。
        let p = m.transform_point(Point::new(1.0, 0.0));
        approx(p.x, 8.0);
        // 3D 矩阵中 mirror 也折叠进 scaleX。
        let m3 = lf.computed_matrix3d();
        approx(m3.raw[0], -2.0);
    }

    #[test]
    fn is3d_derivation_and_projection() {
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_z(5.0);
        assert!(lf.is_3d());
        assert!(lf.layout_is_3d());
        let m3 = lf.computed_matrix3d();
        assert_eq!(m3.raw[14], 5.0);
        // 3D 模式下 computedMatrix 是 matrix3D 的 2D 投影。
        approx_matrix(&lf.computed_matrix(), &m3.to_2d_matrix());

        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_rotation_y(90.0);
        assert!(lf.is_3d());
        // 绕 Y 轴 90°：局部 x 轴指向 -z。
        let v = lf
            .computed_matrix3d()
            .transform_vector(crate::flash::Vector3D::new(1.0, 0.0, 0.0));
        approx(v.x, 0.0);
        approx(v.y, 0.0);
        approx(v.z, -1.0);

        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_scale_z(2.0);
        assert!(lf.is_3d());

        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_is_3d(true);
        assert!(lf.is_3d());
    }

    #[test]
    fn layout_matrix_setter_decomposes() {
        let mut m = Matrix::identity();
        m.scale(2.0, 3.0);
        m.rotate(30.0_f64.to_radians());
        m.translate(10.0, 20.0);
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_matrix(m);
        assert!(!lf.is_3d());
        assert!(!lf.mirror());
        approx(lf.layout_x(), 10.0);
        approx(lf.layout_y(), 20.0);
        approx(lf.layout_rotation_z(), 30.0);
        approx(lf.layout_scale_x(), 2.0);
        approx(lf.layout_scale_y(), 3.0);
        approx_matrix(&lf.layout_matrix(), &m);
    }

    #[test]
    fn layout_matrix_setter_with_mirror_roundtrips() {
        let mut m = Matrix::identity();
        m.scale(-2.0, 3.0);
        m.rotate(30.0_f64.to_radians());
        m.translate(5.0, 6.0);
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_matrix(m);
        assert!(lf.mirror());
        approx(lf.layout_x(), 5.0);
        approx(lf.layout_y(), 6.0);
        approx(lf.layout_rotation_z(), 30.0);
        approx(lf.layout_scale_x(), 2.0);
        approx(lf.layout_scale_y(), 3.0);
        approx_matrix(&lf.computed_matrix(), &m);
    }

    #[test]
    fn layout_matrix_accounts_for_transform_offset_and_stretch() {
        let mut m = Matrix::identity();
        m.scale(4.0, 6.0);
        m.translate(12.0, 14.0);
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_transform_x(2.0);
        lf.set_transform_y(4.0);
        lf.set_stretch_x(2.0);
        lf.set_stretch_y(3.0);
        lf.set_layout_matrix(m);
        approx(lf.layout_x(), 10.0);
        approx(lf.layout_y(), 10.0);
        approx(lf.layout_scale_x(), 2.0);
        approx(lf.layout_scale_y(), 2.0);
        approx_matrix(&lf.computed_matrix(), &m);
    }

    #[test]
    fn layout_matrix_setter_exits_3d() {
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_rotation_y(45.0);
        lf.set_layout_scale_z(2.0);
        lf.set_layout_z(5.0);
        lf.set_layout_scale_x(2.0);
        lf.set_layout_scale_y(3.0);
        lf.set_layout_matrix(Matrix::new(2.0, 0.0, 0.0, 3.0, 1.0, 2.0));
        assert!(!lf.is_3d());
        assert_eq!(lf.layout_rotation_x(), 0.0);
        assert_eq!(lf.layout_rotation_y(), 0.0);
        assert_eq!(lf.layout_scale_z(), 1.0);
        assert_eq!(lf.layout_z(), 0.0);
    }

    #[test]
    fn layout_matrix3d_roundtrip() {
        let m = Matrix3D::from_trs(10.0, 20.0, 30.0, 15.0, 25.0, 35.0, 2.0, 3.0, 4.0);
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_matrix3d(m);
        assert!(lf.is_3d());
        assert!(!lf.mirror());
        approx(lf.layout_x(), 10.0);
        approx(lf.layout_y(), 20.0);
        approx(lf.layout_z(), 30.0);
        approx(lf.layout_rotation_x(), 15.0);
        approx(lf.layout_rotation_y(), 25.0);
        approx(lf.layout_rotation_z(), 35.0);
        approx(lf.layout_scale_x(), 2.0);
        approx(lf.layout_scale_y(), 3.0);
        approx(lf.layout_scale_z(), 4.0);
        let out = lf.computed_matrix3d();
        for i in 0..16 {
            assert!((out.raw[i] - m.raw[i]).abs() < 1e-9, "raw[{i}]");
        }
    }

    #[test]
    fn layout_matrix3d_mirror_roundtrip() {
        let m = Matrix3D::from_trs(0.0, 0.0, 0.0, 0.0, 0.0, 20.0, -2.0, 3.0, 4.0);
        let mut lf = AdvancedLayoutFeatures::new();
        lf.set_layout_matrix3d(m);
        assert!(lf.mirror());
        approx(lf.layout_scale_x(), 2.0);
        approx(lf.layout_rotation_z(), 20.0);
        let out = lf.computed_matrix3d();
        for i in 0..16 {
            assert!((out.raw[i] - m.raw[i]).abs() < 1e-9, "raw[{i}]");
        }
    }
}
