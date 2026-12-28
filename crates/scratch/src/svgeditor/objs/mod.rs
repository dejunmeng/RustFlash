//! `svgeditor/objs/` 的 Rust 移植：可编辑 SVG 对象抽象与四种具体对象。

use crate::flash::{BitmapData, Matrix, Point};
use crate::svgutils::SvgElement;

pub mod editable;
pub mod path_draw_context;
pub mod svg_bitmap;
pub mod svg_group;
pub mod svg_shape;
pub mod svg_text_field;

pub use editable::SvgEditable;
pub use path_draw_context::{BezierCurve, PathDrawContext};
pub use svg_bitmap::SVGBitmap;
pub use svg_group::SVGGroup;
pub use svg_shape::SVGShape;
pub use svg_text_field::SVGTextField;

/// AS3 中 `ISVGEditable` 接口的 Rust 版本：统一四类可编辑对象的操作。
pub trait ISVGEditable: SvgEditable {}
impl<T: SvgEditable> ISVGEditable for T {}

/// 便捷类型：SVG 点（原版 `flash.geom.Point`）。
pub type SvgPoint = Point;
/// 便捷类型：变换矩阵。
pub type SvgMatrix = Matrix;
/// 便捷类型：位图数据。
pub type SvgBitmapData = BitmapData;
/// 便捷类型：元素。
pub type SvgNode = SvgElement;
