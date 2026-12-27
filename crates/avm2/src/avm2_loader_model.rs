//! Clean-room, std-only model of `flash.display.Loader`,
//! `LoaderInfo`, `flash.net.URLLoader`, `URLRequest`,
//! `URLVariables`, and `URLStream` for later AVM2
//! integration. Reference semantics: Ruffle's
//! `core/src/avm2/globals/flash/display/{Loader.as,
//! loader.rs, loader_info.rs}` and
//! `flash/net/{URLLoader,URLRequest,URLVariables}.as`.
//!
//! Integration notes for `src/avm2.rs`:
//! * `Loader` is a display-list leaf: `addChild` and friends
//!   throw IllegalOperationError #2069 — model that with
//!   `LoaderError::IllegalOperation`.
//! * `Loader::load` / `load_bytes` are asynchronous in Flash;
//!   this model records the request and drives completion
//!   through the `LoaderBackend` callback (`fetch`), then
//!   emits the recorded event sequence via `LoaderInfo`.
//! * `URLLoader` is synchronous here; the host backend
//!   supplies bytes. `dataFormat` "text"/"binary"/"variables"
//!   (plus the documented "json" extension) selects how
//!   `URLLoader::data` is exposed.
//! * Event ids mirror the Flash event types (`open`,
//!   `progress`, `complete`, `ioError`, `securityError`,
//!   `init`, `httpStatus`) so `src/avm2.rs` can dispatch
//!   them onto `flash.events.*` listeners.
//! * `get_loader_info_by_definition` is a stub returning
//!   `None` (needs the VM's class registry).
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_loader_model.rs`.

use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoaderError {
    /// Error #2069: The Loader class does not implement this method.
    IllegalOperation(String),
    /// Error #2008: Parameter must be one of the accepted values.
    InvalidValue(String),
    /// Error #2007: Parameter must be non-null.
    NullParameter(String),
    /// Error #2004: One of the parameters is invalid.
    InvalidParameter(String),
    /// Error #2037: Functions called in incorrect sequence.
    IncorrectSequence,
    /// Error #2146: Networking is disabled.
    NetworkingDisabled(String),
    /// Error #2029: This URLStream object does not have a stream opened.
    StreamNotOpen,
    /// Error #2030: End of file was encountered.
    EndOfFile,
}

impl fmt::Display for LoaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoaderError::IllegalOperation(method) => {
                write!(f, "Error #2069: The Loader class does not implement this method. ({method})")
            }
            LoaderError::InvalidValue(parameter) => {
                write!(f, "Error #2008: Parameter {parameter} must be one of the accepted values.")
            }
            LoaderError::NullParameter(parameter) => {
                write!(f, "Error #2007: Parameter {parameter} must be non-null.")
            }
            LoaderError::InvalidParameter(detail) => {
                write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
            }
            LoaderError::IncorrectSequence => {
                write!(f, "Error #2037: Functions called in incorrect sequence, or earlier call was unsuccessful.")
            }
            LoaderError::NetworkingDisabled(method) => {
                write!(f, "Error #2146: Security sandbox violation: {method} cannot be used because networking is disabled.")
            }
            LoaderError::StreamNotOpen => {
                write!(f, "Error #2029: This URLStream object does not have a stream opened.")
            }
            LoaderError::EndOfFile => {
                write!(f, "Error #2030: End of file was encountered.")
            }
        }
    }
}

impl std::error::Error for LoaderError {}

fn invalid_value(parameter: impl Into<String>) -> LoaderError {
    LoaderError::InvalidValue(parameter.into())
}

// ---------------------------------------------------------------------------
// Domains & LoaderContext
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct SecurityDomain {
    pub url: String,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ApplicationDomain {
    pub parent: Option<Box<ApplicationDomain>>,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoaderContext {
    pub check_policy_file: bool,
    pub allow_load_bytes_code_execution: bool,
    pub application_domain: Option<ApplicationDomain>,
    pub security_domain: Option<SecurityDomain>,
}

impl LoaderContext {
    pub fn new() -> LoaderContext {
        LoaderContext::default()
    }

    pub fn with_policy_file(mut self) -> LoaderContext {
        self.check_policy_file = true;
        self
    }

    pub fn with_load_bytes_code_execution(mut self) -> LoaderContext {
        self.allow_load_bytes_code_execution = true;
        self
    }

    pub fn with_application_domain(mut self, domain: ApplicationDomain) -> LoaderContext {
        self.application_domain = Some(domain);
        self
    }
}

// ---------------------------------------------------------------------------
// URLRequest
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct URLRequestHeader {
    pub name: String,
    pub value: String,
}

impl URLRequestHeader {
    pub fn new(name: &str, value: &str) -> URLRequestHeader {
        URLRequestHeader {
            name: name.to_string(),
            value: value.to_string(),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct URLRequest {
    pub url: String,
    pub method: String,
    pub content_type: String,
    pub headers: Vec<URLRequestHeader>,
    pub digest: Option<String>,
    pub data: Option<Vec<u8>>,
}

impl URLRequest {
    pub fn new(url: &str) -> URLRequest {
        URLRequest {
            url: url.to_string(),
            method: "GET".to_string(),
            content_type: String::new(),
            headers: Vec::new(),
            digest: None,
            data: None,
        }
    }

    /// Flash accepts only `GET`/`get`/`POST`/`post` (see the
    /// `urlrequest` corpus); anything else is #2008.
    pub fn set_method(&mut self, method: &str) -> Result<(), LoaderError> {
        if matches!(method, "GET" | "get" | "POST" | "post") {
            self.method = method.to_string();
            Ok(())
        } else {
            Err(invalid_value("method"))
        }
    }

    pub fn add_header(&mut self, header: URLRequestHeader) {
        self.headers.push(header);
    }

    pub fn set_data_bytes(&mut self, data: Vec<u8>) {
        self.data = Some(data);
    }

    pub fn set_data_string(&mut self, data: &str) {
        self.data = Some(data.as_bytes().to_vec());
    }
}

// ---------------------------------------------------------------------------
// URLVariables
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct URLVariables {
    entries: Vec<(String, String)>,
}

impl URLVariables {
    pub fn new() -> URLVariables {
        URLVariables::default()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        if let Some(entry) = self.entries.iter_mut().find(|(k, _)| k == key) {
            entry.1 = value.to_string();
        } else {
            self.entries.push((key.to_string(), value.to_string()));
        }
    }

    pub fn get(&self, key: &str) -> Option<&str> {
        self.entries
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v.as_str())
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|(k, _)| k.clone()).collect()
    }

    pub fn values(&self) -> Vec<String> {
        self.entries.iter().map(|(_, v)| v.clone()).collect()
    }

    pub fn entries(&self) -> Vec<(String, String)> {
        self.entries.clone()
    }

    /// Form-urlencode (space → `+`, other non-unreserved bytes
    /// percent-encoded with uppercase hex).
    pub fn encode(&self) -> String {
        self.entries
            .iter()
            .map(|(k, v)| format!("{}={}", encode_component(k), encode_component(v)))
            .collect::<Vec<_>>()
            .join("&")
    }

    /// Parse a query string; `+` decodes to a space, duplicate
    /// keys accumulate into a list (later `get` returns the
    /// first occurrence).
    pub fn decode(query: &str) -> URLVariables {
        let mut variables = URLVariables::new();
        for pair in query.split('&') {
            if pair.is_empty() {
                continue;
            }
            let (key, value) = match pair.split_once('=') {
                Some((key, value)) => (key, value),
                None => (pair, ""),
            };
            variables.push_raw(key, value);
        }
        variables
    }

    fn push_raw(&mut self, key: &str, value: &str) {
        self.entries.push((
            decode_component(key),
            decode_component(value),
        ));
    }
}

fn encode_component(text: &str) -> String {
    let mut out = String::new();
    for &byte in text.as_bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => {
                out.push(byte as char)
            }
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

fn decode_component(text: &str) -> String {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = &text[i + 1..i + 3];
                match u8::from_str_radix(hex, 16) {
                    Ok(value) => {
                        out.push(value);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        i += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// Content detection
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoadedContentKind {
    Swf,
    Png,
    Jpeg,
    Gif,
    Unknown,
}

pub fn detect_content_kind(data: &[u8]) -> LoadedContentKind {
    if data.len() >= 3 && matches!(data[0], b'C' | b'F' | b'Z') && data[1] == b'W' && data[2] == b'S' {
        LoadedContentKind::Swf
    } else if data.len() >= 4 && &data[0..4] == b"\x89PNG" {
        LoadedContentKind::Png
    } else if data.len() >= 2 && data[0] == 0xFF && data[1] == 0xD8 {
        LoadedContentKind::Jpeg
    } else if data.len() >= 6 && (&data[0..6] == b"GIF87a" || &data[0..6] == b"GIF89a") {
        LoadedContentKind::Gif
    } else {
        LoadedContentKind::Unknown
    }
}

// ---------------------------------------------------------------------------
// LoaderInfo
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoaderEventKind {
    Open,
    Progress { bytes_loaded: u32, bytes_total: u32 },
    Complete,
    Init,
    HttpStatus { status: i32 },
    IoError { message: String },
    SecurityError { message: String },
}

impl LoaderEventKind {
    /// The Flash event type string for dispatching.
    pub fn event_type(&self) -> &'static str {
        match self {
            LoaderEventKind::Open => "open",
            LoaderEventKind::Progress { .. } => "progress",
            LoaderEventKind::Complete => "complete",
            LoaderEventKind::Init => "init",
            LoaderEventKind::HttpStatus { .. } => "httpStatus",
            LoaderEventKind::IoError { .. } => "ioError",
            LoaderEventKind::SecurityError { .. } => "securityError",
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct LoaderInfo {
    pub loader_url: Option<String>,
    pub error_url: Option<String>,
    pub http_status: i32,
    pub bytes_loaded: u32,
    pub bytes_total: u32,
    pub content_type: Option<String>,
    pub content_kind: Option<LoadedContentKind>,
    pub application_domain: Option<ApplicationDomain>,
    pub security_domain: Option<SecurityDomain>,
    pub parent: Option<String>,
    pub raw_data: Vec<u8>,
    pub events: Vec<LoaderEventKind>,
}

impl LoaderInfo {
    pub fn new() -> LoaderInfo {
        LoaderInfo::default()
    }

    pub fn is_loaded(&self) -> bool {
        self.bytes_total > 0 && self.bytes_loaded >= self.bytes_total
    }

    pub fn emit(&mut self, event: LoaderEventKind) {
        self.events.push(event);
    }
}

// ---------------------------------------------------------------------------
// Loader
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoaderState {
    #[default]
    Unloaded,
    Loading,
    Loaded,
    Closed,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FetchRequest {
    pub url: String,
    pub method: String,
    pub headers: Vec<URLRequestHeader>,
    pub data: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FetchResponse {
    pub status: i32,
    pub content_type: Option<String>,
    pub data: Vec<u8>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FetchErrorKind {
    NotFound,
    Security,
    Io,
    InvalidUrl,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FetchError {
    pub kind: FetchErrorKind,
    pub message: String,
    pub status: Option<i32>,
}

impl FetchError {
    pub fn new(kind: FetchErrorKind, message: impl Into<String>) -> FetchError {
        FetchError {
            kind,
            message: message.into(),
            status: None,
        }
    }
}

/// Host-supplied fetch backend for `Loader::load`.
pub trait LoaderBackend {
    fn fetch(&self, request: &FetchRequest) -> Result<FetchResponse, FetchError>;
}

pub struct Loader {
    pub state: LoaderState,
    pub content_loader_info: LoaderInfo,
    pub context: LoaderContext,
    pub networking_disabled: bool,
    pub content_kind: Option<LoadedContentKind>,
    backend: Option<std::rc::Rc<dyn LoaderBackend>>,
}

impl Default for Loader {
    fn default() -> Loader {
        Loader {
            state: LoaderState::Unloaded,
            content_loader_info: LoaderInfo::new(),
            context: LoaderContext::new(),
            networking_disabled: false,
            content_kind: None,
            backend: None,
        }
    }
}

impl Loader {
    pub fn new() -> Loader {
        Loader::default()
    }

    pub fn with_backend(backend: std::rc::Rc<dyn LoaderBackend>) -> Loader {
        Loader {
            backend: Some(backend),
            ..Default::default()
        }
    }

    pub fn content(&self) -> Option<String> {
        match self.content_kind {
            Some(_) => Some(format!("{:?}Content", self.content_kind.unwrap())),
            None => None,
        }
    }

    pub fn load(&mut self, request: &URLRequest, context: Option<LoaderContext>) -> Result<(), LoaderError> {
        if self.networking_disabled {
            return Err(LoaderError::NetworkingDisabled("Loader.load".to_string()));
        }
        if request.url.is_empty() {
            return Err(LoaderError::NullParameter("request".to_string()));
        }
        if let Some(context) = context {
            self.context = context;
        }
        self.state = LoaderState::Loading;
        self.content_loader_info.loader_url = Some(request.url.clone());
        self.content_loader_info.bytes_loaded = 0;
        self.content_loader_info.bytes_total = 0;
        self.content_loader_info.emit(LoaderEventKind::Open);
        self.content_loader_info.emit(LoaderEventKind::Progress {
            bytes_loaded: 0,
            bytes_total: 0,
        });
        let Some(backend) = self.backend.clone() else {
            self.state = LoaderState::Loaded;
            self.content_loader_info.emit(LoaderEventKind::Complete);
            self.content_loader_info.emit(LoaderEventKind::Init);
            return Ok(());
        };
        match backend.fetch(&FetchRequest {
            url: request.url.clone(),
            method: request.method.clone(),
            headers: request.headers.clone(),
            data: request.data.clone(),
        }) {
            Ok(response) => {
                self.finish_load(response)
            }
            Err(error) => {
                self.state = LoaderState::Unloaded;
                self.content_loader_info.error_url = Some(request.url.clone());
                match error.kind {
                    FetchErrorKind::Security => {
                        self.content_loader_info.emit(LoaderEventKind::SecurityError {
                            message: error.message,
                        });
                    }
                    _ => {
                        self.content_loader_info.emit(LoaderEventKind::IoError {
                            message: error.message,
                        });
                    }
                }
                Err(LoaderError::InvalidParameter("fetch failed".to_string()))
            }
        }
    }

    fn finish_load(&mut self, response: FetchResponse) -> Result<(), LoaderError> {
        self.content_loader_info.bytes_total = response.data.len() as u32;
        self.content_loader_info.bytes_loaded = self.content_loader_info.bytes_total;
        self.content_loader_info.http_status = response.status;
        self.content_loader_info.content_type = response.content_type.clone();
        self.content_loader_info.content_kind = Some(detect_content_kind(&response.data));
        self.content_kind = self.content_loader_info.content_kind;
        self.content_loader_info.raw_data = response.data;
        self.content_loader_info.emit(LoaderEventKind::Progress {
            bytes_loaded: self.content_loader_info.bytes_loaded,
            bytes_total: self.content_loader_info.bytes_total,
        });
        self.content_loader_info.emit(LoaderEventKind::Init);
        self.content_loader_info.emit(LoaderEventKind::HttpStatus {
            status: response.status,
        });
        self.content_loader_info.emit(LoaderEventKind::Complete);
        self.state = LoaderState::Loaded;
        Ok(())
    }

    pub fn load_bytes(&mut self, data: &[u8], context: Option<LoaderContext>) -> Result<(), LoaderError> {
        if let Some(context) = context {
            self.context = context;
        }
        self.state = LoaderState::Loading;
        self.content_loader_info.loader_url = None;
        self.content_loader_info.bytes_total = data.len() as u32;
        self.content_loader_info.bytes_loaded = self.content_loader_info.bytes_total;
        self.content_loader_info.content_kind = Some(detect_content_kind(data));
        self.content_kind = self.content_loader_info.content_kind;
        self.content_loader_info.raw_data = data.to_vec();
        self.content_loader_info.emit(LoaderEventKind::Progress {
            bytes_loaded: self.content_loader_info.bytes_loaded,
            bytes_total: self.content_loader_info.bytes_total,
        });
        self.content_loader_info.emit(LoaderEventKind::Init);
        self.content_loader_info.emit(LoaderEventKind::Complete);
        self.state = LoaderState::Loaded;
        Ok(())
    }

    pub fn unload(&mut self) {
        self.state = LoaderState::Unloaded;
        self.content_loader_info = LoaderInfo::new();
        self.content_kind = None;
    }

    pub fn unload_and_stop(&mut self, _gc: bool) {
        self.unload();
    }

    pub fn close(&mut self) {
        self.state = LoaderState::Closed;
    }

    /// `addChild` is not implemented on Loader (Flash #2069).
    pub fn add_child(&self, _child: &str) -> Result<(), LoaderError> {
        Err(LoaderError::IllegalOperation("addChild".to_string()))
    }
}

// ---------------------------------------------------------------------------
// URLLoader
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum URLLoaderDataFormat {
    #[default]
    Text,
    Binary,
    Variables,
    Json,
}

impl URLLoaderDataFormat {
    pub fn from_name(name: &str) -> Result<URLLoaderDataFormat, LoaderError> {
        match name {
            "text" => Ok(URLLoaderDataFormat::Text),
            "binary" => Ok(URLLoaderDataFormat::Binary),
            "variables" => Ok(URLLoaderDataFormat::Variables),
            "json" => Ok(URLLoaderDataFormat::Json),
            _ => Err(invalid_value("dataFormat")),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct URLLoaderData {
    pub text: Option<String>,
    pub binary: Option<Vec<u8>>,
    pub variables: Option<URLVariables>,
}

pub struct URLLoader {
    pub url: Option<String>,
    pub data_format: URLLoaderDataFormat,
    pub data: URLLoaderData,
    pub bytes_loaded: u32,
    pub bytes_total: u32,
    pub events: Vec<LoaderEventKind>,
}

impl Default for URLLoader {
    fn default() -> URLLoader {
        URLLoader {
            url: None,
            data_format: URLLoaderDataFormat::Text,
            data: URLLoaderData::default(),
            bytes_loaded: 0,
            bytes_total: 0,
            events: Vec::new(),
        }
    }
}

impl URLLoader {
    pub fn new() -> URLLoader {
        URLLoader::default()
    }

    pub fn set_data_format(&mut self, format: &str) -> Result<(), LoaderError> {
        self.data_format = URLLoaderDataFormat::from_name(format)?;
        Ok(())
    }

    /// Load through a backend, reporting progress in 256-byte
    /// chunks (after the initial `(0, 0)` progress).
    pub fn load(&mut self, request: &URLRequest, backend: &dyn LoaderBackend) -> Result<(), LoaderError> {
        if request.url.is_empty() {
            return Err(LoaderError::NullParameter("request".to_string()));
        }
        self.url = Some(request.url.clone());
        self.bytes_loaded = 0;
        self.bytes_total = 0;
        self.events.push(LoaderEventKind::Open);
        self.events.push(LoaderEventKind::Progress {
            bytes_loaded: 0,
            bytes_total: 0,
        });
        let response = match backend.fetch(&FetchRequest {
            url: request.url.clone(),
            method: request.method.clone(),
            headers: request.headers.clone(),
            data: request.data.clone(),
        }) {
            Ok(response) => response,
            Err(error) => {
                self.events.push(match error.kind {
                    FetchErrorKind::Security => LoaderEventKind::SecurityError {
                        message: error.message,
                    },
                    _ => LoaderEventKind::IoError {
                        message: error.message,
                    },
                });
                return Err(LoaderError::InvalidParameter("fetch failed".to_string()));
            }
        };
        self.bytes_total = response.data.len() as u32;
        let mut loaded = 0u32;
        while loaded < self.bytes_total {
            loaded = (loaded + 256).min(self.bytes_total);
            self.bytes_loaded = loaded;
            self.events.push(LoaderEventKind::Progress {
                bytes_loaded: loaded,
                bytes_total: self.bytes_total,
            });
        }
        self.data = match self.data_format {
            URLLoaderDataFormat::Text => URLLoaderData {
                text: Some(String::from_utf8_lossy(&response.data).into_owned()),
                ..Default::default()
            },
            URLLoaderDataFormat::Binary => URLLoaderData {
                binary: Some(response.data),
                ..Default::default()
            },
            URLLoaderDataFormat::Variables => URLLoaderData {
                variables: Some(URLVariables::decode(
                    &String::from_utf8_lossy(&response.data),
                )),
                ..Default::default()
            },
            URLLoaderDataFormat::Json => URLLoaderData {
                text: Some(String::from_utf8_lossy(&response.data).into_owned()),
                ..Default::default()
            },
        };
        self.events.push(LoaderEventKind::Complete);
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// URLStream
// ---------------------------------------------------------------------------

pub struct URLStream {
    pub url: Option<String>,
    pub data_format: URLLoaderDataFormat,
    pub bytes_available: u32,
    buffer: Vec<u8>,
    position: usize,
    opened: bool,
}

impl Default for URLStream {
    fn default() -> URLStream {
        URLStream {
            url: None,
            data_format: URLLoaderDataFormat::Text,
            bytes_available: 0,
            buffer: Vec::new(),
            position: 0,
            opened: false,
        }
    }
}

impl URLStream {
    pub fn new() -> URLStream {
        URLStream::default()
    }

    pub fn set_data_format(&mut self, format: &str) -> Result<(), LoaderError> {
        self.data_format = URLLoaderDataFormat::from_name(format)?;
        Ok(())
    }

    pub fn open(&mut self, url: &str) -> Result<(), LoaderError> {
        if url.is_empty() {
            return Err(LoaderError::NullParameter("url".to_string()));
        }
        self.url = Some(url.to_string());
        self.opened = true;
        Ok(())
    }

    /// Feed fetched bytes into the stream (host callback).
    pub fn feed(&mut self, data: &[u8]) {
        self.buffer.extend_from_slice(data);
        self.bytes_available = (self.buffer.len() - self.position) as u32;
    }

    pub fn read_byte(&mut self) -> Result<u8, LoaderError> {
        if !self.opened {
            return Err(LoaderError::StreamNotOpen);
        }
        match self.buffer.get(self.position) {
            Some(&byte) => {
                self.position += 1;
                self.bytes_available = (self.buffer.len() - self.position) as u32;
                Ok(byte)
            }
            None => Err(LoaderError::EndOfFile),
        }
    }

    pub fn read_bytes(&mut self, count: usize) -> Result<Vec<u8>, LoaderError> {
        if !self.opened {
            return Err(LoaderError::StreamNotOpen);
        }
        let available = self.buffer.len() - self.position;
        if count > available {
            return Err(LoaderError::EndOfFile);
        }
        let slice = self.buffer[self.position..self.position + count].to_vec();
        self.position += count;
        self.bytes_available = (self.buffer.len() - self.position) as u32;
        Ok(slice)
    }

    pub fn close(&mut self) {
        self.opened = false;
        self.position = 0;
        self.buffer.clear();
        self.bytes_available = 0;
    }
}

// ---------------------------------------------------------------------------
// getLoaderInfoByDefinition stub
// ---------------------------------------------------------------------------

/// Stub: requires the VM class registry to map a definition
/// to the LoaderInfo that produced it. Returns `None` in the
/// standalone model.
pub fn get_loader_info_by_definition(_class_name: &str) -> Option<LoaderInfo> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::rc::Rc;

    struct TestBackend {
        response: Option<FetchResponse>,
        last_request: RefCell<Option<FetchRequest>>,
    }

    impl TestBackend {
        fn ok(data: Vec<u8>) -> Rc<TestBackend> {
            Rc::new(TestBackend {
                response: Some(FetchResponse {
                    status: 200,
                    content_type: Some("application/x-shockwave-flash".to_string()),
                    data,
                }),
                last_request: RefCell::new(None),
            })
        }

        fn failing(_kind: FetchErrorKind) -> Rc<TestBackend> {
            Rc::new(TestBackend {
                response: None,
                last_request: RefCell::new(None),
            })
        }
    }

    impl LoaderBackend for TestBackend {
        fn fetch(&self, request: &FetchRequest) -> Result<FetchResponse, FetchError> {
            *self.last_request.borrow_mut() = Some(request.clone());
            self.response.clone().ok_or_else(|| {
                FetchError::new(self_response_kind(), "fetch failed")
            })
        }
    }

    fn self_response_kind() -> FetchErrorKind {
        FetchErrorKind::Io
    }

    fn event_types(info: &LoaderInfo) -> Vec<&'static str> {
        info.events.iter().map(|event| event.event_type()).collect()
    }

    #[test]
    fn loader_load_event_sequence() {
        let backend = TestBackend::ok(vec![b'F', b'W', b'S', 0x0A, 1, 2, 3, 4]);
        let mut loader = Loader::with_backend(backend);
        loader.load(&URLRequest::new("http://example.com/movie.swf"), None).unwrap();
        assert_eq!(loader.state, LoaderState::Loaded);
        assert_eq!(
            event_types(&loader.content_loader_info),
            vec!["open", "progress", "progress", "init", "httpStatus", "complete"]
        );
        assert_eq!(loader.content_loader_info.bytes_loaded, 8);
        assert_eq!(loader.content_loader_info.bytes_total, 8);
        assert_eq!(loader.content_loader_info.http_status, 200);
        assert_eq!(loader.content_loader_info.content_kind, Some(LoadedContentKind::Swf));
        assert!(loader.content().is_some());
    }

    #[test]
    fn loader_load_passes_request_fields() {
        let backend = TestBackend::ok(vec![0u8; 4]);
        let mut request = URLRequest::new("http://example.com/x.png");
        request.set_method("POST").unwrap();
        request.add_header(URLRequestHeader::new("X-Test", "1"));
        request.set_data_string("payload");
        let mut loader = Loader::with_backend(backend.clone());
        loader.load(&request, None).unwrap();
        let seen = backend.last_request.borrow().clone().unwrap();
        assert_eq!(seen.method, "POST");
        assert_eq!(seen.headers.len(), 1);
        assert_eq!(seen.data, Some(b"payload".to_vec()));
    }

    #[test]
    fn loader_load_failure_io_error() {
        let backend = TestBackend::failing(FetchErrorKind::Io);
        let mut loader = Loader::with_backend(backend);
        assert!(loader.load(&URLRequest::new("http://example.com/missing.swf"), None).is_err());
        assert_eq!(loader.state, LoaderState::Unloaded);
        assert_eq!(
            event_types(&loader.content_loader_info).last(),
            Some(&"ioError")
        );
    }

    #[test]
    fn loader_load_security_error() {
        // Security errors map to securityError events.
        struct SecurityBackend;
        impl LoaderBackend for SecurityBackend {
            fn fetch(&self, _request: &FetchRequest) -> Result<FetchResponse, FetchError> {
                Err(FetchError::new(FetchErrorKind::Security, "sandbox"))
            }
        }
        let mut loader = Loader::with_backend(Rc::new(SecurityBackend));
        assert!(loader.load(&URLRequest::new("http://example.com/x.swf"), None).is_err());
        assert_eq!(
            event_types(&loader.content_loader_info).last(),
            Some(&"securityError")
        );
    }

    #[test]
    fn loader_load_networking_disabled() {
        let backend = TestBackend::ok(vec![0u8; 4]);
        let mut loader = Loader::with_backend(backend);
        loader.networking_disabled = true;
        assert!(matches!(
            loader.load(&URLRequest::new("http://example.com/x.swf"), None),
            Err(LoaderError::NetworkingDisabled(_))
        ));
    }

    #[test]
    fn loader_load_empty_url() {
        let mut loader = Loader::new();
        assert!(matches!(
            loader.load(&URLRequest::new(""), None),
            Err(LoaderError::NullParameter(_))
        ));
    }

    #[test]
    fn loader_load_bytes_detects_formats() {
        let mut loader = Loader::new();
        loader.load_bytes(&[0x89, b'P', b'N', b'G', 1, 2], None).unwrap();
        assert_eq!(loader.content_kind, Some(LoadedContentKind::Png));
        assert_eq!(loader.state, LoaderState::Loaded);
        assert_eq!(
            event_types(&loader.content_loader_info),
            vec!["progress", "init", "complete"]
        );

        let mut loader = Loader::new();
        loader.load_bytes(&[0xFF, 0xD8, 0xFF, 0xE0], None).unwrap();
        assert_eq!(loader.content_kind, Some(LoadedContentKind::Jpeg));

        let mut loader = Loader::new();
        loader.load_bytes(b"GIF89a", None).unwrap();
        assert_eq!(loader.content_kind, Some(LoadedContentKind::Gif));

        let mut loader = Loader::new();
        loader.load_bytes(b"hello", None).unwrap();
        assert_eq!(loader.content_kind, Some(LoadedContentKind::Unknown));
    }

    #[test]
    fn loader_unload_and_close() {
        let mut loader = Loader::new();
        loader.load_bytes(b"GIF89a", None).unwrap();
        assert_eq!(loader.state, LoaderState::Loaded);
        loader.unload();
        assert_eq!(loader.state, LoaderState::Unloaded);
        assert_eq!(loader.content_kind, None);
        assert!(loader.content_loader_info.events.is_empty());
        loader.close();
        assert_eq!(loader.state, LoaderState::Closed);
    }

    #[test]
    fn loader_add_child_throws_2069() {
        let loader = Loader::new();
        assert!(matches!(
            loader.add_child("clip"),
            Err(LoaderError::IllegalOperation(_))
        ));
    }

    #[test]
    fn loader_context_applied() {
        let backend = TestBackend::ok(vec![0u8; 4]);
        let mut loader = Loader::with_backend(backend);
        let context = LoaderContext::new()
            .with_policy_file()
            .with_load_bytes_code_execution();
        loader.load(&URLRequest::new("http://example.com/x.swf"), Some(context)).unwrap();
        assert!(loader.context.check_policy_file);
        assert!(loader.context.allow_load_bytes_code_execution);
    }

    #[test]
    fn url_request_method_validation() {
        let mut request = URLRequest::new("http://example.com/");
        assert_eq!(request.method, "GET");
        assert!(request.set_method("post").is_ok());
        assert!(request.set_method("Get").is_err());
        assert!(request.set_method("PUT").is_err());
    }

    #[test]
    fn url_variables_encode_decode() {
        let mut variables = URLVariables::new();
        variables.set("name", "hello world");
        variables.set("a&b", "1=2");
        assert_eq!(variables.encode(), "name=hello+world&a%26b=1%3D2");
        let decoded = URLVariables::decode("name=hello+world&a%26b=1%3D2");
        assert_eq!(decoded.get("name"), Some("hello world"));
        assert_eq!(decoded.get("a&b"), Some("1=2"));
        let duplicate = URLVariables::decode("k=1&k=2");
        assert_eq!(duplicate.get("k"), Some("1"));
        assert_eq!(duplicate.len(), 2);
        let flag = URLVariables::decode("flag");
        assert_eq!(flag.get("flag"), Some(""));
        let bad_percent = URLVariables::decode("k=%zz");
        assert_eq!(bad_percent.get("k"), Some("%zz"));
    }

    #[test]
    fn url_variables_accessors() {
        let mut variables = URLVariables::new();
        variables.set("b", "2");
        variables.set("a", "1");
        assert_eq!(variables.keys(), vec!["b", "a"]);
        assert_eq!(variables.values(), vec!["2", "1"]);
        variables.set("b", "3");
        assert_eq!(variables.get("b"), Some("3"));
        assert_eq!(variables.len(), 2);
        assert!(URLVariables::new().is_empty());
    }

    #[test]
    fn url_loader_text_and_variables() {
        let backend = TestBackend::ok(b"hello".to_vec());
        let mut loader = URLLoader::new();
        loader.load(&URLRequest::new("http://example.com/text.txt"), &*backend).unwrap();
        assert_eq!(loader.data.text.as_deref(), Some("hello"));
        assert_eq!(
            loader.events.iter().map(|event| event.event_type()).collect::<Vec<_>>(),
            vec!["open", "progress", "progress", "complete"]
        );

        let backend = TestBackend::ok(b"a=1&b=2".to_vec());
        let mut loader = URLLoader::new();
        loader.set_data_format("variables").unwrap();
        loader.load(&URLRequest::new("http://example.com/data"), &*backend).unwrap();
        assert_eq!(loader.data.variables.as_ref().unwrap().get("a"), Some("1"));
        assert_eq!(loader.data.variables.as_ref().unwrap().get("b"), Some("2"));
    }

    #[test]
    fn url_loader_binary_and_progress_chunks() {
        let backend = TestBackend::ok(vec![0u8; 600]);
        let mut loader = URLLoader::new();
        loader.set_data_format("binary").unwrap();
        loader.load(&URLRequest::new("http://example.com/blob"), &*backend).unwrap();
        assert_eq!(loader.data.binary.as_ref().unwrap().len(), 600);
        let progress: Vec<_> = loader
            .events
            .iter()
            .filter(|event| matches!(event, LoaderEventKind::Progress { .. }))
            .collect();
        assert_eq!(progress.len(), 4); // (0,0), 256, 512, 600
        assert_eq!(loader.bytes_loaded, 600);
    }

    #[test]
    fn url_loader_invalid_format() {
        let mut loader = URLLoader::new();
        assert!(matches!(
            loader.set_data_format("yaml"),
            Err(LoaderError::InvalidValue(_))
        ));
        assert!(matches!(
            URLLoaderDataFormat::from_name("xml"),
            Err(LoaderError::InvalidValue(_))
        ));
    }

    #[test]
    fn url_stream_reading() {
        let mut stream = URLStream::new();
        assert!(matches!(stream.read_byte(), Err(LoaderError::StreamNotOpen)));
        stream.open("http://example.com/data").unwrap();
        stream.feed(&[1, 2, 3, 4]);
        assert_eq!(stream.bytes_available, 4);
        assert_eq!(stream.read_byte().unwrap(), 1);
        assert_eq!(stream.read_bytes(2).unwrap(), vec![2, 3]);
        assert_eq!(stream.bytes_available, 1);
        assert!(matches!(stream.read_bytes(5), Err(LoaderError::EndOfFile)));
        assert_eq!(stream.read_byte().unwrap(), 4);
        assert!(matches!(stream.read_byte(), Err(LoaderError::EndOfFile)));
        stream.close();
        assert!(matches!(stream.read_byte(), Err(LoaderError::StreamNotOpen)));
    }

    #[test]
    fn url_stream_data_format() {
        let mut stream = URLStream::new();
        assert!(stream.set_data_format("binary").is_ok());
        assert!(matches!(
            stream.set_data_format("csv"),
            Err(LoaderError::InvalidValue(_))
        ));
    }

    #[test]
    fn loader_info_loaded_check() {
        let info = LoaderInfo::new();
        assert!(!info.is_loaded());
        let mut info = LoaderInfo::new();
        info.bytes_total = 10;
        info.bytes_loaded = 10;
        assert!(info.is_loaded());
        assert_eq!(info.event_type_probe(), "init");
    }

    #[test]
    fn loader_info_by_definition_stub() {
        assert!(get_loader_info_by_definition("com.example.Foo").is_none());
    }

    #[test]
    fn detect_content_kind_boundaries() {
        assert_eq!(detect_content_kind(b"CS"), LoadedContentKind::Unknown);
        assert_eq!(detect_content_kind(b"CWS"), LoadedContentKind::Swf);
        assert_eq!(detect_content_kind(&[0xFF, 0xD8]), LoadedContentKind::Jpeg);
        assert_eq!(detect_content_kind(b"GIF87a"), LoadedContentKind::Gif);
        assert_eq!(detect_content_kind(b""), LoadedContentKind::Unknown);
    }

    #[test]
    fn loader_load_bytes_with_context() {
        let mut loader = Loader::new();
        loader
            .load_bytes(b"FWS\x09", Some(LoaderContext::new().with_load_bytes_code_execution()))
            .unwrap();
        assert!(loader.context.allow_load_bytes_code_execution);
        assert_eq!(loader.content_kind, Some(LoadedContentKind::Swf));
    }

    #[test]
    fn loader_unload_and_stop() {
        let mut loader = Loader::new();
        loader.load_bytes(b"GIF89a", None).unwrap();
        loader.unload_and_stop(true);
        assert_eq!(loader.state, LoaderState::Unloaded);
        assert_eq!(loader.content_kind, None);
    }

    #[test]
    fn loader_no_backend_completes_empty() {
        let mut loader = Loader::new();
        loader.load(&URLRequest::new("http://example.com/x.swf"), None).unwrap();
        assert_eq!(loader.state, LoaderState::Loaded);
        assert_eq!(
            event_types(&loader.content_loader_info),
            vec!["open", "progress", "complete", "init"]
        );
    }

    #[test]
    fn url_loader_json_format() {
        let backend = TestBackend::ok(b"{\"a\":1}".to_vec());
        let mut loader = URLLoader::new();
        loader.set_data_format("json").unwrap();
        loader.load(&URLRequest::new("http://example.com/data.json"), &*backend).unwrap();
        assert_eq!(loader.data.text.as_deref(), Some("{\"a\":1}"));
    }

    #[test]
    fn url_loader_fetch_failure_emits_io_error() {
        struct FailingBackend;
        impl LoaderBackend for FailingBackend {
            fn fetch(&self, _request: &FetchRequest) -> Result<FetchResponse, FetchError> {
                Err(FetchError::new(FetchErrorKind::Io, "down"))
            }
        }
        let mut loader = URLLoader::new();
        assert!(loader.load(&URLRequest::new("http://example.com/x"), &FailingBackend).is_err());
        assert_eq!(
            loader.events.iter().map(|event| event.event_type()).collect::<Vec<_>>(),
            vec!["open", "progress", "ioError"]
        );
    }

    #[test]
    fn url_stream_open_empty_url() {
        let mut stream = URLStream::new();
        assert!(matches!(
            stream.open(""),
            Err(LoaderError::NullParameter(_))
        ));
    }

    #[test]
    fn url_request_data_bytes_and_headers() {
        let mut request = URLRequest::new("http://example.com/post");
        request.set_data_bytes(vec![0xDE, 0xAD]);
        request.add_header(URLRequestHeader::new("Content-Type", "application/octet-stream"));
        assert_eq!(request.data, Some(vec![0xDE, 0xAD]));
        assert_eq!(request.headers[0].name, "Content-Type");
    }

    #[test]
    fn loader_context_application_domain() {
        let context = LoaderContext::new().with_application_domain(ApplicationDomain {
            parent: Some(Box::new(ApplicationDomain::default())),
        });
        assert!(context.application_domain.is_some());
        assert!(context.application_domain.as_ref().unwrap().parent.is_some());
    }

    #[test]
    fn detect_content_kind_swf_variants() {
        assert_eq!(detect_content_kind(b"CWS\x0A"), LoadedContentKind::Swf);
        assert_eq!(detect_content_kind(b"ZWS\x0A"), LoadedContentKind::Swf);
        assert_eq!(detect_content_kind(b"XWS\x0A"), LoadedContentKind::Unknown);
    }

    #[test]
    fn loader_error_messages() {
        assert!(LoaderError::IllegalOperation("addChild".to_string()).to_string().contains("#2069"));
        assert!(LoaderError::StreamNotOpen.to_string().contains("#2029"));
        assert!(LoaderError::EndOfFile.to_string().contains("#2030"));
        assert!(LoaderError::IncorrectSequence.to_string().contains("#2037"));
    }
}

impl LoaderInfo {
    /// Test helper: the event type of the last emitted event.
    fn event_type_probe(&self) -> &'static str {
        self.events
            .last()
            .map(|event| event.event_type())
            .unwrap_or("init")
    }
}
