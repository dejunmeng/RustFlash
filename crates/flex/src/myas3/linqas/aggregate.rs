//! `myas3.linqas.Aggregate` + `AggregateType`：聚合执行器
//! （`Count` / `Sum` / `Min` / `Max` / `Avg` / 自定义折叠）。
//!
//! 偏差说明：AS3 原版 `Min` / `Max` 为空实现（结果恒为 `null`）；
//! 本移植补齐数值最小/最大值。

use super::{ExecutionContext, Executor};
use crate::myas3::Value;
use std::sync::Arc;

/// 聚合类型常量（与 AS3 `AggregateType` 值一致）。
pub mod aggregate_type {
    pub const UNKNOWN: i32 = 0;
    pub const COUNT: i32 = 1;
    pub const SUM: i32 = 2;
    pub const MIN: i32 = 3;
    pub const MAX: i32 = 4;
    pub const AVG: i32 = 5;
}

pub struct AggregateType;

impl AggregateType {
    pub const UNKNOWN: i32 = aggregate_type::UNKNOWN;
    pub const COUNT: i32 = aggregate_type::COUNT;
    pub const SUM: i32 = aggregate_type::SUM;
    pub const MIN: i32 = aggregate_type::MIN;
    pub const MAX: i32 = aggregate_type::MAX;
    pub const AVG: i32 = aggregate_type::AVG;
}

pub struct Aggregate {
    kind: i32,
    selector: Option<Arc<dyn Fn(&Value) -> Value>>,
    predicate: Option<Arc<dyn Fn(&Value) -> bool>>,
    fold: Option<Arc<dyn Fn(Value, &Value) -> Value>>,
    seed: Option<Value>,
}

impl Aggregate {
    /// 自定义折叠（`AggregateType::Unknown`）：`fold(acc, element)` 从 `seed` 出发。
    pub fn fold(
        seed: Value,
        f: impl Fn(Value, &Value) -> Value + 'static,
    ) -> Self {
        Self {
            kind: AggregateType::UNKNOWN,
            selector: None,
            predicate: None,
            fold: Some(Arc::new(f)),
            seed: Some(seed),
        }
    }
    pub fn count(predicate: Option<impl Fn(&Value) -> bool + 'static>) -> Self {
        Self {
            kind: AggregateType::COUNT,
            selector: None,
            predicate: predicate.map(|p| Arc::new(p) as Arc<dyn Fn(&Value) -> bool>),
            fold: None,
            seed: None,
        }
    }
    pub fn sum(selector: Option<impl Fn(&Value) -> Value + 'static>) -> Self {
        Self {
            kind: AggregateType::SUM,
            selector: selector.map(|s| Arc::new(s) as Arc<dyn Fn(&Value) -> Value>),
            predicate: None,
            fold: None,
            seed: None,
        }
    }
    pub fn min(selector: Option<impl Fn(&Value) -> Value + 'static>) -> Self {
        Self {
            kind: AggregateType::MIN,
            selector: selector.map(|s| Arc::new(s) as Arc<dyn Fn(&Value) -> Value>),
            predicate: None,
            fold: None,
            seed: None,
        }
    }
    pub fn max(selector: Option<impl Fn(&Value) -> Value + 'static>) -> Self {
        Self {
            kind: AggregateType::MAX,
            selector: selector.map(|s| Arc::new(s) as Arc<dyn Fn(&Value) -> Value>),
            predicate: None,
            fold: None,
            seed: None,
        }
    }
    pub fn avg(selector: Option<impl Fn(&Value) -> Value + 'static>) -> Self {
        Self {
            kind: AggregateType::AVG,
            selector: selector.map(|s| Arc::new(s) as Arc<dyn Fn(&Value) -> Value>),
            predicate: None,
            fold: None,
            seed: None,
        }
    }

    fn project(&self, element: &Value) -> Value {
        match &self.selector {
            Some(f) => f(element),
            None => element.clone(),
        }
    }

    fn sum_of(&self, source: &[Value]) -> f64 {
        source.iter().map(|e| self.project(e).to_number()).sum()
    }
}

impl Executor for Aggregate {
    fn execute(&self, context: &mut ExecutionContext) {
        context.set_is_single_result(true);
        let source = context.result().to_vec();
        match self.kind {
            AggregateType::UNKNOWN => {
                let mut result = self.seed.clone().unwrap_or(Value::Null);
                if let Some(fold) = &self.fold {
                    for element in &source {
                        result = fold(result, element);
                    }
                }
                context.set_single_result(result);
            }
            AggregateType::COUNT => {
                let count = match &self.predicate {
                    None => source.len() as i32,
                    Some(pred) => source.iter().filter(|e| pred(e)).count() as i32,
                };
                context.set_single_result(Value::int(count as i64));
            }
            AggregateType::SUM => {
                context.set_single_result(Value::number(self.sum_of(&source)));
            }
            AggregateType::MIN | AggregateType::MAX => {
                let values: Vec<f64> = source.iter().map(|e| self.project(e).to_number()).collect();
                let best = if self.kind == AggregateType::MIN {
                    values.iter().copied().fold(f64::INFINITY, f64::min)
                } else {
                    values.iter().copied().fold(f64::NEG_INFINITY, f64::max)
                };
                context.set_single_result(Value::number(best));
            }
            AggregateType::AVG => {
                let total = self.sum_of(&source);
                context.set_single_result(Value::number(total / source.len() as f64));
            }
            _ => context.set_single_result(Value::Null),
        }
    }
}