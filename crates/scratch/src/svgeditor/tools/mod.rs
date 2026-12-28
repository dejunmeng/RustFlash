//! `svgeditor/tools/` 的 Rust 移植：路径绘制/编辑、矩形、椭圆、文字、克隆与
//! 选择转换工具的纯数据实现。
//!
//! 原版工具由 Flash 鼠标事件驱动并直接操作 `DisplayObject`/`Graphics`；Rust
//! 侧把鼠标事件化为显式坐标参数，绘制结果写入 `SVGElement`/`SVGShape` 数据。

pub mod ellipse_tool;
pub mod path_control_point;
pub mod path_edit_tool;
pub mod path_tool;
pub mod rectangle_tool;
pub mod svg_tool;
pub mod svg_edit_tool;
pub mod svg_create_tool;
pub mod clone_tool;
pub mod eye_dropper_tool;
pub mod paint_bucket_tool;
pub mod text_tool;
pub mod object_transformer;

pub use ellipse_tool::EllipseTool;
pub use path_control_point::PathControlPoint;
pub use path_edit_tool::PathEditTool;
pub use path_tool::PathTool;
pub use rectangle_tool::RectangleTool;
pub use svg_tool::SVGTool;
pub use svg_edit_tool::SVGEditTool;
pub use svg_create_tool::SVGCreateTool;
pub use clone_tool::CloneTool;
pub use eye_dropper_tool::EyeDropperTool;
pub use paint_bucket_tool::PaintBucketTool;
pub use text_tool::TextTool;
pub use object_transformer::ObjectTransformer;
