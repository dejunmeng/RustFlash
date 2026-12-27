//! `myas3.linqas.Query`：链式查询入口（`select` / `where` / `orderBy` /
//! `groupBy` / `count` / `sum` / `aggregate` / `single` / `toArray`）。
//! 执行器以 `Rc<dyn Executor>` 共享持有，`clone()` 与 AS3 一样复用同一组执行器。

use super::{
    aggregate::Aggregate, group_by::{GroupBy, KeySelector}, projection::{Projection, Selector},
    sort::{Sort, SortKey}, ExecutionContext, Executor, Filter,
};
use crate::myas3::Value;
use std::rc::Rc;

/// `single()` 在多元素时抛出的错误（对应 AS3 `Error("集合含有多个元素")`）。
pub const SINGLE_MANY_ERROR: &str = "集合含有多个元素";

pub struct Query {
    source: Vec<Value>,
    chain: Vec<Rc<dyn Executor>>,
}

impl Query {
    pub fn new(source: Vec<Value>) -> Self {
        Self {
            source,
            chain: Vec::new(),
        }
    }

    pub fn select(self, selector: Selector) -> Self {
        self.push(Projection::new(selector))
    }

    /// 对应 AS3 `where(predicate)`（`where` 是 Rust 关键字，故命名为 `filter`）。
    pub fn filter(self, predicate: impl Fn(&Value) -> bool + 'static) -> Self {
        self.push(Filter::new(predicate))
    }

    pub fn order_by(self, key: SortKey) -> Self {
        self.push(Sort::new(key))
    }
    pub fn order_by_desc(self, key: SortKey) -> Self {
        self.push(Sort::descending(key))
    }

    pub fn group_by(self, key_selector: KeySelector) -> Self {
        self.push(GroupBy::new(key_selector))
    }
    pub fn group_by_with(
        self,
        key_selector: KeySelector,
        element_selector: Option<impl Fn(&Value) -> Value + 'static>,
        result_selector: Option<impl Fn(&Value, &[Value]) -> Value + 'static>,
    ) -> Self {
        let mut group = GroupBy::new(key_selector);
        if let Some(f) = element_selector {
            group = group.with_element_selector(f);
        }
        if let Some(f) = result_selector {
            group = group.with_result_selector(f);
        }
        self.push(group)
    }

    pub fn count(self, predicate: Option<impl Fn(&Value) -> bool + 'static>) -> i32 {
        self.push(Aggregate::count(predicate))
            .execute_single()
            .as_int()
            .unwrap_or(0) as i32
    }
    pub fn count_all(self) -> i32 {
        self.count(None::<fn(&Value) -> bool>)
    }

    pub fn sum(self, selector: Option<impl Fn(&Value) -> Value + 'static>) -> f64 {
        self.push(Aggregate::sum(selector)).execute_single().to_number()
    }
    pub fn sum_all(self) -> f64 {
        self.sum(None::<fn(&Value) -> Value>)
    }

    pub fn min(self, selector: Option<impl Fn(&Value) -> Value + 'static>) -> f64 {
        self.push(Aggregate::min(selector)).execute_single().to_number()
    }
    pub fn min_all(self) -> f64 {
        self.min(None::<fn(&Value) -> Value>)
    }
    pub fn max(self, selector: Option<impl Fn(&Value) -> Value + 'static>) -> f64 {
        self.push(Aggregate::max(selector)).execute_single().to_number()
    }
    pub fn max_all(self) -> f64 {
        self.max(None::<fn(&Value) -> Value>)
    }
    pub fn avg(self, selector: Option<impl Fn(&Value) -> Value + 'static>) -> f64 {
        self.push(Aggregate::avg(selector)).execute_single().to_number()
    }
    pub fn avg_all(self) -> f64 {
        self.avg(None::<fn(&Value) -> Value>)
    }

    pub fn aggregate(
        self,
        seed: Value,
        f: impl Fn(Value, &Value) -> Value + 'static,
    ) -> Value {
        self.push(Aggregate::fold(seed, f)).execute_single()
    }

    /// 仅当原集合恰好一个元素时返回它；多个元素报错，零元素返回默认值。
    /// 注意与 AS3 一致：`single` 直接检查源集合，不执行链上的执行器。
    pub fn single(&self, default: Value) -> Result<Value, String> {
        if self.source.len() > 1 {
            return Err(SINGLE_MANY_ERROR.to_string());
        }
        Ok(if self.source.is_empty() {
            default
        } else {
            self.source[0].clone()
        })
    }

    pub fn to_array(self) -> Vec<Value> {
        self.execute().result().to_vec()
    }

    pub fn clone_query(&self) -> Query {
        Query {
            source: self.source.clone(),
            chain: self.chain.clone(),
        }
    }

    fn push(mut self, executor: impl Executor + 'static) -> Self {
        self.chain.push(Rc::new(executor));
        self
    }

    fn execute(self) -> ExecutionContext {
        let mut context = ExecutionContext::new(self.source);
        for executor in &self.chain {
            executor.execute(&mut context);
        }
        context
    }

    fn execute_single(self) -> Value {
        let context = self.execute();
        if context.is_single_result() {
            context.single_result().cloned().unwrap_or(Value::Null)
        } else {
            Value::Null
        }
    }
}