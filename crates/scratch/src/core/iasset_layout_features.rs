//! `mx.core.IAssetLayoutFeatures`：资产高级布局特性接口。
//!
//! 对应 Flex 4 起引入的布局/3D 变换状态（位置、旋转、缩放、矩阵、镜像）。
//! Rust 侧把 AS3 的 getter/setter 对展开为 `attr()` / `set_attr()` 方法。

use crate::flash::{Matrix, Matrix3D};

pub trait IAssetLayoutFeatures {
    // 布局位置
    fn layout_x(&self) -> f64;
    fn set_layout_x(&mut self, value: f64);
    fn layout_y(&self) -> f64;
    fn set_layout_y(&mut self, value: f64);
    fn layout_z(&self) -> f64;
    fn set_layout_z(&mut self, value: f64);

    // 效果偏移
    fn transform_x(&self) -> f64;
    fn set_transform_x(&mut self, value: f64);
    fn transform_y(&self) -> f64;
    fn set_transform_y(&mut self, value: f64);
    fn transform_z(&self) -> f64;
    fn set_transform_z(&mut self, value: f64);

    fn layout_width(&self) -> f64;
    fn set_layout_width(&mut self, value: f64);

    // 旋转（度）
    fn layout_rotation_x(&self) -> f64;
    fn set_layout_rotation_x(&mut self, value: f64);
    fn layout_rotation_y(&self) -> f64;
    fn set_layout_rotation_y(&mut self, value: f64);
    fn layout_rotation_z(&self) -> f64;
    fn set_layout_rotation_z(&mut self, value: f64);

    // 缩放
    fn layout_scale_x(&self) -> f64;
    fn set_layout_scale_x(&mut self, value: f64);
    fn layout_scale_y(&self) -> f64;
    fn set_layout_scale_y(&mut self, value: f64);
    fn layout_scale_z(&self) -> f64;
    fn set_layout_scale_z(&mut self, value: f64);

    // 矩阵形式（可读写）
    fn layout_matrix(&self) -> Matrix;
    fn set_layout_matrix(&mut self, value: Matrix);
    fn layout_matrix3d(&self) -> Matrix3D;
    fn set_layout_matrix3d(&mut self, value: Matrix3D);

    /// `is3D`（`layoutIs3D` 为同义成员）。
    fn is_3d(&self) -> bool;
    fn layout_is_3d(&self) -> bool;

    /// RTL 镜像开关。
    fn mirror(&self) -> bool;
    fn set_mirror(&mut self, value: bool);

    fn stretch_x(&self) -> f64;
    fn set_stretch_x(&mut self, value: f64);
    fn stretch_y(&self) -> f64;
    fn set_stretch_y(&mut self, value: f64);

    fn computed_matrix(&self) -> Matrix;
    fn computed_matrix3d(&self) -> Matrix3D;
}
