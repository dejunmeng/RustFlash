//! Clean-room, std-only, AVM2-free model of Flash's loading
//! surface (`flash.display.Loader`, `LoaderInfo`,
//! `flash.net.URLRequest`, `URLVariables`, `URLRequestHeader`,
//! `URLLoader`, `URLLoaderDataFormat`, `URLStream`,
//! `flash.system.LoaderContext`, `SecurityDomain`,
//! `ApplicationDomain`) for future AVM2 integration and tests.
//!
//! Design notes:
//! * A pluggable [`LoaderBackend`] supplies bytes for a URL
//!   (or simulates errors); the loaders are synchronous CPU
//!   models that record the same event sequence Flash fires.
//! * `Loader.load` event order (from the `loader_events`
//!   corpus): `open` -> `progress` (0) -> `progress` (total)
//!   -> `init` -> `httpStatus` -> `complete`. `loadBytes`:
//!   `open` -> `progress` -> `init` -> `complete`.
//! * `URLLoader`: `open` -> `progress`* -> `complete`, or
//!   `open` -> `ioError`/`securityError` on backend failure.
//! * Error codes/messages follow Ruffle's `error_messages.rs`
//!   (#2004, #2005, #2007, #2008, #2029, #2030, #2069, #2146).
//! * `url_loader_data_format::JSON` is a documented extension
//!   (Ruffle only models text/binary/variables); JSON payloads
//!   are validated with a bracket-balance heuristic.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_loader.rs`.

use std::collections::HashMap;
use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LoaderError {
    /// Error #2004: invalid parameter.
    InvalidParameter(String),
    /// Error #2005: wrong parameter type.
    WrongType {
        parameter: String,
        expected: String,
    },
    /// Error #2006: index out of bounds.
    IndexOutOfBounds(String),
    /// Error #2007: parameter must be non-null.
    NullParameter(String),
    /// Error #2008: parameter must be one of the accepted values.
    InvalidValue(String),
    /// Error #2029: URLStream has no stream opened.
    StreamNotOpen,
    /// Error #2030: end of file was encountered.
    EndOfFile,
    /// Error #2069: Loader does not implement this method.
    LoaderMethodNotImplemented,
    /// Error #2146: networking is disabled.
    NetworkingDisabled(String),
}

impl fmt::Display for LoaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            LoaderError::InvalidParameter(detail) => {
                write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
            }
            LoaderError::WrongType { parameter, expected } => {
                write!(
                    f,
                    "Error #2005: Parameter {parameter} is of the incorrect type. Should be type {expected}."
                )
            }
            LoaderError::IndexOutOfBounds(detail) => {
                write!(f, "Error #2006: The supplied index is out of bounds. ({detail})")
            }
            LoaderError::NullParameter(parameter) => {
                write!(f, "Error #2007: Parameter {parameter} must be non-null.")
            }
            LoaderError::InvalidValue(parameter) => {
                write!(f, "Error #2008: Parameter {parameter} must be one of the accepted values.")
            }
            LoaderError::StreamNotOpen => {
                write!(f, "Error #2029: This URLStream object does not have a stream opened.")
            }
            LoaderError::EndOfFile => write!(f, "Error #2030: End of file was encountered."),
            LoaderError::LoaderMethodNotImplemented => {
                write!(f, "Error #2069: The Loader class does not implement this method.")
            }
            LoaderError::NetworkingDisabled(method) => {
                write!(
                    f,
                    "Error #2146: Security sandbox violation: {method} cannot be used because networking is disabled."
                )
            }
        }
    }
}

impl std::error::Error for LoaderError {}

