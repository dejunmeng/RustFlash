//! `myas3.linqas.Sort`：排序执行器（字段名列表或比较器函数）。
//!
//! 偏差说明：AS3 原版 `execute` 在传入比较器时先 `sort` 再无条件 `sortOn`，
//! 第二步会破坏排序结果；本移植按形态只走一条路径。

use super::{ExecutionContext, Executor};
use crate::myas3::Value;
use std::cmp::Ordering;

#[derive(Clone)]
pub enum SortKey {
    Fields(Vec<String>),
    Comparer(std::sync::Arc<dyn Fn(&Value, &Value) -> Ordering>),
}

impl SortKey {
    pub fn fields(names: Vec<String>) -> Self {
        SortKey::Fields(names)
    }
    pub fn field(name: impl Into<String>) -> Self {
        SortKey::Fields(vec![name.into()])
    }
    pub fn comparer(f: impl Fn(&Value, &Value) -> Ordering + 'static) -> Self {
        SortKey::Comparer(std::sync::Arc::new(f))
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SortOptions {
    pub descending: bool,
}

pub struct Sort {
    key: SortKey,
    descending: bool,
}

impl Sort {
    pub fn new(key: SortKey) -> Self {
        Self {
            key,
            descending: false,
        }
    }
    pub fn descending(key: SortKey) -> Self {
        Self {
            key,
            descending: true,
        }
    }
}

impl Executor for Sort {
    fn execute(&self, context: &mut ExecutionContext) {
        let mut result: Vec<Value> = context.result().to_vec();
        match &self.key {
            SortKey::Comparer(cmp) => {
                result.sort_by(|a, b| {
                    let ord = cmp(a, b);
                    if self.descending {
                        ord.reverse()
                    } else {
                        ord
                    }
                });
            }
            SortKey::Fields(fields) => {
                result.sort_by(|a, b| {
                    let mut ord = Ordering::Equal;
                    for field in fields {
                        ord = compare_values(&a.get_property(field), &b.get_property(field));
                        if ord != Ordering::Equal {
                            break;
                        }
                    }
                    if self.descending {
                        ord.reverse()
                    } else {
                        ord
                    }
                });
            }
        }
        context.set_result(result);
    }
}

/// AS3 `sortOn` 的默认比较：数值按数值、其余按字符串表示比较；`Null` 排在最后。
pub fn compare_values(a: &Value, b: &Value) -> Ordering {
    match (a, b) {
        (Value::Null, Value::Null) => Ordering::Equal,
        (Value::Null, _) => Ordering::Greater,
        (_, Value::Null) => Ordering::Less,
        (Value::Number(x), Value::Number(y)) => x.partial_cmp(y).unwrap_or(Ordering::Equal),
        (Value::Bool(x), Value::Bool(y)) => x.cmp(y),
        _ => a.display_string().cmp(&b.display_string()),
    }
}