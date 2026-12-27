//! `myas3.utils.IntRange`：表示一个正整数的闭区间（`[start, end]`）。
//!
//! 与 AS3 原版的偏差（已修复的原版缺陷）：
//! 原版构造函数的非正数判断会被随后无条件执行的赋值覆盖，导致 `IntRange(-1, 5)`
//! 并不为空；本移植在任一端点非正时直接得到空区间 `(0, 0)`，且 `values()` 对
//! 空区间返回空数组（原版会错误地返回 `[0]`）。

use super::overlap_kind::OverlapKind;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash)]
pub struct IntRange {
    start: i32,
    end: i32,
}

impl IntRange {
    pub fn new(start: i32, end: i32) -> Self {
        if start <= 0 || end <= 0 {
            return Self { start: 0, end: 0 };
        }
        if start > end {
            Self { start: end, end: start }
        } else {
            Self { start, end }
        }
    }

    pub fn start(&self) -> i32 {
        self.start
    }
    pub fn end(&self) -> i32 {
        self.end
    }

    pub fn values(&self) -> Vec<i32> {
        if self.is_empty() {
            return Vec::new();
        }
        (self.start..=self.end).collect()
    }

    pub fn is_empty(&self) -> bool {
        self.start == 0 || self.end == 0
    }

    pub fn contains_value(&self, value: i32) -> bool {
        self.start <= value && self.end >= value
    }

    pub fn contains_range(&self, range: &IntRange) -> bool {
        self.overlapped_with(range) == OverlapKind::INNER
    }

    pub fn overlapped_with(&self, range: &IntRange) -> i32 {
        if range.is_empty() {
            return OverlapKind::NONE;
        }
        if range.end < self.start || range.start > self.end {
            return OverlapKind::NONE;
        }
        if range.start >= self.start && range.end <= self.end {
            return OverlapKind::INNER;
        }
        if range.start < self.start && range.end > self.end {
            return OverlapKind::OUTER;
        }
        if range.start < self.start && range.end < self.end {
            return OverlapKind::LEFT;
        }
        if range.start > self.start && range.end > self.end {
            return OverlapKind::RIGHT;
        }
        OverlapKind::NONE
    }
}

impl std::fmt::Display for IntRange {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        if self.is_empty() {
            return Ok(());
        }
        if self.start == self.end {
            write!(f, "{}", self.start)
        } else {
            write!(f, "{}-{}", self.start, self.end)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalization_and_empty() {
        assert_eq!(IntRange::new(5, 3), IntRange::new(3, 5));
        assert!(IntRange::new(0, 5).is_empty());
        assert!(IntRange::new(-1, 5).is_empty());
        assert_eq!(IntRange::new(0, 5).values(), Vec::<i32>::new());
        assert_eq!(IntRange::new(2, 4).values(), vec![2, 3, 4]);
    }

    #[test]
    fn overlap_kinds() {
        let r = IntRange::new(3, 8);
        assert_eq!(r.overlapped_with(&IntRange::new(4, 6)), OverlapKind::INNER);
        assert_eq!(r.overlapped_with(&IntRange::new(1, 10)), OverlapKind::OUTER);
        assert_eq!(r.overlapped_with(&IntRange::new(1, 5)), OverlapKind::LEFT);
        assert_eq!(r.overlapped_with(&IntRange::new(6, 10)), OverlapKind::RIGHT);
        assert_eq!(r.overlapped_with(&IntRange::new(9, 12)), OverlapKind::NONE);
        assert!(r.contains_range(&IntRange::new(3, 8)));
        assert!(!r.contains_range(&IntRange::new(2, 8)));
    }
}