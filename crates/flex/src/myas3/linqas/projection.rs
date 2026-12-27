//! `myas3.linqas.Projection`：`select` 投影执行器。
//!
//! 选择器三种形态与 AS3 一致：单字段名、多字段名数组、映射函数。

use super::{ExecutionContext, Executor};
use crate::myas3::Value;

#[derive(Clone)]
pub enum Selector {
    Property(String),
    Properties(Vec<String>),
    Func(std::sync::Arc<dyn Fn(&Value) -> Value>),
}

impl Selector {
    pub fn property(name: impl Into<String>) -> Self {
        Selector::Property(name.into())
    }
    pub fn properties(names: Vec<String>) -> Self {
        Selector::Properties(names)
    }
    pub fn func(f: impl Fn(&Value) -> Value + 'static) -> Self {
        Selector::Func(std::sync::Arc::new(f))
    }
}

pub struct Projection {
    selector: Selector,
}

impl Projection {
    pub fn new(selector: Selector) -> Self {
        Self { selector }
    }
}

impl Executor for Projection {
    fn execute(&self, context: &mut ExecutionContext) {
        let result: Vec<Value> = context
            .result()
            .iter()
            .map(|x| match &self.selector {
                Selector::Property(prop) => x.get_property(prop),
                Selector::Properties(props) => {
                    let mut map = std::collections::BTreeMap::new();
                    for p in props {
                        map.insert(p.clone(), x.get_property(p));
                    }
                    Value::Record(map)
                }
                Selector::Func(f) => f(x),
            })
            .collect();
        context.set_result(result);
    }
}