fn invalid(detail: impl Into<String>) -> LoaderError {
    LoaderError::InvalidParameter(detail.into())
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct FetchRequest {
    pub url: String,
    pub method: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<Vec<u8>>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct FetchResponse {
    pub status: i32,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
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

    pub fn with_status(kind: FetchErrorKind, status: i32, message: impl Into<String>) -> FetchError {
        FetchError {
            kind,
            message: message.into(),
            status: Some(status),
        }
    }
}

/// Host-supplied fetch backend. Implementations return bytes
/// for a URL or simulate failures; loaders record the event
/// sequence and surface errors exactly like Flash.
pub trait LoaderBackend {
    fn fetch(&self, request: &FetchRequest) -> Result<FetchResponse, FetchError>;
}

// ---------------------------------------------------------------------------
// URLVariables
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum VariableValue {
    Single(String),
    List(Vec<String>),
}

impl VariableValue {
    pub fn as_string(&self) -> Option<&str> {
        match self {
            VariableValue::Single(value) => Some(value),
            VariableValue::List(_) => None,
        }
    }

    pub fn as_list(&self) -> Vec<String> {
        match self {
            VariableValue::Single(value) => vec![value.clone()],
            VariableValue::List(values) => values.clone(),
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct URLVariables {
    entries: Vec<(String, VariableValue)>,
}

impl URLVariables {
    pub fn new() -> URLVariables {
        URLVariables::default()
    }

    pub fn set(&mut self, key: &str, value: &str) {
        self.set_list(key, vec![value.to_string()]);
    }

    pub fn set_list(&mut self, key: &str, values: Vec<String>) {
        if values.is_empty() {
            self.remove(key);
            return;
        }
        if values.len() == 1 {
            if let Some(entry) = self.entries.iter_mut().find(|(name, _)| name == key) {
                entry.1 = VariableValue::Single(values.into_iter().next().unwrap());
            } else {
                self.entries.push((key.to_string(), VariableValue::Single(values.into_iter().next().unwrap())));
            }
        } else if let Some(entry) = self.entries.iter_mut().find(|(name, _)| name == key) {
            entry.1 = VariableValue::List(values);
        } else {
            self.entries.push((key.to_string(), VariableValue::List(values)));
        }
    }

    pub fn get(&self, key: &str) -> Option<&VariableValue> {
        self.entries.iter().find(|(name, _)| name == key).map(|(_, value)| value)
    }

    pub fn get_string(&self, key: &str) -> Option<String> {
        self.get(key).and_then(|value| value.as_string().map(|text| text.to_string()))
    }

    pub fn get_list(&self, key: &str) -> Option<Vec<String>> {
        self.get(key).map(|value| value.as_list())
    }

    pub fn remove(&mut self, key: &str) -> bool {
        if let Some(position) = self.entries.iter().position(|(name, _)| name == key) {
            self.entries.remove(position);
            true
        } else {
            false
        }
    }

    pub fn len(&self) -> usize {
        self.entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    pub fn keys(&self) -> Vec<String> {
        self.entries.iter().map(|(name, _)| name.clone()).collect()
    }

    pub fn entries(&self) -> &[(String, VariableValue)] {
        &self.entries
    }

    /// Decode an `application/x-www-form-urlencoded` query
    /// string. `+` becomes a space, `%XX` percent-decodes
    /// (invalid sequences are kept literally), duplicate keys
    /// accumulate into lists.
    pub fn decode(query: &str) -> URLVariables {
        let mut variables = URLVariables::new();
        for segment in query.split('&') {
            if segment.is_empty() {
                continue;
            }
            let (key, value) = match segment.split_once('=') {
                Some((key, value)) => (percent_decode(key), percent_decode(value)),
                None => (percent_decode(segment), String::new()),
            };
            if let Some(existing) = variables.entries.iter_mut().find(|(name, _)| *name == key) {
                match &mut existing.1 {
                    VariableValue::Single(first) => {
                        let first = std::mem::take(first);
                        existing.1 = VariableValue::List(vec![first, value]);
                    }
                    VariableValue::List(values) => values.push(value),
                }
            } else {
                variables.entries.push((key, VariableValue::Single(value)));
            }
        }
        variables
    }

    /// Encode as `application/x-www-form-urlencoded`:
    /// `encodeURIComponent`-style escaping with `+` for spaces.
    pub fn encode(&self) -> String {
        let mut parts = Vec::new();
        for (key, value) in &self.entries {
            for item in value.as_list() {
                parts.push(format!("{}={}", form_encode(key), form_encode(&item)));
            }
        }
        parts.join("&")
    }

    pub fn to_string(&self) -> String {
        self.encode()
    }
}

fn is_unreserved(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'_' | b'.' | b'~')
}

fn form_encode(value: &str) -> String {
    let mut out = String::new();
    for byte in value.bytes() {
        if is_unreserved(byte) {
            out.push(byte as char);
        } else if byte == b' ' {
            out.push('+');
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

fn percent_decode(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out: Vec<u8> = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        match bytes[index] {
            b'+' => {
                out.push(b' ');
                index += 1;
            }
            b'%' if index + 2 < bytes.len() => {
                let hex = &value[index + 1..index + 3];
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        index += 3;
                    }
                    Err(_) => {
                        out.push(b'%');
                        index += 1;
                    }
                }
            }
            byte => {
                out.push(byte);
                index += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

// ---------------------------------------------------------------------------
// URLRequest / header / method
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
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

pub mod url_request_method {
    pub const GET: &str = "GET";
    pub const POST: &str = "POST";
}

pub mod url_loader_data_format {
    pub const TEXT: &str = "text";
    pub const BINARY: &str = "binary";
    pub const VARIABLES: &str = "variables";
    /// Extension beyond Ruffle's model; validated with a
    /// bracket-balance heuristic.
    pub const JSON: &str = "json";
}

#[derive(Clone, Debug, PartialEq)]
pub enum RequestData {
    Bytes(Vec<u8>),
    Variables(URLVariables),
    Text(String),
}

#[derive(Clone, Debug)]
pub struct URLRequest {
    pub url: Option<String>,
    pub method: String,
    pub content_type: String,
    pub data: Option<RequestData>,
    pub request_headers: Vec<URLRequestHeader>,
    pub digest: Option<String>,
}

impl Default for URLRequest {
    fn default() -> URLRequest {
        URLRequest {
            url: None,
            method: url_request_method::GET.to_string(),
            content_type: "application/x-www-form-urlencoded".to_string(),
            data: None,
            request_headers: Vec::new(),
            digest: None,
        }
    }
}

impl URLRequest {
    pub fn new(url: &str) -> URLRequest {
        URLRequest {
            url: Some(url.to_string()),
            ..Default::default()
        }
    }

    /// Set the method. Only `GET`, `get`, `POST`, `post` are
    /// accepted (all-upper or all-lower, matching Ruffle);
    /// anything else is Error #2008.
    pub fn set_method(&mut self, method: &str) -> Result<(), LoaderError> {
        if matches!(method, "GET" | "get" | "POST" | "post") {
            self.method = method.to_string();
            Ok(())
        } else {
            Err(LoaderError::InvalidValue("method".to_string()))
        }
    }

    pub fn set_url(&mut self, url: Option<String>) {
        self.url = url;
    }

    /// Build the body bytes for the request from `data`.
    pub fn body_bytes(&self) -> Option<Vec<u8>> {
        self.data.as_ref().map(|data| match data {
            RequestData::Bytes(bytes) => bytes.clone(),
            RequestData::Variables(variables) => variables.encode().into_bytes(),
            RequestData::Text(text) => text.clone().into_bytes(),
        })
    }

    pub fn to_fetch_request(&self) -> Result<FetchRequest, LoaderError> {
        let Some(url) = &self.url else {
            return Err(LoaderError::NullParameter("url".to_string()));
        };
        Ok(FetchRequest {
            url: url.clone(),
            method: self.method.clone(),
            headers: self
                .request_headers
                .iter()
                .map(|header| (header.name.clone(), header.value.clone()))
                .collect(),
            body: self.body_bytes(),
        })
    }
}

// ---------------------------------------------------------------------------
// Domains and LoaderContext
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ApplicationDomain {
    pub id: String,
    pub is_current_domain: bool,
    definitions: HashMap<String, String>,
}

impl ApplicationDomain {
    pub fn new(id: &str) -> ApplicationDomain {
        ApplicationDomain {
            id: id.to_string(),
            is_current_domain: false,
            definitions: HashMap::new(),
        }
    }

    pub fn current_domain() -> ApplicationDomain {
        ApplicationDomain {
            id: "current".to_string(),
            is_current_domain: true,
            definitions: HashMap::new(),
        }
    }

    pub fn define(&mut self, name: &str, value: &str) {
        self.definitions.insert(name.to_string(), value.to_string());
    }

    pub fn has_definition(&self, name: &str) -> bool {
        self.definitions.contains_key(name)
    }

    pub fn get_definition(&self, name: &str) -> Option<&str> {
        self.definitions.get(name).map(|value| value.as_str())
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct SecurityDomain {
    pub id: String,
    pub domain: String,
    pub application_domain: Option<ApplicationDomain>,
}

impl SecurityDomain {
    pub fn new(id: &str, domain: &str) -> SecurityDomain {
        SecurityDomain {
            id: id.to_string(),
            domain: domain.to_string(),
            application_domain: None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct LoaderContext {
    pub check_policy_file: bool,
    pub security_domain: Option<SecurityDomain>,
    pub application_domain: Option<ApplicationDomain>,
    pub allow_code_import: bool,
    pub parameters: Option<URLVariables>,
}

impl Default for LoaderContext {
    fn default() -> LoaderContext {
        LoaderContext {
            check_policy_file: true,
            security_domain: None,
            application_domain: None,
            allow_code_import: false,
            parameters: None,
        }
    }
}

impl LoaderContext {
    pub fn new() -> LoaderContext {
        LoaderContext::default()
    }
}

// ---------------------------------------------------------------------------
// Loader events
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum LoaderEvent {
    Open,
    Progress {
        bytes_loaded: u32,
        bytes_total: u32,
    },
    Init,
    Complete,
    HttpStatus {
        status: i32,
        redirected: bool,
        response_url: Option<String>,
    },
    IOError {
        text: String,
    },
    SecurityError {
        text: String,
    },
    Unload,
}

impl LoaderEvent {
    pub fn name(&self) -> &'static str {
        match self {
            LoaderEvent::Open => "open",
            LoaderEvent::Progress { .. } => "progress",
            LoaderEvent::Init => "init",
            LoaderEvent::Complete => "complete",
            LoaderEvent::HttpStatus { .. } => "httpStatus",
            LoaderEvent::IOError { .. } => "ioError",
            LoaderEvent::SecurityError { .. } => "securityError",
            LoaderEvent::Unload => "unload",
        }
    }
}

// ---------------------------------------------------------------------------
// Content detection
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum ContentKind {
    Swf {
        width: u32,
        height: u32,
        frame_rate: u32,
        swf_version: u8,
        action_script_version: u32,
    },
    Image {
        width: u32,
        height: u32,
        format: String,
    },
    Unknown,
}

fn detect_content(bytes: &[u8], content_type: Option<&str>) -> ContentKind {
    if bytes.len() >= 4 && matches!(&bytes[..3], b"FWS" | b"CWS" | b"ZWS") {
        return ContentKind::Swf {
            width: 550,
            height: 400,
            frame_rate: 24,
            swf_version: bytes.get(3).copied().unwrap_or(0),
            action_script_version: 3,
        };
    }
    if bytes.starts_with(b"\x89PNG") {
        return ContentKind::Image {
            width: 0,
            height: 0,
            format: "png".to_string(),
        };
    }
    if bytes.starts_with(b"GIF8") {
        return ContentKind::Image {
            width: 0,
            height: 0,
            format: "gif".to_string(),
        };
    }
    if bytes.starts_with(&[0xFF, 0xD8]) {
        return ContentKind::Image {
            width: 0,
            height: 0,
            format: "jpeg".to_string(),
        };
    }
    match content_type {
        Some("application/x-shockwave-flash") => ContentKind::Swf {
            width: 550,
            height: 400,
            frame_rate: 24,
            swf_version: 0,
            action_script_version: 3,
        },
        Some("image/png") => ContentKind::Image {
            width: 0,
            height: 0,
            format: "png".to_string(),
        },
        _ => ContentKind::Unknown,
    }
}

fn parse_query_parameters(url: &str) -> URLVariables {
    match url.split_once('?') {
        Some((_, query)) => URLVariables::decode(query),
        None => URLVariables::new(),
    }
}

fn header_value<'a>(headers: &'a [(String, String)], name: &str) -> Option<&'a str> {
    headers
        .iter()
        .find(|(key, _)| key.eq_ignore_ascii_case(name))
        .map(|(_, value)| value.as_str())
}

// ---------------------------------------------------------------------------
// LoaderInfo
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct LoaderInfo {
    pub bytes_loaded: u32,
    pub bytes_total: u32,
    pub bytes: Option<Vec<u8>>,
    pub url: Option<String>,
    pub loader_url: Option<String>,
    pub content_type: Option<String>,
    pub parameters: URLVariables,
    pub content: Option<ContentKind>,
    pub app: Option<String>,
    pub application_domain: Option<ApplicationDomain>,
    pub shared_events: Vec<String>,
    pub root_domain: Option<ApplicationDomain>,
    pub swf_version: u8,
    pub action_script_version: u32,
    pub width: u32,
    pub height: u32,
    pub frame_rate: u32,
    pub events: Vec<LoaderEvent>,
    pub init_event_fired: bool,
    pub networking_disabled: bool,
}

impl Default for LoaderInfo {
    fn default() -> LoaderInfo {
        LoaderInfo {
            bytes_loaded: 0,
            bytes_total: 0,
            bytes: None,
            url: None,
            loader_url: None,
            content_type: None,
            parameters: URLVariables::new(),
            content: None,
            app: None,
            application_domain: None,
            shared_events: Vec::new(),
            root_domain: None,
            swf_version: 0,
            action_script_version: 0,
            width: 0,
            height: 0,
            frame_rate: 0,
            events: Vec::new(),
            init_event_fired: false,
            networking_disabled: false,
        }
    }
}

impl LoaderInfo {
    fn record(&mut self, event: LoaderEvent) {
        self.events.push(event);
    }

    fn reset_for_load(&mut self, url: Option<String>, loader_url: Option<String>) {
        self.bytes_loaded = 0;
        self.bytes_total = 0;
        self.bytes = None;
        self.url = url;
        self.loader_url = loader_url;
        self.content_type = None;
        self.content = None;
        self.init_event_fired = false;
        self.events.clear();
    }

    fn apply_content(&mut self, kind: ContentKind, content_type: Option<String>, bytes: Vec<u8>) {
        match &kind {
            ContentKind::Swf {
                width,
                height,
                frame_rate,
                swf_version,
                action_script_version,
            } => {
                self.width = *width;
                self.height = *height;
                self.frame_rate = *frame_rate;
                self.swf_version = *swf_version;
                self.action_script_version = *action_script_version;
            }
            ContentKind::Image {
                width,
                height,
                format: _,
            } => {
                self.width = *width;
                self.height = *height;
            }
            ContentKind::Unknown => {}
        }
        self.content_type = content_type;
        self.bytes = Some(bytes);
        self.content = Some(kind);
    }
}

// ---------------------------------------------------------------------------
// Loader
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LoaderState {
    Idle,
    Loading,
    Loaded,
    Unloaded,
}

pub struct Loader {
    backend: Rc<dyn LoaderBackend>,
    pub state: LoaderState,
    pub content_loader_info: LoaderInfo,
    closed: bool,
}

impl Loader {
    pub fn new(backend: Rc<dyn LoaderBackend>) -> Loader {
        Loader {
            backend,
            state: LoaderState::Idle,
            content_loader_info: LoaderInfo::default(),
            closed: false,
        }
    }

    pub fn content(&self) -> Option<&ContentKind> {
        self.content_loader_info.content.as_ref()
    }

    pub fn load(
        &mut self,
        request: &URLRequest,
        context: Option<&LoaderContext>,
        loader_url: Option<&str>,
    ) -> Result<(), LoaderError> {
        if self.closed {
            return Err(invalid("Loader is closed"));
        }
        let Some(url) = &request.url else {
            return Err(LoaderError::NullParameter("url".to_string()));
        };
        if self.content_loader_info.networking_disabled {
            return Err(LoaderError::NetworkingDisabled("Loader.load".to_string()));
        }
        let fetch_request = request.to_fetch_request()?;
        let info = &mut self.content_loader_info;
        info.reset_for_load(Some(url.clone()), loader_url.map(|text| text.to_string()));
        info.parameters = parse_query_parameters(url);
        if let Some(context) = context {
            if let Some(parameters) = &context.parameters {
                info.parameters = parameters.clone();
            }
            info.application_domain = context.application_domain.clone();
        }
        info.record(LoaderEvent::Open);
        info.record(LoaderEvent::Progress {
            bytes_loaded: 0,
            bytes_total: 0,
        });
        self.state = LoaderState::Loading;

        match self.backend.fetch(&fetch_request) {
            Ok(response) => {
                let total = response.body.len() as u32;
                let info = &mut self.content_loader_info;
                info.bytes_total = total;
                info.bytes_loaded = total;
                info.record(LoaderEvent::Progress {
                    bytes_loaded: total,
                    bytes_total: total,
                });
                let content_type = header_value(&response.headers, "Content-Type").map(|text| text.to_string());
                let kind = detect_content(&response.body, content_type.as_deref());
                info.apply_content(kind, content_type, response.body);
                info.record(LoaderEvent::Init);
                info.init_event_fired = true;
                info.record(LoaderEvent::HttpStatus {
                    status: response.status,
                    redirected: false,
                    response_url: None,
                });
                info.record(LoaderEvent::Complete);
                self.state = LoaderState::Loaded;
                Ok(())
            }
            Err(error) => {
                self.state = LoaderState::Unloaded;
                let info = &mut self.content_loader_info;
                match error.kind {
                    FetchErrorKind::Security => {
                        info.record(LoaderEvent::SecurityError {
                            text: error.message,
                        });
                    }
                    _ => {
                        info.record(LoaderEvent::IOError {
                            text: error.message,
                        });
                    }
                }
                Err(invalid("backend fetch failed"))
            }
        }
    }

    pub fn load_bytes(
        &mut self,
        data: &[u8],
        context: Option<&LoaderContext>,
    ) -> Result<(), LoaderError> {
        if self.closed {
            return Err(invalid("Loader is closed"));
        }
        let info = &mut self.content_loader_info;
        info.reset_for_load(None, None);
        if let Some(context) = context {
            if let Some(parameters) = &context.parameters {
                info.parameters = parameters.clone();
            }
            info.application_domain = context.application_domain.clone();
        }
        info.record(LoaderEvent::Open);
        info.record(LoaderEvent::Progress {
            bytes_loaded: 0,
            bytes_total: data.len() as u32,
        });
        self.state = LoaderState::Loading;
        let info = &mut self.content_loader_info;
        info.bytes_total = data.len() as u32;
        info.bytes_loaded = data.len() as u32;
        info.record(LoaderEvent::Progress {
            bytes_loaded: data.len() as u32,
            bytes_total: data.len() as u32,
        });
        let kind = detect_content(data, None);
        info.apply_content(kind, None, data.to_vec());
        info.record(LoaderEvent::Init);
        info.init_event_fired = true;
        info.record(LoaderEvent::Complete);
        self.state = LoaderState::Loaded;
        Ok(())
    }

    pub fn unload(&mut self) {
        let info = &mut self.content_loader_info;
        info.content = None;
        info.bytes = None;
        info.bytes_loaded = 0;
        info.bytes_total = 0;
        info.init_event_fired = false;
        info.record(LoaderEvent::Unload);
        self.state = LoaderState::Unloaded;
    }

    pub fn unload_and_stop(&mut self, _gc: bool) {
        self.unload();
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.unload();
    }

    pub fn add_child(&self) -> Result<(), LoaderError> {
        Err(LoaderError::LoaderMethodNotImplemented)
    }
}

// ---------------------------------------------------------------------------
// URLLoader
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum LoaderData {
    Text(String),
    Binary(Vec<u8>),
    Variables(URLVariables),
    Json(String),
}

pub struct URLLoader {
    backend: Rc<dyn LoaderBackend>,
    pub data_format: String,
    pub data: LoaderData,
    pub events: Vec<LoaderEvent>,
    pub bytes_loaded: u32,
    pub bytes_total: u32,
    pub url: Option<String>,
    pub status: i32,
    closed: bool,
}

impl URLLoader {
    pub fn new(backend: Rc<dyn LoaderBackend>) -> URLLoader {
        URLLoader {
            backend,
            data_format: url_loader_data_format::TEXT.to_string(),
            data: LoaderData::Text(String::new()),
            events: Vec::new(),
            bytes_loaded: 0,
            bytes_total: 0,
            url: None,
            status: 0,
            closed: false,
        }
    }

    pub fn set_data_format(&mut self, format: &str) -> Result<(), LoaderError> {
        if matches!(
            format,
            url_loader_data_format::TEXT
                | url_loader_data_format::BINARY
                | url_loader_data_format::VARIABLES
                | url_loader_data_format::JSON
        ) {
            self.data_format = format.to_string();
            Ok(())
        } else {
            Err(LoaderError::InvalidValue("dataFormat".to_string()))
        }
    }

    pub fn load(&mut self, request: &URLRequest) -> Result<(), LoaderError> {
        self.open(request)
    }

    pub fn open(&mut self, request: &URLRequest) -> Result<(), LoaderError> {
        if self.closed {
            return Err(invalid("URLLoader is closed"));
        }
        let fetch_request = request.to_fetch_request()?;
        self.url = Some(fetch_request.url.clone());
        self.events.push(LoaderEvent::Open);
        self.events.push(LoaderEvent::Progress {
            bytes_loaded: 0,
            bytes_total: 0,
        });
        self.bytes_loaded = 0;
        self.bytes_total = 0;

        match self.backend.fetch(&fetch_request) {
            Ok(response) => {
                self.status = response.status;
                self.bytes_total = response.body.len() as u32;
                // Progress in 256-byte chunks (synchronous
                // model of streamed delivery).
                let mut loaded = 0u32;
                while loaded < self.bytes_total {
                    loaded = (loaded + 256).min(self.bytes_total);
                    self.events.push(LoaderEvent::Progress {
                        bytes_loaded: loaded,
                        bytes_total: self.bytes_total,
                    });
                }
                self.bytes_loaded = self.bytes_total;
                self.data = parse_body(&self.data_format, &response.body)?;
                self.events.push(LoaderEvent::Complete);
                Ok(())
            }
            Err(error) => {
                match error.kind {
                    FetchErrorKind::Security => {
                        self.events.push(LoaderEvent::SecurityError {
                            text: error.message,
                        });
                    }
                    _ => {
                        self.events.push(LoaderEvent::IOError {
                            text: error.message,
                        });
                    }
                }
                Err(invalid("backend fetch failed"))
            }
        }
    }

    pub fn close(&mut self) {
        self.closed = true;
        self.data = LoaderData::Text(String::new());
        self.bytes_loaded = 0;
        self.bytes_total = 0;
    }
}

fn parse_body(format: &str, body: &[u8]) -> Result<LoaderData, LoaderError> {
    match format {
        url_loader_data_format::TEXT => Ok(LoaderData::Text(String::from_utf8_lossy(body).into_owned())),
        url_loader_data_format::BINARY => Ok(LoaderData::Binary(body.to_vec())),
        url_loader_data_format::VARIABLES => {
            Ok(LoaderData::Variables(URLVariables::decode(&String::from_utf8_lossy(body))))
        }
        url_loader_data_format::JSON => {
            let text = String::from_utf8_lossy(body).into_owned();
            if !looks_like_json(&text) {
                return Err(LoaderError::InvalidValue("data".to_string()));
            }
            Ok(LoaderData::Json(text))
        }
        other => Err(LoaderError::InvalidValue(format!("dataFormat \"{other}\""))),
    }
}

/// Heuristic JSON check: first non-space character is `{` or
/// `[`, and brackets balance outside of string literals.
fn looks_like_json(text: &str) -> bool {
    let trimmed = text.trim_start();
    if !(trimmed.starts_with('{') || trimmed.starts_with('[')) {
        return false;
    }
    let mut depth: i32 = 0;
    let mut in_string = false;
    let mut escaped = false;
    for ch in text.chars() {
        if in_string {
            if escaped {
                escaped = false;
            } else if ch == '\\' {
                escaped = true;
            } else if ch == '"' {
                in_string = false;
            }
            continue;
        }
        match ch {
            '"' => in_string = true,
            '{' | '[' => depth += 1,
            '}' | ']' => {
                depth -= 1;
                if depth < 0 {
                    return false;
                }
            }
            _ => {}
        }
    }
    depth == 0 && !in_string
}

// ---------------------------------------------------------------------------
// URLStream
// ---------------------------------------------------------------------------

pub struct URLStream {
    backend: Rc<dyn LoaderBackend>,
    pub url: Option<String>,
    buffer: Vec<u8>,
    position: usize,
    open: bool,
    pub events: Vec<LoaderEvent>,
}

impl URLStream {
    pub fn new(backend: Rc<dyn LoaderBackend>) -> URLStream {
        URLStream {
            backend,
            url: None,
            buffer: Vec::new(),
            position: 0,
            open: false,
            events: Vec::new(),
        }
    }

    pub fn open(&mut self, request: &URLRequest) -> Result<(), LoaderError> {
        let fetch_request = request.to_fetch_request()?;
        self.url = Some(fetch_request.url.clone());
        match self.backend.fetch(&fetch_request) {
            Ok(response) => {
                self.buffer = response.body;
                self.position = 0;
                self.open = true;
                self.events.push(LoaderEvent::Open);
                Ok(())
            }
            Err(error) => {
                match error.kind {
                    FetchErrorKind::Security => {
                        self.events.push(LoaderEvent::SecurityError {
                            text: error.message,
                        });
                    }
                    _ => {
                        self.events.push(LoaderEvent::IOError {
                            text: error.message,
                        });
                    }
                }
                Err(invalid("backend fetch failed"))
            }
        }
    }

    pub fn close(&mut self) {
        self.open = false;
        self.buffer.clear();
        self.position = 0;
    }

    pub fn bytes_available(&self) -> usize {
        if self.open {
            self.buffer.len().saturating_sub(self.position)
        } else {
            0
        }
    }

    pub fn read_bytes(&mut self, count: usize) -> Result<Vec<u8>, LoaderError> {
        if !self.open {
            return Err(LoaderError::StreamNotOpen);
        }
        if self.position >= self.buffer.len() {
            return Err(LoaderError::EndOfFile);
        }
        let available = self.buffer.len() - self.position;
        if count > available {
            return Err(LoaderError::EndOfFile);
        }
        let end = self.position + count;
        let bytes = self.buffer[self.position..end].to_vec();
        self.position = end;
        Ok(bytes)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct TestBackend {
        responses: RefCell<HashMap<String, Result<FetchResponse, FetchError>>>,
        last_request: RefCell<Option<FetchRequest>>,
    }

    impl TestBackend {
        fn new() -> TestBackend {
            TestBackend {
                responses: RefCell::new(HashMap::new()),
                last_request: RefCell::new(None),
            }
        }

        fn respond(&self, url: &str, status: i32, body: Vec<u8>) {
            self.responses.borrow_mut().insert(
                url.to_string(),
                Ok(FetchResponse {
                    status,
                    headers: vec![("Content-Type".to_string(), "application/octet-stream".to_string())],
                    body,
                }),
            );
        }

        fn fail(&self, url: &str, error: FetchError) {
            self.responses.borrow_mut().insert(url.to_string(), Err(error));
        }
    }

    impl LoaderBackend for TestBackend {
        fn fetch(&self, request: &FetchRequest) -> Result<FetchResponse, FetchError> {
            *self.last_request.borrow_mut() = Some(request.clone());
            // Match on the URL without its query string, like a
            // real server would.
            let key = request.url.split('?').next().unwrap_or(&request.url);
            self.responses
                .borrow()
                .get(key)
                .cloned()
                .unwrap_or_else(|| Err(FetchError::new(FetchErrorKind::NotFound, "not found")))
        }
    }

    fn backend_handle() -> Rc<TestBackend> {
        Rc::new(TestBackend::new())
    }

    #[test]
    fn url_variables_encode_decode_roundtrip() {
        let mut variables = URLVariables::new();
        variables.set("hello", "world");
        variables.set("sp ace", "a b");
        variables.set("sym", "a=b&c");
        assert_eq!(
            variables.encode(),
            "hello=world&sp+ace=a+b&sym=a%3Db%26c"
        );
        let decoded = URLVariables::decode("hello=world&sp+ace=a+b&sym=a%3Db%26c");
        assert_eq!(decoded.get_string("hello"), Some("world".to_string()));
        assert_eq!(decoded.get_string("sp ace"), Some("a b".to_string()));
        assert_eq!(decoded.get_string("sym"), Some("a=b&c".to_string()));
    }

    #[test]
    fn url_variables_utf8_and_duplicates() {
        let decoded = URLVariables::decode("%F0%9F%98%AD=0&%F0%9F%98%AD=%F0%9F%98%AD&%F0%9F%98%AD=2");
        assert_eq!(
            decoded.get("😭").unwrap(),
            &VariableValue::List(vec!["0".to_string(), "😭".to_string(), "2".to_string()])
        );
        let mut variables = URLVariables::new();
        variables.set_list("foo", vec!["0".to_string(), "1".to_string(), "2".to_string()]);
        assert_eq!(variables.encode(), "foo=0&foo=1&foo=2");
        assert_eq!(variables.get_list("foo").unwrap().len(), 3);
    }

    #[test]
    fn url_variables_edge_cases() {
        let decoded = URLVariables::decode("a&b=&c=1&&d=2");
        assert_eq!(decoded.get_string("a"), Some("".to_string()));
        assert_eq!(decoded.get_string("b"), Some("".to_string()));
        assert_eq!(decoded.len(), 4);
        let decoded = URLVariables::decode("bad=%zz%1");
        assert_eq!(decoded.get_string("bad"), Some("%zz%1".to_string()));
        let decoded = URLVariables::decode("plus=a+b");
        assert_eq!(decoded.get_string("plus"), Some("a b".to_string()));
        let mut variables = URLVariables::new();
        assert!(variables.is_empty());
        variables.set("k", "v");
        assert!(variables.remove("k"));
        assert!(variables.is_empty());
        assert!(!variables.remove("k"));
    }

    #[test]
    fn url_request_defaults_and_method_validation() {
        let request = URLRequest::new("http://example.com/");
        assert_eq!(request.method, "GET");
        assert_eq!(request.content_type, "application/x-www-form-urlencoded");
        assert!(request.data.is_none());
        let mut request = URLRequest::new("http://example.com/");
        assert!(request.set_method("post").is_ok());
        assert_eq!(request.method, "post");
        assert!(matches!(request.set_method("PoST"), Err(LoaderError::InvalidValue(_))));
        assert!(matches!(request.set_method("PUT"), Err(LoaderError::InvalidValue(_))));
        assert!(matches!(request.set_method("DELETE"), Err(LoaderError::InvalidValue(_))));
    }

    #[test]
    fn url_request_headers_and_body() {
        let mut request = URLRequest::new("http://example.com/post");
        request.request_headers.push(URLRequestHeader::new("X-Test", "yes"));
        let mut variables = URLVariables::new();
        variables.set("a", "1");
        request.data = Some(RequestData::Variables(variables));
        let fetch = request.to_fetch_request().unwrap();
        assert_eq!(fetch.headers, vec![("X-Test".to_string(), "yes".to_string())]);
        assert_eq!(fetch.body, Some(b"a=1".to_vec()));
        let empty = URLRequest::default();
        assert!(matches!(empty.to_fetch_request(), Err(LoaderError::NullParameter(_))));
    }

    #[test]
    fn loader_context_and_domains() {
        let context = LoaderContext::new();
        assert!(context.check_policy_file);
        assert!(!context.allow_code_import);
        assert!(context.security_domain.is_none());
        let mut domain = ApplicationDomain::new("app");
        assert!(!domain.has_definition("Foo"));
        domain.define("Foo", "bar");
        assert!(domain.has_definition("Foo"));
        assert_eq!(domain.get_definition("Foo"), Some("bar"));
        assert!(ApplicationDomain::current_domain().is_current_domain);
        let security = SecurityDomain::new("sec", "example.com");
        assert_eq!(security.domain, "example.com");
        assert!(security.application_domain.is_none());
    }

    #[test]
    fn loader_load_event_sequence_and_properties() {
        let backend = backend_handle();
        let body = b"FWS\x0a\x00\x00\x00\x00".to_vec();
        backend.respond("http://example.com/movie.swf", 200, body.clone());
        let mut loader = Loader::new(backend.clone());
        loader
            .load(
                &URLRequest::new("http://example.com/movie.swf?paramOne=ValOne&paramTwo=ValTwo"),
                None,
                Some("http://example.com/root.swf"),
            )
            .unwrap();
        let info = &loader.content_loader_info;
        assert_eq!(loader.state, LoaderState::Loaded);
        assert_eq!(info.bytes_loaded, body.len() as u32);
        assert_eq!(info.bytes_total, body.len() as u32);
        assert_eq!(info.swf_version, 0x0a);
        assert_eq!(info.parameters.get_string("paramOne"), Some("ValOne".to_string()));
        assert_eq!(info.loader_url.as_deref(), Some("http://example.com/root.swf"));
        assert!(matches!(info.content, Some(ContentKind::Swf { .. })));
        let names: Vec<&str> = info.events.iter().map(|event| event.name()).collect();
        assert_eq!(names, vec!["open", "progress", "progress", "init", "httpStatus", "complete"]);
        assert!(info.init_event_fired);
    }

    #[test]
    fn loader_load_bytes_sequence() {
        let backend = backend_handle();
        let mut loader = Loader::new(backend);
        loader.load_bytes(&[0x89, b'P', b'N', b'G', 1, 2, 3], None).unwrap();
        let info = &loader.content_loader_info;
        let names: Vec<&str> = info.events.iter().map(|event| event.name()).collect();
        assert_eq!(names, vec!["open", "progress", "progress", "init", "complete"]);
        assert_eq!(info.url, None);
        assert!(matches!(&info.content, Some(ContentKind::Image { format, .. }) if format == "png"));
        assert_eq!(info.bytes.as_ref().map(|bytes| bytes.len()), Some(7));
    }

    #[test]
    fn loader_backend_error_fires_io_error() {
        let backend = backend_handle();
        backend.fail(
            "http://example.com/missing.swf",
            FetchError::new(FetchErrorKind::NotFound, "404 Not Found"),
        );
        let mut loader = Loader::new(backend);
        assert!(loader.load(&URLRequest::new("http://example.com/missing.swf"), None, None).is_err());
        assert_eq!(loader.state, LoaderState::Unloaded);
        let names: Vec<&str> = loader.content_loader_info.events.iter().map(|event| event.name()).collect();
        assert_eq!(names, vec!["open", "progress", "ioError"]);
    }

    #[test]
    fn loader_security_error_and_unload() {
        let backend = backend_handle();
        backend.fail(
            "http://example.com/secret.swf",
            FetchError::new(FetchErrorKind::Security, "sandbox violation"),
        );
        let mut loader = Loader::new(backend);
        assert!(loader.load(&URLRequest::new("http://example.com/secret.swf"), None, None).is_err());
        assert!(loader.content_loader_info.events.iter().any(|event| matches!(event, LoaderEvent::SecurityError { .. })));
        // Successful load then unload.
        let backend2 = backend_handle();
        backend2.respond("http://example.com/ok.swf", 200, b"FWS\x0a".to_vec());
        let mut loader2 = Loader::new(backend2);
        loader2.load(&URLRequest::new("http://example.com/ok.swf"), None, None).unwrap();
        loader2.unload();
        assert_eq!(loader2.state, LoaderState::Unloaded);
        assert!(loader2.content().is_none());
        assert!(loader2.content_loader_info.events.iter().any(|event| matches!(event, LoaderEvent::Unload)));
        assert!(matches!(loader2.add_child(), Err(LoaderError::LoaderMethodNotImplemented)));
    }

    #[test]
    fn loader_close_blocks_further_loads() {
        let backend = backend_handle();
        backend.respond("http://example.com/a.swf", 200, b"FWS\x0a".to_vec());
        let mut loader = Loader::new(backend);
        loader.close();
        assert!(loader.load(&URLRequest::new("http://example.com/a.swf"), None, None).is_err());
        assert!(loader.load_bytes(&[1, 2, 3], None).is_err());
    }

    #[test]
    fn loader_context_parameters_override_url() {
        let backend = backend_handle();
        backend.respond("http://example.com/m.swf", 200, b"FWS\x0a".to_vec());
        let mut parameters = URLVariables::new();
        parameters.set("fromContext", "yes");
        let context = LoaderContext {
            parameters: Some(parameters),
            ..LoaderContext::default()
        };
        let mut loader = Loader::new(backend);
        loader
            .load(&URLRequest::new("http://example.com/m.swf?fromUrl=1"), Some(&context), None)
            .unwrap();
        assert_eq!(
            loader.content_loader_info.parameters.get_string("fromContext"),
            Some("yes".to_string())
        );
        assert_eq!(loader.content_loader_info.parameters.get_string("fromUrl"), None);
    }

    #[test]
    fn url_loader_text_and_progress() {
        let backend = backend_handle();
        let body = vec![b'x'; 600];
        backend.respond("http://example.com/data.txt", 200, body);
        let mut loader = URLLoader::new(backend);
        loader.load(&URLRequest::new("http://example.com/data.txt")).unwrap();
        assert_eq!(loader.data, LoaderData::Text("x".repeat(600)));
        assert_eq!(loader.bytes_loaded, 600);
        assert_eq!(loader.bytes_total, 600);
        let names: Vec<&str> = loader.events.iter().map(|event| event.name()).collect();
        // Initial (0, 0) progress plus one per 256-byte chunk.
        assert_eq!(
            names,
            vec!["open", "progress", "progress", "progress", "progress", "complete"]
        );
        let progresses: Vec<(u32, u32)> = loader
            .events
            .iter()
            .filter_map(|event| match event {
                LoaderEvent::Progress { bytes_loaded, bytes_total } => Some((*bytes_loaded, *bytes_total)),
                _ => None,
            })
            .collect();
        assert_eq!(progresses, vec![(0, 0), (256, 600), (512, 600), (600, 600)]);
    }

    #[test]
    fn url_loader_binary_and_variables_formats() {
        let backend = backend_handle();
        backend.respond("http://example.com/blob", 200, vec![1, 2, 3, 4]);
        let mut loader = URLLoader::new(backend);
        loader.set_data_format(url_loader_data_format::BINARY).unwrap();
        loader.load(&URLRequest::new("http://example.com/blob")).unwrap();
        assert_eq!(loader.data, LoaderData::Binary(vec![1, 2, 3, 4]));

        let backend = backend_handle();
        backend.respond("http://example.com/vars", 200, b"a=1&a=2&b=hi+there".to_vec());
        let mut loader = URLLoader::new(backend);
        loader.set_data_format(url_loader_data_format::VARIABLES).unwrap();
        loader.load(&URLRequest::new("http://example.com/vars")).unwrap();
        if let LoaderData::Variables(variables) = &loader.data {
            assert_eq!(variables.get_list("a").unwrap(), vec!["1".to_string(), "2".to_string()]);
            assert_eq!(variables.get_string("b"), Some("hi there".to_string()));
        } else {
            panic!("expected variables data");
        }
    }

    #[test]
    fn url_loader_json_format() {
        let backend = backend_handle();
        backend.respond("http://example.com/data.json", 200, br#"{"name": "flash", "n": [1, 2]}"#.to_vec());
        let mut loader = URLLoader::new(backend);
        loader.set_data_format(url_loader_data_format::JSON).unwrap();
        loader.load(&URLRequest::new("http://example.com/data.json")).unwrap();
        assert!(matches!(loader.data, LoaderData::Json(_)));

        let backend = backend_handle();
        backend.respond("http://example.com/bad.json", 200, b"not json".to_vec());
        let mut loader = URLLoader::new(backend);
        loader.set_data_format(url_loader_data_format::JSON).unwrap();
        assert!(loader.load(&URLRequest::new("http://example.com/bad.json")).is_err());
        assert!(matches!(loader.set_data_format("xml"), Err(LoaderError::InvalidValue(_))));
    }

    #[test]
    fn url_loader_error_events() {
        let backend = backend_handle();
        backend.fail(
            "http://example.com/missing.txt",
            FetchError::new(FetchErrorKind::NotFound, "404"),
        );
        let mut loader = URLLoader::new(backend);
        assert!(loader.load(&URLRequest::new("http://example.com/missing.txt")).is_err());
        let names: Vec<&str> = loader.events.iter().map(|event| event.name()).collect();
        assert_eq!(names, vec!["open", "progress", "ioError"]);
        loader.close();
        assert!(loader.load(&URLRequest::new("http://example.com/missing.txt")).is_err());
    }

    #[test]
    fn url_stream_read_and_eof() {
        let backend = backend_handle();
        backend.respond("http://example.com/stream", 200, b"abcdef".to_vec());
        let mut stream = URLStream::new(backend);
        assert_eq!(stream.bytes_available(), 0);
        assert!(matches!(stream.read_bytes(1), Err(LoaderError::StreamNotOpen)));
        stream.open(&URLRequest::new("http://example.com/stream")).unwrap();
        assert_eq!(stream.bytes_available(), 6);
        assert_eq!(stream.read_bytes(2).unwrap(), b"ab".to_vec());
        assert_eq!(stream.bytes_available(), 4);
        assert!(matches!(stream.read_bytes(5), Err(LoaderError::EndOfFile)));
        assert_eq!(stream.read_bytes(4).unwrap(), b"cdef".to_vec());
        assert!(matches!(stream.read_bytes(1), Err(LoaderError::EndOfFile)));
        stream.close();
        assert!(matches!(stream.read_bytes(1), Err(LoaderError::StreamNotOpen)));
    }

    #[test]
    fn url_stream_error_event() {
        let backend = backend_handle();
        backend.fail(
            "http://example.com/bad",
            FetchError::new(FetchErrorKind::Io, "connection reset"),
        );
        let mut stream = URLStream::new(backend);
        assert!(stream.open(&URLRequest::new("http://example.com/bad")).is_err());
        assert!(stream.events.iter().any(|event| matches!(event, LoaderEvent::IOError { .. })));
    }

    #[test]
    fn error_display_messages() {
        assert!(LoaderError::StreamNotOpen.to_string().contains("#2029"));
        assert!(LoaderError::EndOfFile.to_string().contains("#2030"));
        assert!(LoaderError::LoaderMethodNotImplemented.to_string().contains("#2069"));
        assert!(LoaderError::InvalidValue("method".to_string()).to_string().contains("#2008"));
        assert!(LoaderError::NetworkingDisabled("Loader.load".to_string()).to_string().contains("#2146"));
        assert!(LoaderError::NullParameter("url".to_string()).to_string().contains("#2007"));
    }

    #[test]
    fn loader_info_defaults_before_load() {
        let info = LoaderInfo::default();
        assert_eq!(info.bytes_loaded, 0);
        assert_eq!(info.bytes_total, 0);
        assert!(info.url.is_none());
        assert!(info.parameters.is_empty());
        assert!(info.events.is_empty());
    }

    #[test]
    fn url_variables_get_single_and_list() {
        let mut variables = URLVariables::new();
        variables.set("one", "1");
        variables.set_list("many", vec!["a".to_string(), "b".to_string()]);
        assert_eq!(variables.get_string("one"), Some("1".to_string()));
        assert_eq!(variables.get_string("many"), None);
        assert_eq!(variables.get_list("one"), Some(vec!["1".to_string()]));
        assert_eq!(variables.keys(), vec!["one".to_string(), "many".to_string()]);
        assert_eq!(variables.entries().len(), 2);
    }

    #[test]
    fn url_variables_unreserved_chars_and_tilde() {
        let mut variables = URLVariables::new();
        variables.set("a-b_c.d~e", "AZaz09");
        assert_eq!(variables.encode(), "a-b_c.d~e=AZaz09");
        let decoded = URLVariables::decode("k=%2F%3F%23");
        assert_eq!(decoded.get_string("k"), Some("/ ?#".replace(' ', "").to_string()));
    }

    #[test]
    fn url_variables_empty_value_and_key_only() {
        let decoded = URLVariables::decode("a=");
        assert_eq!(decoded.get_string("a"), Some(String::new()));
        assert_eq!(decoded.encode(), "a=");
        let empty = URLVariables::new();
        assert_eq!(empty.encode(), "");
    }

    #[test]
    fn url_request_digest_and_content_type() {
        let mut request = URLRequest::new("http://example.com/");
        request.digest = Some("md5:abc123".to_string());
        request.content_type = "application/json".to_string();
        assert_eq!(request.digest.as_deref(), Some("md5:abc123"));
        assert_eq!(request.content_type, "application/json");
        request.set_url(None);
        assert!(request.url.is_none());
    }

    #[test]
    fn url_request_text_and_bytes_data() {
        let mut request = URLRequest::new("http://example.com/");
        request.data = Some(RequestData::Text("hello".to_string()));
        assert_eq!(request.body_bytes(), Some(b"hello".to_vec()));
        request.data = Some(RequestData::Bytes(vec![0, 1, 2]));
        assert_eq!(request.body_bytes(), Some(vec![0, 1, 2]));
        request.data = None;
        assert_eq!(request.body_bytes(), None);
    }

    #[test]
    fn loader_context_security_and_import() {
        let mut context = LoaderContext::new();
        context.allow_code_import = true;
        context.security_domain = Some(SecurityDomain::new("sec", "example.com"));
        assert!(context.allow_code_import);
        assert_eq!(context.security_domain.as_ref().unwrap().domain, "example.com");
        let mut domain = ApplicationDomain::new("child");
        domain.define("Thing", "value");
        context.application_domain = Some(domain);
        assert_eq!(context.application_domain.as_ref().unwrap().get_definition("Thing"), Some("value"));
    }

    #[test]
    fn loader_load_null_url_is_2007() {
        let backend = backend_handle();
        let mut loader = Loader::new(backend);
        assert!(matches!(
            loader.load(&URLRequest::default(), None, None),
            Err(LoaderError::NullParameter(_))
        ));
    }

    #[test]
    fn loader_networking_disabled_is_2146() {
        let backend = backend_handle();
        let mut loader = Loader::new(backend);
        loader.content_loader_info.networking_disabled = true;
        assert!(matches!(
            loader.load(&URLRequest::new("http://example.com/a.swf"), None, None),
            Err(LoaderError::NetworkingDisabled(_))
        ));
    }

    #[test]
    fn loader_content_detection_jpeg_and_gif() {
        let backend = backend_handle();
        let mut loader = Loader::new(backend);
        loader.load_bytes(&[0xFF, 0xD8, 0xFF, 0xE0, 1], None).unwrap();
        assert!(matches!(loader.content(), Some(ContentKind::Image { format, .. }) if format == "jpeg"));
        loader.load_bytes(b"GIF89a1234", None).unwrap();
        assert!(matches!(loader.content(), Some(ContentKind::Image { format, .. }) if format == "gif"));
        loader.load_bytes(b"plain text", None).unwrap();
        assert_eq!(loader.content(), Some(&ContentKind::Unknown));
    }

    #[test]
    fn loader_unload_and_stop_clears_state() {
        let backend = backend_handle();
        backend.respond("http://example.com/a.swf", 200, b"FWS\x0a".to_vec());
        let mut loader = Loader::new(backend);
        loader.load(&URLRequest::new("http://example.com/a.swf"), None, None).unwrap();
        loader.unload_and_stop(true);
        assert_eq!(loader.state, LoaderState::Unloaded);
        assert!(loader.content().is_none());
        assert!(!loader.content_loader_info.init_event_fired);
    }

    #[test]
    fn loader_context_application_domain_propagates() {
        let backend = backend_handle();
        backend.respond("http://example.com/m.swf", 200, b"FWS\x0a".to_vec());
        let context = LoaderContext {
            application_domain: Some(ApplicationDomain::new("child")),
            ..LoaderContext::default()
        };
        let mut loader = Loader::new(backend);
        loader.load(&URLRequest::new("http://example.com/m.swf"), Some(&context), None).unwrap();
        assert_eq!(loader.content_loader_info.application_domain.as_ref().unwrap().id, "child");
    }

    #[test]
    fn loader_http_status_event_carries_status() {
        let backend = backend_handle();
        backend.respond("http://example.com/m.swf", 404, b"FWS\x0a".to_vec());
        let mut loader = Loader::new(backend);
        loader.load(&URLRequest::new("http://example.com/m.swf"), None, None).unwrap();
        let status = loader.content_loader_info.events.iter().find_map(|event| match event {
            LoaderEvent::HttpStatus { status, .. } => Some(*status),
            _ => None,
        });
        assert_eq!(status, Some(404));
    }

    #[test]
    fn url_loader_open_alias_and_close() {
        let backend = backend_handle();
        backend.respond("http://example.com/t.txt", 200, b"data".to_vec());
        let mut loader = URLLoader::new(backend);
        loader.open(&URLRequest::new("http://example.com/t.txt")).unwrap();
        assert_eq!(loader.data, LoaderData::Text("data".to_string()));
        assert_eq!(loader.status, 200);
        loader.close();
        assert_eq!(loader.data, LoaderData::Text(String::new()));
        assert_eq!(loader.bytes_loaded, 0);
    }

    #[test]
    fn url_loader_empty_body_progress() {
        let backend = backend_handle();
        backend.respond("http://example.com/empty", 200, Vec::new());
        let mut loader = URLLoader::new(backend);
        loader.load(&URLRequest::new("http://example.com/empty")).unwrap();
        let names: Vec<&str> = loader.events.iter().map(|event| event.name()).collect();
        assert_eq!(names, vec!["open", "progress", "complete"]);
        assert_eq!(loader.bytes_total, 0);
    }

    #[test]
    fn url_loader_invalid_data_format() {
        let mut loader = URLLoader::new(backend_handle());
        assert!(matches!(loader.set_data_format("xml"), Err(LoaderError::InvalidValue(_))));
        assert!(loader.set_data_format(url_loader_data_format::TEXT).is_ok());
        assert_eq!(loader.data_format, "text");
    }

    #[test]
    fn url_stream_open_success_and_bytes_available() {
        let backend = backend_handle();
        backend.respond("http://example.com/s", 200, b"0123456789".to_vec());
        let mut stream = URLStream::new(backend);
        assert_eq!(stream.url, None);
        stream.open(&URLRequest::new("http://example.com/s")).unwrap();
        assert_eq!(stream.url.as_deref(), Some("http://example.com/s"));
        assert_eq!(stream.bytes_available(), 10);
        assert_eq!(stream.events.len(), 1);
        assert!(matches!(stream.events[0], LoaderEvent::Open));
    }

    #[test]
    fn loader_event_names_cover_all_variants() {
        assert_eq!(LoaderEvent::Open.name(), "open");
        assert_eq!(LoaderEvent::Progress { bytes_loaded: 1, bytes_total: 2 }.name(), "progress");
        assert_eq!(LoaderEvent::Init.name(), "init");
        assert_eq!(LoaderEvent::Complete.name(), "complete");
        assert_eq!(LoaderEvent::HttpStatus { status: 200, redirected: false, response_url: None }.name(), "httpStatus");
        assert_eq!(LoaderEvent::IOError { text: String::new() }.name(), "ioError");
        assert_eq!(LoaderEvent::SecurityError { text: String::new() }.name(), "securityError");
        assert_eq!(LoaderEvent::Unload.name(), "unload");
    }

    #[test]
    fn fetch_error_with_status() {
        let error = FetchError::with_status(FetchErrorKind::NotFound, 404, "missing");
        assert_eq!(error.status, Some(404));
        assert_eq!(error.kind, FetchErrorKind::NotFound);
        let error = FetchError::new(FetchErrorKind::Io, "boom");
        assert_eq!(error.status, None);
    }

    #[test]
    fn loader_info_app_and_shared_events_defaults() {
        let info = LoaderInfo::default();
        assert!(info.app.is_none());
        assert!(info.shared_events.is_empty());
        assert!(info.root_domain.is_none());
        assert_eq!(info.frame_rate, 0);
        assert_eq!(info.width, 0);
    }

    #[test]
    fn url_variables_decode_empty_query() {
        let decoded = URLVariables::decode("");
        assert!(decoded.is_empty());
        assert_eq!(decoded.encode(), "");
        let decoded = URLVariables::decode("&&&");
        assert!(decoded.is_empty());
    }

    #[test]
    fn loader_sends_method_and_body_to_backend() {
        let backend = backend_handle();
        backend.respond("http://example.com/submit", 200, b"ok".to_vec());
        let mut request = URLRequest::new("http://example.com/submit");
        request.set_method("POST").unwrap();
        let mut variables = URLVariables::new();
        variables.set("field", "value");
        request.data = Some(RequestData::Variables(variables));
        let mut loader = URLLoader::new(backend.clone());
        loader.load(&request).unwrap();
        let sent = backend.last_request.borrow().clone().unwrap();
        assert_eq!(sent.method, "POST");
        assert_eq!(sent.body, Some(b"field=value".to_vec()));
    }
}
