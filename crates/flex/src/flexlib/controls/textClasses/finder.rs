//! 文本查找/边界实现（对应 flexlib.controls.textClasses.Finder / StringBoundaries）。

use std::ops::Range;

/// 文本查找器（对应 `Finder`）：维护当前文本与光标位置。
pub struct Finder {
    pub text: String,
    pub carat: usize,
}

impl Finder {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), carat: 0 }
    }

    /// 设置光标位置（Legacy `setCarat`）。
    pub fn set_carat(&mut self, pos: usize) {
        self.carat = pos.min(self.text.len());
    }

    /// 全部匹配的起始索引（Legacy `indexesOf`）。
    pub fn indexes_of(&self, needle: &str, case_sensitive: bool) -> Vec<usize> {
        Self::find_all(&self.text, needle, case_sensitive)
            .into_iter()
            .map(|r| r.start)
            .collect()
    }

    /// 从光标起查找下一个匹配，命中时推进光标（Legacy `findNext`）。
    pub fn find_next(&mut self, needle: &str, case_sensitive: bool) -> Option<usize> {
        let found = Self::find_next_from(&self.text, needle, self.carat, case_sensitive);
        match found {
            Some(r) => {
                self.carat = r.end;
                Some(r.start)
            }
            None => None,
        }
    }

    /// 从光标起向前查找上一个匹配（Legacy `findPrevious`）。
    pub fn find_previous(&mut self, needle: &str, case_sensitive: bool) -> Option<usize> {
        if needle.is_empty() {
            return None;
        }
        let (h, n) = if case_sensitive {
            (self.text.clone(), needle.to_string())
        } else {
            (self.text.to_lowercase(), needle.to_lowercase())
        };
        let mut found: Option<Range<usize>> = None;
        let mut from = 0usize;
        while let Some(r) = Self::find_next_from(&h, &n, from, true) {
            if r.start >= self.carat {
                break;
            }
            from = r.end;
            found = Some(r);
            if from >= h.len() {
                break;
            }
        }
        match found {
            Some(r) => {
                self.carat = r.start;
                Some(r.start)
            }
            None => None,
        }
    }

    /// 在 `haystack` 中从字节位置 `from` 起查找 `needle`，返回匹配区间。
    pub fn find_next_from(
        haystack: &str,
        needle: &str,
        from: usize,
        case_sensitive: bool,
    ) -> Option<Range<usize>> {
        if needle.is_empty() || from > haystack.len() {
            return None;
        }
        let (h, n) = if case_sensitive {
            (haystack.to_string(), needle.to_string())
        } else {
            (haystack.to_lowercase(), needle.to_lowercase())
        };
        let hay = &h[from.min(h.len())..];
        hay.find(&n).map(|i| (i + from)..(i + from + n.len()))
    }

    /// 查找全部匹配区间（不重叠）。
    pub fn find_all(haystack: &str, needle: &str, case_sensitive: bool) -> Vec<Range<usize>> {
        let mut out = Vec::new();
        if needle.is_empty() {
            return out;
        }
        let mut from = 0usize;
        while let Some(r) = Self::find_next_from(haystack, needle, from, case_sensitive) {
            let end = r.end;
            out.push(r);
            from = end;
            if from >= haystack.len() {
                break;
            }
        }
        out
    }
}

/// StringBoundaries：单词边界与字符矩形（对应 `StringBoundaries`）。
pub struct StringBoundaries;

impl StringBoundaries {
    pub const X_CORRECTION: f32 = 0.0;
    pub const Y_CORRECTION: f32 = 0.0;

    pub fn word_at(text: &str, pos: usize) -> Range<usize> {
        let bytes = text.as_bytes();
        let pos = pos.min(bytes.len());
        let is_word = |b: u8| b.is_ascii_alphanumeric() || b == b'_';
        let mut start = pos;
        while start > 0 && is_word(bytes[start - 1]) {
            start -= 1;
        }
        let mut end = pos;
        while end < bytes.len() && is_word(bytes[end]) {
            end += 1;
        }
        start..end
    }

    pub fn is_multiline(text: &str) -> bool {
        text.contains('\n')
    }

    /// 区间内每个字符的矩形 `(x, y, width, height)`，按 6px 宽、12px 高估算。
    pub fn char_rectangles(text: &str, start: usize, end: usize) -> Vec<(f32, f32, f32, f32)> {
        let start = start.min(text.len());
        let end = end.min(text.len());
        if end <= start {
            return Vec::new();
        }
        let mut rects = Vec::new();
        let mut x = 0.0f32;
        for (i, ch) in text.char_indices() {
            let w = if ch == '\n' { 0.0 } else { 6.0 };
            if i >= start && i < end {
                rects.push((x, 0.0, w, 12.0));
            }
            if ch == '\n' {
                x = 0.0;
            } else {
                x += w;
            }
        }
        rects
    }

    /// 区间是否与视口 `[view_start, view_end)` 相交。
    pub fn is_visible(start: usize, end: usize, view_start: usize, view_end: usize) -> bool {
        start < view_end && end > view_start
    }
}