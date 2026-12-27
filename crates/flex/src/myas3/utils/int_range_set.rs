//! `myas3.utils.IntRangeSet`：由多个 [`IntRange`] 构成的有序整数集合，
//! 支持文本解析（`"1-5,8,10-12"`）、增删、差集与 1000 边界切分。
//!
//! 偏差说明：
//! - AS3 构造函数的 `nextBreakValueFunction` 参数被忽略（始终用默认切分）；
//!   本移植保留该参数，`None` 时使用默认的每 1000 切分。
//! - AS3 的 `subRange` 边界处理有缺陷（差集边界包含被删端点）；本移植按
//!   闭区间的正确差集实现：`[s,e] - [rs,re] = [s,rs-1] ∪ [re+1,e]`。

use super::int_range::IntRange;
use crate::myas3::value::parse_number_prefix;

pub type BreakFunction = Box<dyn Fn(i32) -> i32>;

/// 默认切分函数：每跨过一个 1000 的倍数边界就切一刀（原版 `nextBreakValue`）。
pub fn next_break_value(value: i32) -> i32 {
    if value % 1000 == 0 {
        value + 1
    } else {
        (value + 1000) / 1000 * 1000 + 1
    }
}

#[derive(Default)]
pub struct IntRangeSet {
    ranges: Vec<IntRange>,
    next_break: Option<BreakFunction>,
}

impl IntRangeSet {
    /// 用文本解析构造（空文本得到空集合），切分函数缺省为 [`next_break_value`]。
    pub fn new(text: &str) -> Result<Self, String> {
        Self::with_break_function(text, None)
    }

    /// 显式指定切分函数；`None` 表示不切分（合并不受 1000 边界限制）。
    pub fn with_break_function(
        text: &str,
        next_break: Option<BreakFunction>,
    ) -> Result<Self, String> {
        let mut set = Self {
            ranges: Vec::new(),
            next_break: next_break.or(Some(Box::new(next_break_value) as BreakFunction)),
        };
        if !text.trim().is_empty() {
            set.parse(text)?;
        }
        Ok(set)
    }

    /// 由已有的区间列表构造（不切分、不合并，调用方负责顺序）。
    pub fn from_ranges(ranges: Vec<IntRange>) -> Self {
        Self {
            ranges,
            next_break: Some(Box::new(next_break_value) as BreakFunction),
        }
    }

    pub fn values(&self) -> Vec<i32> {
        self.ranges.iter().flat_map(|r| r.values()).collect()
    }

    /// 区间列表的拷贝（AS3 `ObjectUtil.copy` 的对应物）。
    pub fn ranges(&self) -> Vec<IntRange> {
        self.ranges.clone()
    }

    pub fn is_empty(&self) -> bool {
        self.ranges.is_empty()
    }

    pub fn add_value(&mut self, value: i32) {
        self.add_range(IntRange::new(value, value));
    }

    pub fn add_range(&mut self, range: IntRange) {
        if range.is_empty() {
            return;
        }
        if let Some(next_break) = &self.next_break {
            let next = next_break(range.start());
            if next <= range.end() {
                let first = IntRange::new(range.start(), next - 1);
                let second = IntRange::new(next, range.end());
                self.add_no_merge(first);
                self.add_no_merge(second);
                self.merge();
                return;
            }
        }
        self.add_no_merge(range);
        self.merge();
    }

    pub fn add_set(&mut self, another: &IntRangeSet) {
        for range in another.ranges() {
            self.add_range(range);
        }
    }

    fn add_no_merge(&mut self, range: IntRange) {
        if range.is_empty() {
            return;
        }
        for (i, existing) in self.ranges.iter().enumerate() {
            if range.start() < existing.start() {
                self.ranges.insert(i, range);
                return;
            }
        }
        self.ranges.push(range);
    }

    pub fn sub_value(&mut self, value: i32) {
        self.sub_range(IntRange::new(value, value));
    }

    pub fn sub_range(&mut self, range: IntRange) {
        if range.is_empty() || self.ranges.is_empty() {
            return;
        }
        let mut kept = Vec::with_capacity(self.ranges.len());
        for current in &self.ranges {
            if current.end() < range.start() || current.start() > range.end() {
                kept.push(*current);
                continue;
            }
            if current.start() < range.start() {
                kept.push(IntRange::new(current.start(), range.start() - 1));
            }
            if current.end() > range.end() {
                kept.push(IntRange::new(range.end() + 1, current.end()));
            }
        }
        self.ranges = kept;
    }

