//! RustFlash FlexUI Designer：可视化 FlexUI 编辑器核心 crate。
//!
//! 结构：
//! - [`catalog`]：可拖放组件目录（flexlib 控件/容器 + 常用 MX 控件/容器）。
//! - [`model`]：设计文档模型（绝对定位的组件、属性、文档设置）。
//! - [`mxml`]：设计文档与 MXML 文本之间的双向序列化。
//! - [`preview`]：调用 `rustflash-flex` 的真实组件树 + CPU 光栅器绘制舞台预览。
//! - [`session`]：交互会话（选择、拖拽、8 向缩放、属性编辑、撤销/重做）。
//! - [`wasm`]：`web/flex_designer.html` 使用的 `rf_designer_*` C-ABI 导出。

pub mod catalog;
pub mod json;
pub mod model;
pub mod mxml;
pub mod preview;
pub mod session;
pub mod wasm;

pub use catalog::{find as find_component, CatalogEntry, CATALOG};
pub use model::{DesignerDoc, ScriptBlock, Widget};
pub use preview::{render_preview, PreviewFrame};
pub use session::{Designer, Handle};
