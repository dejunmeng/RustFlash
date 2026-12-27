//! `myas3.linqas`：LINQ 风格查询管道（`Query` + 执行器链），对应
//! `Query` / `Filter` / `Projection` / `Sort` / `GroupBy` / `Aggregate` /
//! `ExecutionContext` / `IExecutor`。

pub mod aggregate;
pub mod execution_context;
pub mod filter;
pub mod group_by;
pub mod projection;
pub mod query;
pub mod sort;

pub use aggregate::{Aggregate, AggregateType};
pub use execution_context::ExecutionContext;
pub use filter::Filter;
pub use group_by::{GroupBy, KeySelector};
pub use projection::{Projection, Selector};
pub use query::{Query, SINGLE_MANY_ERROR};
pub use sort::{compare_values, Sort, SortKey, SortOptions};

/// `IExecutor`：链上每个算子的统一接口。
pub trait Executor {
    fn execute(&self, context: &mut ExecutionContext);
}