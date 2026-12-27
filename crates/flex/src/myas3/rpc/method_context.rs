//! `myas3.rpc.remoting.MethodContext`：一次远程调用的上下文，链式配置
//! 进度、标记（token）、结果/错误回调与结果目标属性。

use super::ez_remote_object::AsyncToken;
use crate::myas3::Value;
use std::cell::RefCell;
use std::rc::Rc;

/// 动态对象：结果可写入其属性（对应 AS3 的 `Object`）。
pub type DynObject = Rc<RefCell<std::collections::BTreeMap<String, Value>>>;

pub fn dyn_object(entries: Vec<(&str, Value)>) -> DynObject {
    Rc::new(RefCell::new(
        entries
            .into_iter()
            .map(|(k, v)| (k.to_string(), v))
            .collect(),
    ))
}

pub struct MethodContext {
    operation_name: String,
    service_name: String,
    token: AsyncToken,
    marker: Option<Value>,
    on_result: Option<Box<dyn FnOnce(Value, Option<Value>)>>,
    on_fault: Option<Box<dyn FnOnce(Value, Option<Value>)>>,
    result_target: Option<(DynObject, String)>,
    progress_enabled: bool,
}

impl MethodContext {
    pub fn new(operation_name: String, service_name: String, token: AsyncToken) -> Self {
        Self {
            operation_name,
            service_name,
            token,
            marker: None,
            on_result: None,
            on_fault: None,
            result_target: None,
            progress_enabled: false,
        }
    }

    pub fn operation_name(&self) -> &str {
        &self.operation_name
    }
    pub fn service_name(&self) -> &str {
        &self.service_name
    }
    pub fn token(&self) -> &AsyncToken {
        &self.token
    }
    pub fn is_progress_enabled(&self) -> bool {
        self.progress_enabled
    }

    /// 启用进度跟踪（AS3 会把服务挂到 `RpcProgress`）。
    pub fn progress(mut self) -> Self {
        self.progress_enabled = true;
        self
    }

    /// 设置标记值：回调签名变为 `(result, marker)`。
    pub fn marker(mut self, value: Value) -> Self {
        self.marker = Some(value);
        self
    }

    /// 结果回调（有标记时收到 `(result, marker)`）。
    pub fn result(mut self, f: impl FnOnce(Value, Option<Value>) + 'static) -> Self {
        self.on_result = Some(Box::new(f));
        self
    }

    /// 错误回调（有标记时收到 `(fault, marker)`）。
    pub fn fault(mut self, f: impl FnOnce(Value, Option<Value>) + 'static) -> Self {
        self.on_fault = Some(Box::new(f));
        self
    }

    /// 把结果写入目标对象的属性。
    pub fn set_result(mut self, target: DynObject, property: impl Into<String>) -> Self {
        self.result_target = Some((target, property.into()));
        self
    }

    /// 调用成功：先写结果目标属性，再触发结果回调。
    pub fn complete(self, result: Value) {
        if let Some((target, property)) = &self.result_target {
            target.borrow_mut().insert(property.clone(), result.clone());
        }
        if let Some(on_result) = self.on_result {
            on_result(result, self.marker);
        }
    }

    /// 调用失败：触发错误回调（注意：AS3 原版 `on_fault` 检查的是
    /// `_resultFunction` 而非 `_faultFunction`，本移植已修正为检查错误回调）。
    pub fn fail(self, fault: Value) {
        if let Some(on_fault) = self.on_fault {
            on_fault(fault, self.marker);
        }
    }
}