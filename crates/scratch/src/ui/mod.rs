//! `ui/` 目录的 Rust 移植（Scratch 2.0 主界面部件）。
//!
//! 当前已移植基础部件 `parts::UIPart`；其余部件（TopBarPart/StagePart/
//! LibraryPart 等）与媒体面板将按阶段补齐。无 Flash 显示树，布局/几何/状态
//! 用数据模型表达。

pub mod block_palette;
pub mod load_progress;
pub mod palette_selector;
pub mod palette_selector_item;
pub mod procedure_spec_editor;
pub mod media;
pub mod parts;
pub mod sprite_thumbnail;

pub use procedure_spec_editor::{ProcedureSpecEditor, SpecArg, SpecRowElement, SpecTextField};
