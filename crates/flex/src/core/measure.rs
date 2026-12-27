//! 文本测量抽象与首批近似实现。

use super::types::{Px, Size};

pub trait TextMeasurer {
    fn measure(&self, text: &str, font_size: Px) -> Size;
    fn line_height(&self, font_size: Px) -> Px {
        font_size * 1.2
    }
}

/// 无字体资源时的近似度量（advance≈0.55em，行高≈1.2em，按 \n 分行）。
#[derive(Clone, Copy, Debug)]
pub struct SimpleFontMetrics;

impl TextMeasurer for SimpleFontMetrics {
    fn measure(&self, text: &str, font_size: Px) -> Size {
        if text.is_empty() {
            return Size::new(0.0, self.line_height(font_size));
        }
        let nowrap = text.replace('\r', "");
        let mut max_w = 0.0f32;
        let mut lines = 1usize;
        for line in nowrap.split('\n') {
            // CJK 与全角标点按 1em 估算，其余按 0.55em（与内置位图字体一致）。
            let has_wide = line.chars().any(|c| (c as u32) >= 0x2E80);
            let w: Px = if has_wide {
                let units: f32 = line.chars().map(|c| if (c as u32) >= 0x2E80 { 1.0 } else { 0.55 }).sum();
                units * font_size
            } else {
                line.chars().count() as Px * font_size * 0.55
            };
            if w > max_w { max_w = w; }
            lines += 1;
        }
        // split 对单行会返回 1 段，lines 初始 1 使计数多 1，修正：
        let line_count = if nowrap.contains('\n') { lines - 1 } else { 1 };
        let _ = lines;
        Size::new(max_w, line_count as Px * self.line_height(font_size))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn approximate_metrics() {
        let m = SimpleFontMetrics;
        let s = m.measure("abc", 10.0);
        assert!((s.w - 16.5).abs() < 1e-3);
        assert!((s.h - 12.0).abs() < 1e-3);
        let two = m.measure("a\nb", 10.0);
        assert!((two.h - 24.0).abs() < 1e-3);
        assert_eq!(m.measure("", 10.0).w, 0.0);
        let cjk = m.measure("解码abc", 10.0);
        assert!((cjk.w - 36.5).abs() < 1e-2, "cjk width {}", cjk.w);
    }
}
