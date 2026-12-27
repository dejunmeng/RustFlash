//! `myas3.linqas.Filter`：谓词过滤执行器。

use super::{ExecutionContext, Executor};
use crate::myas3::Value;

pub struct Filter {
    predicate: Box<dyn Fn(&Value) -> bool>,
}

impl Filter {
    pub fn new(predicate: impl Fn(&Value) -> bool + 'static) -> Self {
        Self {
            predicate: Box::new(predicate),
        }
    }
}

impl Executor for Filter {
    fn execute(&self, context: &mut ExecutionContext) {
        let result: Vec<Value> = context
            .result()
            .iter()
            .filter(|element| (self.predicate)(element))
            .cloned()
            .collect();
        context.set_result(result);
    }
}