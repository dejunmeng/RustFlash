//! mx.rpc.*：RPC 服务描述与调用状态（`HTTPService` / `WebService` /
//! `RemoteObject` / `ChannelSet`）。
//!
//! 非 AVM2 环境没有真实网络栈，这里实现 Flex RPC 的调用语义与状态机：
//! - 共享 `ServiceState`：`pending`、`requests`、`completed`、`failed`、
//!   `last_result`、`last_fault`、`last_operation`。
//! - `send()` 发起请求（进入 pending）；`complete(result)` / `fault(Fault)`
//!   模拟对端响应并记录结果（各服务类方法会返回可派发的结果/错误事件数据）。
//! - `HTTPService`：`url`、`method`（GET/POST/PUT/DELETE）、`result_format`
//!   （默认 `"object"`）、`use_proxy`、`show_busy_cursor`（默认 true）、
//!   `concurrency`（默认 `"multiple"`）、`parameters`。
//! - `WebService`：`wsdl`、`operations`、`destination`。
//! - `RemoteObject`：`destination`、`source`、`channel_set`。
//! - `ChannelSet`：`channels: Vec<String>`、`connected`、`connect/disconnect`。
//! - `Fault`：`fault_code`、`fault_string`、`fault_detail`。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Size};

/// `mx.rpc.Fault`。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub fault_code: String,
    pub fault_string: String,
    pub fault_detail: Option<String>,
}

impl Fault {
    pub fn new(code: impl Into<String>, string: impl Into<String>) -> Self {
        Self {
            fault_code: code.into(),
            fault_string: string.into(),
            fault_detail: None,
        }
    }
    pub fn with_detail(mut self, detail: impl Into<String>) -> Self {
        self.fault_detail = Some(detail.into());
        self
    }
}

/// `mx.rpc.events.ResultEvent` 的简化数据载体。
#[derive(Clone, Debug, PartialEq)]
pub struct ResultEvent {
    pub result: String,
    pub token: Option<String>,
}

/// 服务调用的公共状态机（对应 `AbstractService` 的调用计数与最近结果）。
#[derive(Clone, Debug, Default)]
pub struct ServiceState {
    pub pending: bool,
    pub requests: usize,
    pub completed: usize,
    pub failed: usize,
    pub last_result: Option<ResultEvent>,
    pub last_fault: Option<Fault>,
    pub last_operation: Option<String>,
}

impl ServiceState {
    pub fn begin(&mut self, operation: Option<&str>) {
        self.pending = true;
        self.requests += 1;
        self.last_operation = operation.map(|s| s.to_string());
    }
    pub fn complete(&mut self, result: impl Into<String>) -> ResultEvent {
        let ev = ResultEvent { result: result.into(), token: self.last_operation.clone() };
        self.pending = false;
        self.completed += 1;
        self.last_result = Some(ev.clone());
        ev
    }
    pub fn fault(&mut self, f: Fault) -> Fault {
        self.pending = false;
        self.failed += 1;
        self.last_fault = Some(f.clone());
        f
    }
    pub fn cancel(&mut self) {
        self.pending = false;
    }
}

/// HTTP 方法。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HttpMethod {
    Get,
    Post,
    Put,
    Delete,
}

impl HttpMethod {
    pub fn as_str(self) -> &'static str {
        match self {
            HttpMethod::Get => "GET",
            HttpMethod::Post => "POST",
            HttpMethod::Put => "PUT",
            HttpMethod::Delete => "DELETE",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s.to_ascii_uppercase().as_str() {
            "POST" => HttpMethod::Post,
            "PUT" => HttpMethod::Put,
            "DELETE" => HttpMethod::Delete,
            _ => HttpMethod::Get,
        }
    }
}

/// `mx.rpc.http.HTTPService`。
#[derive(Clone, Debug)]
pub struct HTTPService {
    pub class: &'static str,
    pub id: String,
    pub url: String,
    pub method: HttpMethod,
    /// 默认 `"object"`；可选 `"text"`/`"xml"`/`"e4x"`/`"flashvars"`/`"array"`。
    pub result_format: String,
    pub use_proxy: bool,
    pub show_busy_cursor: bool,
    pub concurrency: String,
    pub parameters: Vec<(String, String)>,
    /// 是否发送前把参数拼进 URL 查询串（GET 默认）。
    pub send_parameters_in_url: bool,
    pub state: ServiceState,
    /// 已发送的请求快照（URL + 参数）。
    pub sent: Vec<String>,
    pub cancels: usize,
}

impl Default for HTTPService {
    fn default() -> Self {
        Self::new()
    }
}

