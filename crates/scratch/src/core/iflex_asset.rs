//! `mx.core.IFlexAsset`：Flex 嵌入资产的标记接口。
//!
//! AS3 中该接口只有构造函数声明，无成员；`BitmapAsset` / `ByteArrayAsset` /
//! `FontAsset` 实现它。Rust 侧用空 marker trait 表示。

pub trait IFlexAsset {}

/// 原版各资产类静态常量 `VERSION = "4.5.1.21489"`（Flex 4.5.1 SDK）。
pub const ASSET_VERSION: &str = "4.5.1.21489";
