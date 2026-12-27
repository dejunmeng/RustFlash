//! Tweener 1.31.74（`caurina.transitions`）的 Rust 移植。
//!
//! Legacy 仅以编译好的 `tweener.swc`（`library.swf` 内 14 个 ABC）存在，
//! 本移植依据 SWC 的 ABC 常量池（类/方法/字符串）与官方文档还原：
//! - `equations`：42 个缓动函数（`linear`/`easeNone` + In/Out/InOut/OutIn
//!   × Quad/Cubic/Quart/Quint/Expo/Circ/Elastic/Back/Bounce/Sine）。
//! - `tween` / `tweener`：`TweenListObj` 条目与 `Tweener` 引擎
//!   （`addTween`/`addCaller`/`updateTime`/`updateFrame`、暂停/恢复、
//!   覆盖、计数重复、特殊属性/修改器/拆分器注册表）。
//! - `properties`：`ColorShortcuts` / `DisplayShortcuts` / `TextShortcuts` /
//!   `SoundShortcuts` / `FilterShortcuts` / `CurveModifiers` / `AuxFunctions`。

pub mod equations;
pub mod properties;
pub mod tween;
pub mod tweener;

pub use equations::EaseFn;
pub use tween::{Tween, TweenInfo, TweenObject, TweenTarget, TweenTargetRef};
pub use tweener::{TweenProps, Tweener, VERSION};

#[cfg(test)]
mod tweener_tests;