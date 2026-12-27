//! `myas3.utils`：整数区间工具（对应 `IntRange` / `IntRangeSet` / `OverlapKind`）。

pub mod int_range;
pub mod int_range_set;
pub mod overlap_kind;

pub use int_range::IntRange;
pub use int_range_set::{next_break_value, IntRangeSet};
pub use overlap_kind::OverlapKind;