impl HTTPService {
    pub fn new() -> Self {
        Self {
            class: "mx.rpc.http.HTTPService",
            id: String::new(),
            url: String::new(),
            method: HttpMethod::Get,
            result_format: "object".to_string(),
            use_proxy: false,
            show_busy_cursor: true,
            concurrency: "multiple".to_string(),
            parameters: Vec::new(),
            send_parameters_in_url: true,
            state: ServiceState::default(),
            sent: Vec::new(),
            cancels: 0,
        }
    }
    pub fn mxml() -> Self {
        let mut s = Self::new();
        s.class = "mx.rpc.http.mxml.HTTPService";
        s
    }
    pub fn with_url(mut self, url: impl Into<String>) -> Self {
        self.url = url.into();
        self
    }
    pub fn with_parameters(mut self, params: &[(&str, &str)]) -> Self {
        self.parameters = params
            .iter()
            .map(|(k, v)| (k.to_string(), v.to_string()))
            .collect();
        self
    }

    /// `send(body=None)`：发起请求，返回实际请求 URL（含查询串）。
    pub fn send(&mut self, body: Option<&str>) -> String {
        self.state.begin(None);
        let mut request_url = self.url.clone();
        if self.method == HttpMethod::Get && self.send_parameters_in_url && !self.parameters.is_empty() {
            let query: Vec<String> = self
                .parameters
                .iter()
                .map(|(k, v)| format!("{k}={v}"))
                .collect();
            let sep = if request_url.contains('?') { "&" } else { "?" };
            request_url = format!("{request_url}{sep}{}", query.join("&"));
        }
        if let Some(b) = body {
            self.sent.push(format!("{}|{}", request_url, b));
        } else {
            self.sent.push(request_url.clone());
        }
        request_url
    }

    /// 模拟成功响应。
    pub fn complete(&mut self, result: impl Into<String>) -> ResultEvent {
        self.state.complete(result)
    }
    /// 模拟失败响应。
    pub fn fault(&mut self, code: &str, message: &str) -> Fault {
        self.state.fault(Fault::new(code, message))
    }
    pub fn cancel(&mut self) {
        self.state.cancel();
        self.cancels += 1;
    }
}

/// `mx.rpc.soap.WebService`。
#[derive(Clone, Debug)]
pub struct WebService {
    pub class: &'static str,
    pub wsdl: String,
    pub destination: String,
    pub operations: Vec<String>,
    pub state: ServiceState,
}

impl Default for WebService {
    fn default() -> Self {
        Self::new()
    }
}

impl WebService {
    pub fn new() -> Self {
        Self {
            class: "mx.rpc.soap.WebService",
            wsdl: String::new(),
            destination: String::new(),
            operations: Vec::new(),
            state: ServiceState::default(),
        }
    }
    pub fn with_wsdl(mut self, wsdl: impl Into<String>) -> Self {
        self.wsdl = wsdl.into();
        self
    }
    pub fn add_operation(&mut self, name: impl Into<String>) {
        self.operations.push(name.into());
    }
    /// 调用指定操作（必须是已声明的操作）。
    pub fn call(&mut self, operation: &str) -> bool {
        if !self.operations.iter().any(|o| o == operation) {
            return false;
        }
        self.state.begin(Some(operation));
        true
    }
    pub fn complete(&mut self, result: impl Into<String>) -> ResultEvent {
        self.state.complete(result)
    }
    pub fn fault(&mut self, code: &str, message: &str) -> Fault {
        self.state.fault(Fault::new(code, message))
    }
}

/// `mx.rpc.channel.ChannelSet`。
#[derive(Clone, Debug, Default)]
pub struct ChannelSet {
    pub channels: Vec<String>,
    pub connected: bool,
    pub connect_count: usize,
    pub disconnect_count: usize,
}

impl ChannelSet {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_channels<I, S>(mut self, channels: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.channels = channels.into_iter().map(Into::into).collect();
        self
    }
    pub fn add_channel(&mut self, channel: impl Into<String>) {
        self.channels.push(channel.into());
    }
    pub fn connect(&mut self) {
        self.connected = true;
        self.connect_count += 1;
    }
    pub fn disconnect(&mut self) {
        self.connected = false;
        self.disconnect_count += 1;
    }
}

/// `mx.rpc.remoting.RemoteObject`。
#[derive(Clone, Debug)]
pub struct RemoteObject {
    pub class: &'static str,
    pub destination: String,
    pub source: String,
    pub show_busy_cursor: bool,
    pub channel_set: Option<ChannelSet>,
    pub state: ServiceState,
}

impl Default for RemoteObject {
    fn default() -> Self {
        Self::new()
    }
}

