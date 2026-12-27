//! `myas3` —— 上游 myas3 的 Rust 移植
//! （Flex 3/4 时期的 AS3 工具库：LINQ 查询、数据绑定、控件扩展、RPC 简化）。
//!
//! 移植范围与映射：
//! - `utils/`：`IntRange` / `IntRangeSet` / `OverlapKind`（纯逻辑）。
//! - `linqas/`：`Query` 执行器链（`Filter` / `Projection` / `Sort` /
//!   `GroupBy` / `Aggregate` / `ExecutionContext` / `IExecutor`）。
//! - `data/`：`BindingModel` / `CollectionObserver` / `ObjectTrace` /
//!   `InsertingNewEvent`，数据源为最小 `IList` 模型 [`data::SimpleList`]。
//! - `controls/`：`WatermarkTextInput` / `TextInputWatermark` /
//!   `DataGridExtender` / `TreeCheckBoxRenderer` / `IconButton`（含皮肤描述）/
//!   `RpcProgress` / `ErrorWindow` / `RpcProgressWindow`，均为状态模型；
//!   渲染仍复用 `mx` 层控件。
//! - `rpc/`：`EZRemoteObject` / `MethodContext`，操作以
//!   [`rpc::AbstractOperation`] 抽象，不依赖 `mx.rpc`。
//!
//! 动态值统一用 [`Value`] 表示 AS3 的 `Object` / `Array` / 原始类型。
//! 已修复的原版缺陷与语义偏差记录在各模块文档中。

pub mod controls;
pub mod data;
pub mod linqas;
pub mod rpc;
pub mod utils;
pub mod value;

pub use value::Value;

#[cfg(test)]
mod myas3_tests;