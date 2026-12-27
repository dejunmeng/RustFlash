//! `myas3.utils.OverlapKind`：两个整数区间的重叠关系常量。

/// 重叠关系（与 AS3 常量值一致）。
pub mod overlap {
    pub const NONE: i32 = 0;
    pub const LEFT: i32 = 1;
    pub const INNER: i32 = 2;
    pub const RIGHT: i32 = 3;
    pub const OUTER: i32 = 4;
}

/// 兼容 AS3 的静态访问风格：`OverlapKind::None` 等。
pub struct OverlapKind;

impl OverlapKind {
    pub const NONE: i32 = overlap::NONE;
    pub const LEFT: i32 = overlap::LEFT;
    pub const INNER: i32 = overlap::INNER;
    pub const RIGHT: i32 = overlap::RIGHT;
    pub const OUTER: i32 = overlap::OUTER;
}