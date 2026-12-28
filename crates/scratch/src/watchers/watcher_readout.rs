//! `WatcherReadout.as` 的 Rust 移植（变量读数框）。

use crate::specs;
use crate::watchers::{approx_text_width, WatcherFrame};

#[derive(Clone, Debug)]
pub struct WatcherReadout {
    pub frame: WatcherFrame,
    pub contents: String,
    pub is_large: bool,
    /// 原版 TextField 的几何（保留供布局断言/渲染层使用）。
    pub tf_x: i32,
    pub tf_y: i32,
    pub tf_width: i32,
    pub tf_height: i32,
}

impl Default for WatcherReadout {
    fn default() -> Self {
        Self::new()
    }
}

impl WatcherReadout {
    pub fn new() -> Self {
        let mut r = Self {
            frame: WatcherFrame::new(16777215, specs::VARIABLE_COLOR, 8, true, 1),
            contents: String::new(),
            is_large: false,
            tf_x: 0,
            tf_y: -1,
            tf_width: 40,
            tf_height: 14,
        };
        r.be_large(false);
        r
    }

    pub fn get_color(&self) -> i32 {
        self.frame.get_color()
    }

    pub fn set_color(&mut self, color: i32) {
        self.frame.set_color(color);
    }

    pub fn get_contents(&self) -> String {
        self.contents.clone()
    }

    /// 对应 `setContents`：相同文本直接返回，否则更新并 `fixLayout`。
    pub fn set_contents(&mut self, text: &str) {
        if text == self.contents {
            return;
        }
        self.contents = text.to_string();
        self.fix_layout();
    }

    pub fn be_large(&mut self, large: bool) {
        self.is_large = large;
        self.fix_layout();
    }

    pub fn fix_layout(&mut self) {
        let min_w = if self.is_large { 48 } else { 40 };
        let h = if self.is_large { 20 } else { 14 };
        let pad = if self.is_large { 12 } else { 5 };
        let font_size = if self.is_large { 15 } else { 10 };
        let text_w = approx_text_width(&self.contents, font_size, true);
        let w = min_w.max(text_w + pad);
        self.tf_width = w;
        self.tf_height = h;
        self.tf_y = if self.is_large { 0 } else { -1 };
        if w != self.frame.w || h != self.frame.h {
            self.frame.set_width_height(w, h);
        }
    }

    pub fn width(&self) -> i32 {
        self.frame.w
    }
    pub fn height(&self) -> i32 {
        self.frame.h
    }
}