impl RemoteObject {
    pub fn new() -> Self {
        Self {
            class: "mx.rpc.remoting.RemoteObject",
            destination: String::new(),
            source: String::new(),
            show_busy_cursor: true,
            channel_set: None,
            state: ServiceState::default(),
        }
    }
    pub fn with_destination(mut self, destination: impl Into<String>) -> Self {
        self.destination = destination.into();
        self
    }
    pub fn with_source(mut self, source: impl Into<String>) -> Self {
        self.source = source.into();
        self
    }
    pub fn with_channel_set(mut self, cs: ChannelSet) -> Self {
        self.channel_set = Some(cs);
        self
    }
    /// 发起远端方法调用（记录操作名）。
    pub fn invoke(&mut self, method: impl Into<String>) {
        self.state.begin(Some(&method.into()));
    }
    pub fn complete(&mut self, result: impl Into<String>) -> ResultEvent {
        self.state.complete(result)
    }
    pub fn fault(&mut self, code: &str, message: &str) -> Fault {
        self.state.fault(Fault::new(code, message))
    }
}

impl Component for HTTPService {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.include_in_layout = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

impl Component for WebService {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.include_in_layout = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

impl Component for RemoteObject {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.explicit = Size::new(0.0, 0.0);
        n.include_in_layout = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn http_service_get_builds_query_and_tracks_result() {
        let mut svc = HTTPService::new()
            .with_url("http://example.com/api/items")
            .with_parameters(&[("q", "rust"), ("page", "2")]);
        let url = svc.send(None);
        assert_eq!(url, "http://example.com/api/items?q=rust&page=2");
        assert!(svc.state.pending);
        assert_eq!(svc.state.requests, 1);
        let ev = svc.complete("{\"ok\":true}");
        assert_eq!(ev.result, "{\"ok\":true}");
        assert!(!svc.state.pending);
        assert_eq!(svc.state.completed, 1);
        assert_eq!(svc.state.last_result.as_ref().unwrap().result, "{\"ok\":true}");

        // POST 不拼接查询串，body 记录在 sent。
        svc.method = HttpMethod::Post;
        let url = svc.send(Some("<xml/>"));
        assert_eq!(url, "http://example.com/api/items");
        assert!(svc.sent.last().unwrap().contains("|<xml/>"));
        // fault 计数。
        let f = svc.fault("Server.Error", "boom");
        assert_eq!(f.fault_code, "Server.Error");
        assert!(svc.state.pending == false);
        assert_eq!(svc.state.failed, 1);
        svc.cancel();
        assert_eq!(svc.cancels, 1);
    }

    #[test]
    fn httpservice_defaults_match_flex() {
        let svc = HTTPService::new();
        assert_eq!(svc.result_format, "object");
        assert_eq!(svc.show_busy_cursor, true);
        assert_eq!(svc.concurrency, "multiple");
        assert_eq!(svc.use_proxy, false);
        assert_eq!(svc.method, HttpMethod::Get);
        assert_eq!(HttpMethod::parse("delete"), HttpMethod::Delete);
        assert!(svc.state.last_result.is_none());
    }

    #[test]
    fn web_service_operation_dispatch() {
        let mut ws = WebService::new().with_wsdl("http://example.com/svc?wsdl");
        ws.add_operation("getQuote");
        assert!(!ws.call("missing"));
        assert!(ws.call("getQuote"));
        assert_eq!(ws.state.last_operation.as_deref(), Some("getQuote"));
        assert!(ws.state.pending);
        ws.fault("SOAP.Fault", "invalid symbol");
        assert_eq!(ws.state.failed, 1);
        assert_eq!(ws.state.last_fault.unwrap().fault_code, "SOAP.Fault");
    }

    #[test]
    fn remote_object_and_channel_set() {
        let mut cs = ChannelSet::new().with_channels(["amf"]);
        cs.add_channel("http");
        cs.connect();
        assert!(cs.connected);
        assert_eq!(cs.channels, vec!["amf".to_string(), "http".to_string()]);
        let mut ro = RemoteObject::new()
            .with_destination("echoService")
            .with_source("com.example.EchoService")
            .with_channel_set(cs);
        ro.invoke("echo");
        assert_eq!(ro.state.last_operation.as_deref(), Some("echo"));
        ro.complete("hello");
        assert_eq!(ro.state.completed, 1);
        assert_eq!(ro.channel_set.as_ref().unwrap().connect_count, 1);
        assert_eq!(ro.class_name(), "mx.rpc.remoting.RemoteObject");
    }

    #[test]
    fn rpc_components_mount_as_non_visual() {
        let mut root = UiRoot::new(200.0, 100.0);
        let http = root.mount(Some(Box::new(HTTPService::mxml())), None);
        let ws = root.mount(Some(Box::new(WebService::new())), None);
        let ro = root.mount(Some(Box::new(RemoteObject::new())), None);
        root.validate();
        assert_eq!(root.tree.node(http).class_name, "mx.rpc.http.mxml.HTTPService");
        assert_eq!(root.tree.node(ws).class_name, "mx.rpc.soap.WebService");
        assert_eq!(root.tree.node(ro).class_name, "mx.rpc.remoting.RemoteObject");
        assert!(!root.tree.node(http).include_in_layout);
    }
}
