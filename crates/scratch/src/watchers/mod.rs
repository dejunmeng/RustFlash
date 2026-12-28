//! `watchers/` 目录的 Rust 移植：舞台监视器（变量读数、滑块、列表监视器）。
//!
//! 原版这些类都是 `flash.display.Sprite` 子类，由 Flash 负责文本测量与矢量绘制。
//! 本 crate 没有 Flash 渲染层，因此：
//! - 几何/布局/状态/JSON 序列化/交互计算按 AS3 逐条移植；
//! - 文本宽高用确定性的近似度量 [`approx_text_width`] / [`approx_text_height`]，
//!   用于 `fixLayout` 与滑块位置计算（不依赖系统字体）。
//!
//! 对应 AS3 文件：`Watcher.as`、`WatcherFrame.as`、`WatcherReadout.as`、
//! `ListCell.as`、`ListWatcher.as`。

pub mod list_cell;
pub mod list_watcher;
pub mod watcher;
pub mod watcher_frame;
pub mod watcher_readout;

pub use list_cell::ListCell;
pub use list_watcher::ListWatcher;
pub use watcher::{
    Watcher, WatcherMenuAction, LARGE_MODE, NORMAL_MODE, PRECISION, SLIDER_MODE, TEXT_MODE,
};
pub use watcher_frame::WatcherFrame;
pub use watcher_readout::WatcherReadout;

/// AS3 文本度量的确定性近似：字号 * 0.6 / 字符（粗体再加 0.05）。
/// 仅用于布局尺寸，不用于渲染。
pub fn approx_text_width(text: &str, font_size: i32, bold: bool) -> i32 {
    let factor = if bold { 0.65 } else { 0.6 };
    (text.chars().count() as f64 * font_size as f64 * factor).ceil() as i32
}

/// AS3 文本高度的确定性近似：字号 * 1.2 向上取整。
pub fn approx_text_height(font_size: i32) -> i32 {
    (font_size as f64 * 1.2).ceil() as i32
}
