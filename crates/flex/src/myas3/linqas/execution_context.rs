//! `myas3.linqas.ExecutionContext`：执行器链共享的中间状态。

use crate::myas3::Value;

/// 执行器链的上下文：`result` 是当前中间数组，聚合类执行器把结果写入
/// `single_result` 并置 `is_single_result`（与 AS3 原版语义一致）。
#[derive(Clone, Debug, Default)]
pub struct ExecutionContext {
    result: Vec<Value>,
    single_result: Option<Value>,
    is_single_result: bool,
}

impl ExecutionContext {
    pub fn new(source: Vec<Value>) -> Self {
        Self {
            result: source,
            ..Default::default()
        }
    }

    pub fn result(&self) -> &[Value] {
        &self.result
    }
    pub fn result_mut(&mut self) -> &mut Vec<Value> {
        &mut self.result
    }
    pub fn set_result(&mut self, value: Vec<Value>) {
        self.result = value;
    }

    pub fn single_result(&self) -> Option<&Value> {
        self.single_result.as_ref()
    }
    pub fn set_single_result(&mut self, value: Value) {
        self.single_result = Some(value);
    }

    pub fn is_single_result(&self) -> bool {
        self.is_single_result
    }
    pub fn set_is_single_result(&mut self, value: bool) {
        self.is_single_result = value;
    }
}