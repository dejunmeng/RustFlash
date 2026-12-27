//! `myas3.linqas.GroupBy`：按键分组执行器。
//!
//! 结果为 `{"key": ..., "elements": [...]}` 记录数组（`resultSelector` 存在时
//! 另写入 `"result"` 字段）。与 AS3 一致地保留首次出现顺序；
//! 偏差：原版保存了 `elementSelector` 却从未使用，本移植按 LINQ 语义
//! 在分组时对元素做 `elementSelector` 映射。

use super::{ExecutionContext, Executor};
use crate::myas3::Value;
use std::sync::Arc;

#[derive(Clone)]
pub enum KeySelector {
    Property(String),
    Func(Arc<dyn Fn(&Value) -> Value>),
}

impl KeySelector {
    pub fn property(name: impl Into<String>) -> Self {
        KeySelector::Property(name.into())
    }
    pub fn func(f: impl Fn(&Value) -> Value + 'static) -> Self {
        KeySelector::Func(Arc::new(f))
    }
}

pub struct GroupBy {
    key_selector: KeySelector,
    element_selector: Option<Arc<dyn Fn(&Value) -> Value>>,
    result_selector: Option<Arc<dyn Fn(&Value, &[Value]) -> Value>>,
    key_comparer: Option<Arc<dyn Fn(&Value, &Value) -> i32>>,
}

impl GroupBy {
    pub fn new(key_selector: KeySelector) -> Self {
        Self {
            key_selector,
            element_selector: None,
            result_selector: None,
            key_comparer: None,
        }
    }
    pub fn with_element_selector(mut self, f: impl Fn(&Value) -> Value + 'static) -> Self {
        self.element_selector = Some(Arc::new(f));
        self
    }
    pub fn with_result_selector(
        mut self,
        f: impl Fn(&Value, &[Value]) -> Value + 'static,
    ) -> Self {
        self.result_selector = Some(Arc::new(f));
        self
    }
    pub fn with_key_comparer(mut self, f: impl Fn(&Value, &Value) -> i32 + 'static) -> Self {
        self.key_comparer = Some(Arc::new(f));
        self
    }

    fn select_key(&self, element: &Value) -> Value {
        match &self.key_selector {
            KeySelector::Property(prop) => element.get_property(prop),
            KeySelector::Func(f) => f(element),
        }
    }
}

impl Executor for GroupBy {
    fn execute(&self, context: &mut ExecutionContext) {
        let source = context.result().to_vec();
        let mut groups: Vec<Value> = Vec::new();
        for element in &source {
            let key = self.select_key(element);
            let mapped = match &self.element_selector {
                Some(f) => f(element),
                None => element.clone(),
            };
            let mut found = None;
            for (i, group) in groups.iter().enumerate() {
                let compare = match &self.key_comparer {
                    Some(cmp) => cmp(&key, &group.get_property("key")),
                    None => {
                        if key == group.get_property("key") {
                            0
                        } else {
                            -1
                        }
                    }
                };
                if compare == 0 {
                    found = Some(i);
                    break;
                }
            }
            match found {
                Some(i) => {
                    if let Some(elements) = groups[i].as_record_mut().and_then(|m| {
                        m.get_mut("elements").and_then(Value::as_array_mut)
                    }) {
                        elements.push(mapped);
                    }
                }
                None => {
                    groups.push(Value::record([
                        ("key", key),
                        ("elements", Value::array(vec![mapped])),
                    ]));
                }
            }
        }
        if let Some(result_selector) = &self.result_selector {
            for group in &mut groups {
                let key = group.get_property("key");
                let elements = match group.as_record().and_then(|m| m.get("elements")) {
                    Some(Value::Array(items)) => items.clone(),
                    _ => Vec::new(),
                };
                let result = result_selector(&key, &elements);
                group.set_property("result", result);
            }
        }
        context.set_result(groups);
    }
}