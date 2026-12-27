//! flexlib.controls.Highlighter：文本单词高亮。
//!
//! 对齐 Legacy `Highlighter.as`：`field`/`highlightColor`/`xOffset`/`yOffset`/
//! `bitmap`、`highlightWordInstances`、`highlightNext`、`highlightPrevious`、
//! `reset`。Rust 侧以匹配区间 + 当前命中索引模拟光标导航。

use super::textClasses::Finder;
use crate::core::{
    BuildCtx, Component, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, TextMeasurer,
};
use std::ops::Range;

pub struct Highlighter {
    pub text: String,
    pub search_text: String,
    pub case_sensitive: bool,
    pub matches: Vec<Range<usize>>,
    pub font_size: Px,
    pub highlight_color: u32,
    pub x_offset: Px,
    pub y_offset: Px,
    pub has_bitmap: bool,
    pub current: Option<usize>,
}

impl Highlighter {
    pub fn new() -> Self {
        Self {
            text: String::new(),
            search_text: String::new(),
            case_sensitive: false,
            matches: Vec::new(),
            font_size: 12.0,
            highlight_color: 0xFFFF0000,
            x_offset: 0.0,
            y_offset: 0.0,
            has_bitmap: false,
            current: None,
        }
    }
    pub fn new_for(
        text: impl Into<String>,
        color: u32,
        x_offset: Px,
        y_offset: Px,
    ) -> Self {
        Self {
            text: text.into(),
            highlight_color: color,
            x_offset,
            y_offset,
            ..Self::new()
        }
    }
    pub fn with_text(mut self, text: impl Into<String>) -> Self {
        self.text = text.into();
        self.matches = Finder::find_all(&self.text, &self.search_text, self.case_sensitive);
        self
    }
    pub fn set_search(&mut self, needle: impl Into<String>) {
        self.search_text = needle.into();
        self.recompute();
    }
    pub fn recompute(&mut self) {
        self.matches = Finder::find_all(&self.text, &self.search_text, self.case_sensitive);
        self.current = self.matches.first().map(|_| 0usize);
    }
    pub fn match_count(&self) -> usize {
        self.matches.len()
    }
    pub fn highlights(&self) -> &[Range<usize>] {
        &self.matches
    }
    /// 高亮全部单词实例（Legacy `highlightWordInstances`）。
    pub fn highlight_word_instances(&mut self, word: impl Into<String>, case_sensitive: bool) {
        self.search_text = word.into();
        self.case_sensitive = case_sensitive;
        self.recompute();
    }
    /// 下一个命中（环绕），返回当前命中区间。
    pub fn highlight_next(&mut self, word: impl Into<String>, case_sensitive: bool) -> Option<Range<usize>> {
        let word = word.into();
        if word != self.search_text || case_sensitive != self.case_sensitive {
            self.highlight_word_instances(word, case_sensitive);
        }
        if self.matches.is_empty() {
            return None;
        }
        let next = match self.current {
            Some(i) => (i + 1) % self.matches.len(),
            None => 0,
        };
        self.current = Some(next);
        Some(self.matches[next].clone())
    }
    /// 上一个命中（环绕）。
    pub fn highlight_previous(&mut self, word: impl Into<String>, case_sensitive: bool) -> Option<Range<usize>> {
        let word = word.into();
        if word != self.search_text || case_sensitive != self.case_sensitive {
            self.highlight_word_instances(word, case_sensitive);
        }
        if self.matches.is_empty() {
            return None;
        }
        let prev = match self.current {
            Some(0) | None => self.matches.len() - 1,
            Some(i) => i - 1,
        };
        self.current = Some(prev);
        Some(self.matches[prev].clone())
    }
    pub fn current_match(&self) -> Option<&Range<usize>> {
        self.current.and_then(|i| self.matches.get(i))
    }
    pub fn reset(&mut self) {
        self.matches.clear();
        self.current = None;
        self.has_bitmap = false;
    }
    pub fn clear_all_highlights(&mut self) {
        self.matches.clear();
        self.current = None;
    }
    /// 可见边界：视口 `[start, end)` 内与视口相交的命中区间。
    pub fn highlight_visible_boundaries(&self, view_start: usize, view_end: usize) -> Vec<Range<usize>> {
        self.matches
            .iter()
            .filter(|r| r.start < view_end && r.end > view_start)
            .cloned()
            .collect()
    }
}

impl Default for Highlighter {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Highlighter {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.Highlighter"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.text.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.text.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let ts = SimpleFontMetrics.measure(&self.text, self.font_size);
        Size::new(ts.w, ts.h)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}