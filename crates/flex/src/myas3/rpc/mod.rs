//! `myas3.rpc.remoting`：简化远程调用（`EZRemoteObject` / `MethodContext`）。
//! 不依赖 `mx.rpc`：操作通过 [`AbstractOperation`] 抽象，调用返回可链式
//! 配置结果/错误回调的 [`MethodContext`]。

pub mod ez_remote_object;
pub mod method_context;

pub use ez_remote_object::{AbstractOperation, AsyncToken, EZRemoteObject};
pub use method_context::{dyn_object, DynObject, MethodContext};