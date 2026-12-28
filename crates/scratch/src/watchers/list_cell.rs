//! `ListCell.as` 的 Rust 移植（列表单元格，文本输入框 + 圆角框）。

use crate::specs;
use crate::watchers::{approx_text_height, WatcherFrame};

#[derive(Clone, Debug)]
pub struct ListCell {
    pub tf_text: String,
    pub tf_editable: bool,
    pub tf_width: i32,
    pub tf_height: i32,
    pub tf_x: i32,
    pub tf_y: i32,
    pub frame: WatcherFrame,
}

impl ListCell {
    /// 对应 `new ListCell(text, width, changeHandler, focusHandler)`。
    pub fn new(text: &str, width: i32) -> Self {
        let mut cell = Self {
            tf_text: String::new(),
            tf_editable: true,
            tf_width: 0,
            tf_height: 0,
            tf_x: 3,
            tf_y: 1,
            frame: WatcherFrame::new(16777215, specs::LIST_COLOR, 6, true, 1),
        };
        cell.set_text(text, width);
        cell
    }

    pub fn set_text(&mut self, text: &str, width: i32) {
        self.tf_text = text.to_string();
        self.set_width(if width > 0 { width } else { self.frame.w });
    }

    pub fn set_editable(&mut self, editable: bool) {
        self.tf_editable = editable;
    }

    pub fn set_width(&mut self, width: i32) {
        let w = width.max(15);
        self.tf_width = w;
        // updateContents 用 `cell.height` 布局；原版 TextField 高度取决于换行。
        let text_height = estimate_wrapped_height(&self.tf_text, w, 11);
        self.tf_height = text_height;
        self.frame.set_width_height(w, (text_height + 7).max(20));
    }

    pub fn frame_height(&self) -> i32 {
        self.frame.h
    }
}

/// 按可用宽度估算自动换行后的文本高度（每行上空；至少一行）。
fn estimate_wrapped_height(text: &str, width: i32, font_size: i32) -> i32 {
    let char_w = (font_size as f64 * 0.65).ceil() as i32;
    let max_chars = (width.max(1) / char_w.max(1)).max(1) as usize;
    let mut lines = 0usize;
    for part in text.split('\n') {
        let n = part.chars().count();
        lines += if n == 0 { 1 } else { (n + max_chars - 1) / max_chars };
    }
    let line_h = approx_text_height(font_size);
    (lines as i32).max(1) * line_h
}
