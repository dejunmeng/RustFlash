//! `uiwidgets/` 目录的 Rust 移植（渐进式）。
//!
//! 当前提供声音编辑器与基础控件所需的最小模型：
//! - [`Scrollbar`]：位置/滑块比例与拖动几何（不依赖 Flash `Shape`）；
//! - [`IconButton`]：按钮状态机（无位图资源，宽度由调用方/默认值指定）。

pub mod block_color_editor;
pub mod button;
pub mod dialog_box;
pub mod cursor_tool;
pub mod editable_label;
pub mod icon_button;
pub mod menu;
pub mod menu_item;
pub mod scroll_frame;
pub mod scroll_frame_contents;
pub mod scrollbar;
pub mod scripts_pane;
pub mod variable_settings;

pub use block_color_editor::{BlockColorEditor, EditorLabel};
pub use button::{Button, ButtonColor, ButtonContent};
pub use dialog_box::{DialogBox, DialogLabel, DialogTextField, DialogValue, DialogWidget};
pub use cursor_tool::{CursorTool, ToolCursor};
pub use editable_label::{EditableLabel, EditableTextField};
pub use icon_button::IconButton;
pub use menu::{Menu, MenuShadowFilter};
pub use menu_item::MenuItem;
pub use scroll_frame::{ScrollFrame, ScrollFrameShadowFilter};
pub use scroll_frame_contents::{FrameChild, FrameFill, ScrollFrameContents};
pub use scrollbar::Scrollbar;
pub use scripts_pane::ScriptsPane;
pub use variable_settings::{SettingsLabel, VariableSettings};
