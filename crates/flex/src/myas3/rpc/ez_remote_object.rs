//! `myas3.rpc.remoting.EZRemoteObject`：调用方法时返回 [`MethodContext`] 的
//! 远程对象（AS3 通过 `flash_proxy callProperty` 实现动态调用）。

use super::method_context::MethodContext;
use crate::myas3::Value;
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicU64, Ordering};

static TOKEN_SEQ: AtomicU64 = AtomicU64::new(1);

/// 异步调用令牌（对应 `mx.rpc.AsyncToken`）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsyncToken {
    pub id: u64,
}

impl AsyncToken {
    pub fn new() -> Self {
        Self {
            id: TOKEN_SEQ.fetch_add(1, Ordering::Relaxed),
        }
    }
}

impl Default for AsyncToken {
    fn default() -> Self {
        Self::new()
    }
}

/// 远程操作（对应 `mx.rpc.AbstractOperation` 的最小子集）。
pub trait AbstractOperation {
    fn name(&self) -> &str;
    fn service_name(&self) -> &str;
    /// 发送调用并返回异步令牌（参数为位置参数）。
    fn send(&self, args: Vec<Value>) -> AsyncToken;
}

pub struct EZRemoteObject {
    destination: Option<String>,
    operations: BTreeMap<String, Box<dyn AbstractOperation>>,
}

impl EZRemoteObject {
    pub fn new(destination: Option<String>) -> Self {
        Self {
            destination,
            operations: BTreeMap::new(),
        }
    }

    pub fn destination(&self) -> Option<&str> {
        self.destination.as_deref()
    }

    pub fn register_operation(&mut self, operation: impl AbstractOperation + 'static) {
        self.operations
            .insert(operation.name().to_string(), Box::new(operation));
    }

    pub fn get_operation(&self, name: &str) -> Option<&dyn AbstractOperation> {
        self.operations.get(name).map(|op| op.as_ref() as &dyn AbstractOperation)
    }

    /// 对应 AS3 `flash_proxy callProperty`：按名取操作、发送并返回
    /// 绑定结果/错误回调的 [`MethodContext`]。未知操作返回 `None`。
    pub fn call_property(&self, name: &str, args: Vec<Value>) -> Option<MethodContext> {
        let operation = self.get_operation(name)?;
        let token = operation.send(args);
        Some(MethodContext::new(
            operation.name().to_string(),
            operation.service_name().to_string(),
            token,
        ))
    }
}