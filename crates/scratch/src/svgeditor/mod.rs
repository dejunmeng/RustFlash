//! `svgeditor/` 目录的 Rust 移植（SVG 造型编辑器数据层）。
//!
//! 原版是运行在 Flash 舞台上的交互编辑器；本 crate 没有 `DisplayObject` 树与
//! `Graphics` 光栅器，因此：
//! - `SVGShape`/`SVGBitmap`/`SVGTextField`/`SVGGroup` 保留元素、矩阵与重绘结果
//!   数据（`PathDrawContext`、`SvgRenderedPath`、`SvgImageDraw`、`SvgTextDraw`）；
//! - `DashDrawer` 用纯位图/填充多边形记录虚线填充；
//! - 选择与工具（`Selection`、`tools/*`）用几何/数据操作实现，不依赖真实鼠标事件。

pub mod dash_drawer;
pub mod objs;
pub mod renderer;
pub mod selection;
pub mod shape_properties;
pub mod shape_property_ui;
pub mod svg_edit;
pub mod tools;

pub use dash_drawer::{DashDrawer, DashFill};
pub use renderer::{render_element_to_editable, Renderer, RenderedSprite};
pub use selection::{GlobalBoundingPoints, Selection, SelectionZOrder};
pub use shape_properties::ShapeProperties;
pub use shape_property_ui::ShapePropertyUI;
pub use svg_edit::{SvgEdit, ToolInstance, SVGEdit};
