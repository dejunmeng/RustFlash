//! 最小 `flash.*` 运行时垫片。
//!
//! 只包含本 crate 移植的 `mx.*` 类直接依赖的类型：
//! - `flash.geom`：`Point` / `Vector3D` / `Rectangle` / `Matrix` / `Matrix3D` / `Transform`
//! - `flash.display`：`BitmapData` / `DisplayObjectBase` / `DisplayObjectSnapshot`
//! - `flash.text`：`Font`
//! - `flash.utils`：`ByteArray`

pub mod display;
pub mod geom;
pub mod text;
pub mod utils;

pub use display::{
    AccessibilityProperties, BitmapData, DisplayObjectBase, DisplayObjectSnapshot,
    FilterPlaceholder, LoaderInfo,
};
pub use geom::{Decomposed3D, Matrix, Matrix3D, Point, Rectangle, Transform, Vector3D};
pub use text::Font;
pub use utils::ByteArray;