    pub fn sub_set(&mut self, another: &IntRangeSet) {
        for range in another.ranges() {
            self.sub_range(range);
        }
    }

    fn merge(&mut self) {
        let mut i = self.ranges.len().saturating_sub(1);
        while i > 0 {
            let curr = self.ranges[i];
            let prev = self.ranges[i - 1];
            if prev.end() as i64 - curr.start() as i64 >= -1 {
                let blocked = match &self.next_break {
                    Some(f) => f(prev.end()) == curr.start(),
                    None => false,
                };
                if !blocked {
                    let merged = IntRange::new(prev.start(), curr.end());
                    self.ranges.remove(i);
                    self.ranges[i - 1] = merged;
                }
            }
            i -= 1;
        }
    }

    pub fn contains_value(&self, value: i32) -> bool {
        self.ranges.iter().any(|r| r.contains_value(value))
    }

    fn parse(&mut self, text: &str) -> Result<(), String> {
        for seg in text.split(',') {
            let parts: Vec<&str> = seg.split('-').collect();
            match parts.len() {
                0 => {}
                1 => {
                    let v = parse_number_prefix(parts[0].trim())
                        .ok_or_else(|| "错误的范围表示".to_string())?;
                    self.add_no_merge(IntRange::new(v as i32, v as i32));
                }
                2 => {
                    let start = parse_number_prefix(parts[0].trim())
                        .ok_or_else(|| "错误的范围表示".to_string())?;
                    let end = parse_number_prefix(parts[1].trim())
                        .ok_or_else(|| "错误的范围表示".to_string())?;
                    self.add_no_merge(IntRange::new(start as i32, end as i32));
                }
                _ => return Err("错误的范围表示".to_string()),
            }
        }
        self.merge();
        Ok(())
    }
}

impl std::fmt::Display for IntRangeSet {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut first = true;
        for range in &self.ranges {
            if range.is_empty() {
                continue;
            }
            if !first {
                write!(f, ",")?;
            }
            write!(f, "{range}")?;
            first = false;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_display_round_trip() {
        let set = IntRangeSet::new("1-5, 8, 10-12").unwrap();
        assert_eq!(set.to_string(), "1-5,8,10-12");
        assert_eq!(set.values(), vec![1, 2, 3, 4, 5, 8, 10, 11, 12]);
        assert!(set.contains_value(11));
        assert!(!set.contains_value(9));
    }

    #[test]
    fn parse_errors() {
        assert!(IntRangeSet::new("abc").is_err());
        assert!(IntRangeSet::new("1-2-3").is_err());
        assert!(IntRangeSet::new("1-x").is_err());
    }

    #[test]
    fn add_merges_adjacent_and_splits_at_thousand() {
        let mut set = IntRangeSet::new("").unwrap();
        set.add_range(IntRange::new(1, 5));
        set.add_range(IntRange::new(6, 8));
        assert_eq!(set.to_string(), "1-8");
        set.add_range(IntRange::new(999, 1002));
        // 999-1002 被切分为 999-1000 与 1001-1002，且不可跨 1001 边界合并
        assert_eq!(set.to_string(), "1-8,999-1000,1001-1002");
    }

    #[test]
    fn sub_range_splits_and_removes() {
        let mut set = IntRangeSet::new("1-10").unwrap();
        set.sub_range(IntRange::new(3, 5));
        assert_eq!(set.to_string(), "1-2,6-10");
        set.sub_value(6);
        assert_eq!(set.to_string(), "1-2,7-10");
        set.sub_range(IntRange::new(1, 20));
        assert!(set.is_empty());
        set.sub_range(IntRange::new(1, 20)); // 空集合上求差集是 no-op
        assert!(set.is_empty());
    }

    #[test]
    fn add_and_sub_set() {
        let mut a = IntRangeSet::new("1-3").unwrap();
        a.add_set(&IntRangeSet::new("5-6").unwrap());
        assert_eq!(a.to_string(), "1-3,5-6");
        a.sub_set(&IntRangeSet::new("2,5").unwrap());
        assert_eq!(a.to_string(), "1,3,6");
    }
}