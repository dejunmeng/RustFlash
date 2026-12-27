//! Clean-room, std-only model of `flash.net.Socket`,
//! `flash.net.XMLSocket`, and `flash.net.URLStream` /
//! `SocketEvent` state machines for later AVM2 integration.
//! Reference: Ruffle `tools/ruffle_ref/core/src/avm2/globals/
//! flash/net/{Socket.as,XMLSocket.as,socket.rs}`.
//!
//! Integration notes for `src/avm2.rs`:
//! * `Socket` is a binary stream over a host `SocketBackend`;
//!   the model buffers written bytes and pulls inbound bytes
//!   from the backend via `Socket::poll` (no threads).
//! * Reads follow `Endian` (default `bigEndian`) and
//!   `objectEncoding` (0 = AMF0, 3 = AMF3; `read_object` /
//!   `write_object` are TODO hooks reserving the encoding).
//! * `XMLSocket` is line/NUL-delimited: incoming bytes are
//!   split on `0x00`; each complete chunk dispatches a
//!   `DataEvent` (legacy `onData`) and, when the accumulated
//!   text forms a complete XML element, an `onXML` event.
//! * Events mirror Flash: `SocketEvent.CONNECT` / `CLOSE` /
//!   `DATA`, `ProgressEvent.SOCKET_DATA`, `IOErrorEvent`,
//!   `SecurityErrorEvent` (sandbox violations), and for
//!   `URLStream` the `open`/`progress`/`complete`/`ioError`/
//!   `securityError`/`httpStatus` sequence.
//! * Error numbers: #2037 incorrect sequence, #2029 stream
//!   not open, #2030 end of file, #2048 sandbox violation,
//!   #2146 networking disabled, #2008 invalid value,
//!   #2007 null parameter.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_socket_model.rs`.

use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketError {
    /// Error #2008: Parameter must be one of the accepted values.
    InvalidValue(String),
    /// Error #2007: Parameter must be non-null.
    NullParameter(String),
    /// Error #2004: One of the parameters is invalid.
    InvalidParameter(String),
    /// Error #2037: Functions called in incorrect sequence.
    IncorrectSequence,
    /// Error #2029: This URLStream object does not have a stream opened.
    StreamNotOpen,
    /// Error #2030: End of file was encountered.
    EndOfFile,
    /// Error #2048: Security sandbox violation.
    Security(String),
    /// Error #2146: Networking is disabled.
    NetworkingDisabled(String),
    /// Error #2014: Feature is not available at this time.
    NotAvailable,
}

impl fmt::Display for SocketError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SocketError::InvalidValue(parameter) => {
                write!(f, "Error #2008: Parameter {parameter} must be one of the accepted values.")
            }
            SocketError::NullParameter(parameter) => {
                write!(f, "Error #2007: Parameter {parameter} must be non-null.")
            }
            SocketError::InvalidParameter(detail) => {
                write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
            }
            SocketError::IncorrectSequence => {
                write!(f, "Error #2037: Functions called in incorrect sequence, or earlier call was unsuccessful.")
            }
            SocketError::StreamNotOpen => {
                write!(f, "Error #2029: This URLStream object does not have a stream opened.")
            }
            SocketError::EndOfFile => {
                write!(f, "Error #2030: End of file was encountered.")
            }
            SocketError::Security(detail) => {
                write!(f, "Error #2048: Security sandbox violation: {detail}")
            }
            SocketError::NetworkingDisabled(method) => {
                write!(f, "Error #2146: Security sandbox violation: {method} cannot be used because networking is disabled.")
            }
            SocketError::NotAvailable => write!(f, "Error #2014: Feature is not available at this time."),
        }
    }
}

impl std::error::Error for SocketError {}

fn invalid_value(parameter: impl Into<String>) -> SocketError {
    SocketError::InvalidValue(parameter.into())
}

// ---------------------------------------------------------------------------
// Endian / ObjectEncoding
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Endian {
    #[default]
    BigEndian,
    LittleEndian,
}

impl Endian {
    pub fn name(&self) -> &'static str {
        match self {
            Endian::BigEndian => "bigEndian",
            Endian::LittleEndian => "littleEndian",
        }
    }

    pub fn from_name(name: &str) -> Result<Endian, SocketError> {
        match name {
            "bigEndian" => Ok(Endian::BigEndian),
            "littleEndian" => Ok(Endian::LittleEndian),
            _ => Err(invalid_value("endian")),
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ObjectEncoding {
    #[default]
    Amf0,
    Amf3,
}

impl ObjectEncoding {
    pub fn from_code(code: u32) -> Result<ObjectEncoding, SocketError> {
        match code {
            0 => Ok(ObjectEncoding::Amf0),
            3 => Ok(ObjectEncoding::Amf3),
            _ => Err(invalid_value("objectEncoding")),
        }
    }

    pub fn code(&self) -> u32 {
        match self {
            ObjectEncoding::Amf0 => 0,
            ObjectEncoding::Amf3 => 3,
        }
    }
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketEventKind {
    Connect,
    Close,
    Data { bytes_loaded: u32 },
    SocketData { bytes_loaded: u32, bytes_total: u32 },
    IoError { message: String },
    SecurityError { message: String },
    Complete,
    Open,
    Progress { bytes_loaded: u32, bytes_total: u32 },
    HttpStatus { status: i32 },
}

impl SocketEventKind {
    pub fn event_type(&self) -> &'static str {
        match self {
            SocketEventKind::Connect => "connect",
            SocketEventKind::Close => "close",
            SocketEventKind::Data { .. } => "data",
            SocketEventKind::SocketData { .. } => "socketData",
            SocketEventKind::IoError { .. } => "ioError",
            SocketEventKind::SecurityError { .. } => "securityError",
            SocketEventKind::Complete => "complete",
            SocketEventKind::Open => "open",
            SocketEventKind::Progress { .. } => "progress",
            SocketEventKind::HttpStatus { .. } => "httpStatus",
        }
    }
}

// ---------------------------------------------------------------------------
// Backend
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectRequest {
    pub host: String,
    pub port: u16,
}

#[derive(Clone, Debug, PartialEq)]
pub enum SocketFetchErrorKind {
    NotFound,
    Security,
    Io,
    InvalidHost,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SocketFetchError {
    pub kind: SocketFetchErrorKind,
    pub message: String,
}

impl SocketFetchError {
    pub fn new(kind: SocketFetchErrorKind, message: impl Into<String>) -> SocketFetchError {
        SocketFetchError {
            kind,
            message: message.into(),
        }
    }
}

/// Host-supplied socket backend. `connect` establishes the
/// session; `read_available` returns newly arrived inbound
/// bytes; `send` accepts outbound bytes.
pub trait SocketBackend {
    fn connect(&mut self, request: &ConnectRequest) -> Result<(), SocketFetchError>;
    fn read_available(&mut self) -> Vec<u8>;
    fn send(&mut self, data: &[u8]) -> Result<(), SocketFetchError>;
    fn shutdown(&mut self);
}

// ---------------------------------------------------------------------------
// Socket
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SocketState {
    #[default]
    Closed,
    Connecting,
    Connected,
}

pub struct Socket {
    pub host: Option<String>,
    pub port: u16,
    pub timeout: u32,
    pub endian: Endian,
    pub object_encoding: ObjectEncoding,
    pub state: SocketState,
    pub events: Vec<SocketEventKind>,
    pub networking_disabled: bool,
    inbound: Vec<u8>,
    outbound: Vec<u8>,
    backend: Option<Rc<std::cell::RefCell<dyn SocketBackend>>>,
}

impl Default for Socket {
    fn default() -> Socket {
        Socket {
            host: None,
            port: 0,
            timeout: 20000,
            endian: Endian::BigEndian,
            object_encoding: ObjectEncoding::Amf0,
            state: SocketState::Closed,
            events: Vec::new(),
            networking_disabled: false,
            inbound: Vec::new(),
            outbound: Vec::new(),
            backend: None,
        }
    }
}

impl Socket {
    pub fn new() -> Socket {
        Socket::default()
    }

    pub fn with_backend(backend: Rc<std::cell::RefCell<dyn SocketBackend>>) -> Socket {
        Socket {
            backend: Some(backend),
            ..Default::default()
        }
    }

    pub fn connected(&self) -> bool {
        self.state == SocketState::Connected
    }

    pub fn bytes_available(&self) -> u32 {
        self.inbound.len() as u32
    }

    pub fn bytes_pending(&self) -> u32 {
        self.outbound.len() as u32
    }

    pub fn set_endian(&mut self, endian: &str) -> Result<(), SocketError> {
        self.endian = Endian::from_name(endian)?;
        Ok(())
    }

    pub fn set_object_encoding(&mut self, code: u32) -> Result<(), SocketError> {
        self.object_encoding = ObjectEncoding::from_code(code)?;
        Ok(())
    }

    pub fn connect(&mut self, host: &str, port: u16) -> Result<(), SocketError> {
        if host.is_empty() {
            return Err(SocketError::NullParameter("host".to_string()));
        }
        if self.networking_disabled {
            return Err(SocketError::NetworkingDisabled("Socket.connect".to_string()));
        }
        self.host = Some(host.to_string());
        self.port = port;
        self.state = SocketState::Connecting;
        let backend = match self.backend.clone() {
            Some(backend) => backend,
            None => {
                self.state = SocketState::Connected;
                self.events.push(SocketEventKind::Connect);
                return Ok(());
            }
        };
        let request = ConnectRequest {
            host: host.to_string(),
            port,
        };
        let connect_result = {
            let mut guard = backend.borrow_mut();
            guard.connect(&request)
        };
        match connect_result {
            Ok(()) => {
                self.state = SocketState::Connected;
                self.events.push(SocketEventKind::Connect);
                Ok(())
            }
            Err(error) => {
                self.state = SocketState::Closed;
                match error.kind {
                    SocketFetchErrorKind::Security => {
                        self.events.push(SocketEventKind::SecurityError {
                            message: error.message,
                        });
                        Err(SocketError::Security("connect".to_string()))
                    }
                    _ => {
                        self.events.push(SocketEventKind::IoError {
                            message: error.message,
                        });
                        Err(SocketError::NotAvailable)
                    }
                }
            }
        }
    }

    /// Pull newly arrived bytes from the backend (host
    /// callback) and emit `socketData` when bytes arrived.
    pub fn poll(&mut self) -> usize {
        let Some(backend) = self.backend.clone() else {
            return 0;
        };
        let bytes = backend.borrow_mut().read_available();
        let count = bytes.len();
        if count > 0 {
            self.inbound.extend_from_slice(&bytes);
            self.events.push(SocketEventKind::SocketData {
                bytes_loaded: count as u32,
                bytes_total: self.bytes_available(),
            });
        }
        count
    }

    fn require_connected(&self) -> Result<(), SocketError> {
        if !self.connected() {
            Err(SocketError::IncorrectSequence)
        } else {
            Ok(())
        }
    }

    fn take_bytes(&mut self, count: usize) -> Result<Vec<u8>, SocketError> {
        if count > self.inbound.len() {
            return Err(SocketError::EndOfFile);
        }
        let bytes: Vec<u8> = self.inbound.drain(..count).collect();
        Ok(bytes)
    }

    // -- Reads ------------------------------------------------------------

    pub fn read_byte(&mut self) -> Result<i8, SocketError> {
        self.require_connected()?;
        Ok(self.take_bytes(1)?[0] as i8)
    }

    pub fn read_unsigned_byte(&mut self) -> Result<u8, SocketError> {
        Ok(self.read_byte()? as u8)
    }

    pub fn read_boolean(&mut self) -> Result<bool, SocketError> {
        Ok(self.read_unsigned_byte()? != 0)
    }

    pub fn read_short(&mut self) -> Result<i16, SocketError> {
        let bytes = self.take_bytes_after_check(2)?;
        Ok(match self.endian {
            Endian::BigEndian => i16::from_be_bytes([bytes[0], bytes[1]]),
            Endian::LittleEndian => i16::from_le_bytes([bytes[0], bytes[1]]),
        })
    }

    pub fn read_unsigned_short(&mut self) -> Result<u16, SocketError> {
        Ok(self.read_short()? as u16)
    }

    pub fn read_int(&mut self) -> Result<i32, SocketError> {
        let bytes = self.take_bytes_after_check(4)?;
        Ok(match self.endian {
            Endian::BigEndian => i32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            Endian::LittleEndian => i32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        })
    }

    pub fn read_unsigned_int(&mut self) -> Result<u32, SocketError> {
        Ok(self.read_int()? as u32)
    }

    pub fn read_float(&mut self) -> Result<f32, SocketError> {
        let bytes = self.take_bytes_after_check(4)?;
        Ok(match self.endian {
            Endian::BigEndian => f32::from_be_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
            Endian::LittleEndian => f32::from_le_bytes([bytes[0], bytes[1], bytes[2], bytes[3]]),
        })
    }

    pub fn read_double(&mut self) -> Result<f64, SocketError> {
        let bytes = self.take_bytes_after_check(8)?;
        Ok(match self.endian {
            Endian::BigEndian => f64::from_be_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]),
            Endian::LittleEndian => f64::from_le_bytes([
                bytes[0], bytes[1], bytes[2], bytes[3], bytes[4], bytes[5], bytes[6], bytes[7],
            ]),
        })
    }

    fn take_bytes_after_check(&mut self, count: usize) -> Result<Vec<u8>, SocketError> {
        self.require_connected()?;
        self.take_bytes(count)
    }

    /// Read a UTF-8 string of `length` bytes (no prefix).
    pub fn read_utf_bytes(&mut self, length: usize) -> Result<String, SocketError> {
        let bytes = self.take_bytes_after_check(length)?;
        Ok(String::from_utf8_lossy(&bytes).into_owned())
    }

    /// Read a u16-length-prefixed UTF-8 string (`writeUTF`).
    pub fn read_utf(&mut self) -> Result<String, SocketError> {
        let length = self.read_unsigned_short()? as usize;
        self.read_utf_bytes(length)
    }

    /// Read a u16-length-prefixed multi-byte string.
    pub fn read_multi_byte(&mut self, length: usize, _charset: &str) -> Result<String, SocketError> {
        self.read_utf_bytes(length)
    }

    pub fn read_bytes(&mut self, offset: usize, length: usize) -> Result<Vec<u8>, SocketError> {
        let _ = offset; // ByteArray position handling is caller-side.
        self.take_bytes_after_check(length)
    }

    /// TODO: decode AMF per `object_encoding`; not implemented
    /// in this standalone model.
    pub fn read_object(&mut self) -> Result<(), SocketError> {
        Err(SocketError::NotAvailable)
    }

    // -- Writes -----------------------------------------------------------

    fn write_raw(&mut self, bytes: &[u8]) {
        self.outbound.extend_from_slice(bytes);
    }

    pub fn write_byte(&mut self, value: i8) {
        self.write_raw(&[value as u8]);
    }

    pub fn write_unsigned_byte(&mut self, value: u8) {
        self.write_raw(&[value]);
    }

    pub fn write_boolean(&mut self, value: bool) {
        self.write_raw(&[u8::from(value)]);
    }

    pub fn write_short(&mut self, value: i16) {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes);
    }

    pub fn write_unsigned_short(&mut self, value: u16) {
        self.write_short(value as i16);
    }

    pub fn write_int(&mut self, value: i32) {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes);
    }

    pub fn write_unsigned_int(&mut self, value: u32) {
        self.write_int(value as i32);
    }

    pub fn write_float(&mut self, value: f32) {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes);
    }

    pub fn write_double(&mut self, value: f64) {
        let bytes = match self.endian {
            Endian::BigEndian => value.to_be_bytes(),
            Endian::LittleEndian => value.to_le_bytes(),
        };
        self.write_raw(&bytes);
    }

    pub fn write_bytes(&mut self, data: &[u8], offset: usize, length: usize) {
        let start = offset.min(data.len());
        let end = (start + length).min(data.len());
        self.write_raw(&data[start..end]);
    }

    pub fn write_utf_bytes(&mut self, value: &str) {
        self.write_raw(value.as_bytes());
    }

    pub fn write_utf(&mut self, value: &str) -> Result<(), SocketError> {
        let bytes = value.as_bytes();
        if bytes.len() > u16::MAX as usize {
            return Err(invalid_value("value"));
        }
        self.write_unsigned_short(bytes.len() as u16);
        self.write_raw(bytes);
        Ok(())
    }

    pub fn write_multi_byte(&mut self, value: &str, _charset: &str) {
        self.write_raw(value.as_bytes());
    }

    /// TODO: encode AMF per `object_encoding`.
    pub fn write_object(&mut self) -> Result<(), SocketError> {
        Err(SocketError::NotAvailable)
    }

    pub fn flush(&mut self) -> Result<(), SocketError> {
        let backend = match self.backend.clone() {
            Some(backend) => backend,
            None => {
                self.outbound.clear();
                return Ok(());
            }
        };
        let pending = std::mem::take(&mut self.outbound);
        let send_result = {
            let mut guard = backend.borrow_mut();
            guard.send(&pending)
        };
        send_result
            .map_err(|error| match error.kind {
                SocketFetchErrorKind::Security => SocketError::Security(error.message),
                _ => SocketError::NotAvailable,
            })
    }

    pub fn close(&mut self) {
        if let Some(backend) = self.backend.clone() {
            backend.borrow_mut().shutdown();
        }
        self.state = SocketState::Closed;
        self.inbound.clear();
        self.outbound.clear();
        self.events.push(SocketEventKind::Close);
    }
}

// ---------------------------------------------------------------------------
// XMLSocket
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum XmlSocketEvent {
    Data { data: String },
    /// Fired when the accumulated buffer forms a complete
    /// XML element (legacy `onXML`).
    Xml { xml: String },
    Connect,
    Close,
    IoError { message: String },
    SecurityError { message: String },
}

impl XmlSocketEvent {
    pub fn event_type(&self) -> &'static str {
        match self {
            XmlSocketEvent::Data { .. } => "data",
            XmlSocketEvent::Xml { .. } => "xml",
            XmlSocketEvent::Connect => "connect",
            XmlSocketEvent::Close => "close",
            XmlSocketEvent::IoError { .. } => "ioError",
            XmlSocketEvent::SecurityError { .. } => "securityError",
        }
    }
}

pub struct XmlSocket {
    pub socket: Socket,
    pub events: Vec<XmlSocketEvent>,
    buffer: Vec<u8>,
}

impl XmlSocket {
    pub fn new() -> XmlSocket {
        XmlSocket {
            socket: Socket::new(),
            events: Vec::new(),
            buffer: Vec::new(),
        }
    }

    pub fn with_backend(backend: Rc<std::cell::RefCell<dyn SocketBackend>>) -> XmlSocket {
        XmlSocket {
            socket: Socket::with_backend(backend),
            events: Vec::new(),
            buffer: Vec::new(),
        }
    }

    pub fn connect(&mut self, host: &str, port: u16) -> Result<(), SocketError> {
        self.socket.connect(host, port)?;
        self.events.push(XmlSocketEvent::Connect);
        Ok(())
    }

    pub fn send(&mut self, data: &str) -> Result<(), SocketError> {
        if !self.socket.connected() {
            return Err(SocketError::IncorrectSequence);
        }
        self.socket.write_utf_bytes(data);
        self.socket.write_byte(0);
        self.socket.flush()
    }

    pub fn close(&mut self) {
        self.socket.close();
        self.buffer.clear();
        self.events.push(XmlSocketEvent::Close);
    }

    /// Feed inbound bytes (host callback) and split on NUL
    /// delimiters, mirroring Ruffle's `socketDataListener`.
    pub fn feed(&mut self, data: &[u8]) {
        self.buffer.extend_from_slice(data);
        loop {
            match self.buffer.iter().position(|&byte| byte == 0) {
                Some(index) => {
                    let chunk: Vec<u8> = self.buffer.drain(..=index).collect();
                    let text = String::from_utf8_lossy(&chunk[..chunk.len() - 1]).into_owned();
                    if text.is_empty() {
                        continue;
                    }
                    self.events.push(XmlSocketEvent::Data { data: text.clone() });
                    if is_complete_xml(&text) {
                        self.events.push(XmlSocketEvent::Xml { xml: text });
                    }
                }
                None => break,
            }
        }
    }

    pub fn buffered_text(&self) -> String {
        String::from_utf8_lossy(&self.buffer).into_owned()
    }
}

impl Default for XmlSocket {
    fn default() -> XmlSocket {
        XmlSocket::new()
    }
}

fn is_complete_xml(text: &str) -> bool {
    let trimmed = text.trim();
    if !trimmed.starts_with('<') || !trimmed.ends_with('>') {
        return false;
    }
    // A very small well-formedness check: balanced open/close
    // tags with matching names, ignoring self-closing tags.
    let mut stack: Vec<String> = Vec::new();
    let mut chars = trimmed.chars().peekable();
    while let Some(ch) = chars.next() {
        if ch == '<' {
            let mut tag = String::new();
            while let Some(&next) = chars.peek() {
                if next == '>' {
                    break;
                }
                tag.push(next);
                chars.next();
            }
            chars.next();
            let tag = tag.trim();
            if let Some(name) = tag.strip_prefix('/') {
                let name = name.trim().split_whitespace().next().unwrap_or("");
                if stack.pop().as_deref() != Some(name) {
                    return false;
                }
            } else if !tag.ends_with('/') && !tag.starts_with('!') && !tag.starts_with('?') {
                let name = tag.split_whitespace().next().unwrap_or("");
                stack.push(name.to_string());
            }
        }
    }
    stack.is_empty()
}

// ---------------------------------------------------------------------------
// URLStream
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum URLStreamDataFormat {
    #[default]
    Text,
    Binary,
    Variables,
}

impl URLStreamDataFormat {
    pub fn from_name(name: &str) -> Result<URLStreamDataFormat, SocketError> {
        match name {
            "text" => Ok(URLStreamDataFormat::Text),
            "binary" => Ok(URLStreamDataFormat::Binary),
            "variables" => Ok(URLStreamDataFormat::Variables),
            _ => Err(invalid_value("dataFormat")),
        }
    }
}

pub struct URLStream {
    pub url: Option<String>,
    pub data_format: URLStreamDataFormat,
    pub bytes_available: u32,
    pub http_status: i32,
    pub events: Vec<SocketEventKind>,
    buffer: Vec<u8>,
    position: usize,
    opened: bool,
}

impl Default for URLStream {
    fn default() -> URLStream {
        URLStream {
            url: None,
            data_format: URLStreamDataFormat::Text,
            bytes_available: 0,
            http_status: 0,
            events: Vec::new(),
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

    pub fn set_data_format(&mut self, format: &str) -> Result<(), SocketError> {
        self.data_format = URLStreamDataFormat::from_name(format)?;
        Ok(())
    }

    pub fn open(&mut self, url: &str) -> Result<(), SocketError> {
        if url.is_empty() {
            return Err(SocketError::NullParameter("url".to_string()));
        }
        self.url = Some(url.to_string());
        self.opened = true;
        self.events.push(SocketEventKind::Open);
        self.events.push(SocketEventKind::Progress {
            bytes_loaded: 0,
            bytes_total: 0,
        });
        Ok(())
    }

    /// Feed fetched bytes; emits `progress`, then `complete`
    /// once `feed_complete` is called.
    pub fn feed(&mut self, data: &[u8]) {
        self.buffer.extend_from_slice(data);
        self.bytes_available = (self.buffer.len() - self.position) as u32;
        self.events.push(SocketEventKind::Progress {
            bytes_loaded: self.buffer.len() as u32,
            bytes_total: self.buffer.len() as u32,
        });
    }

    pub fn feed_http_status(&mut self, status: i32) {
        self.http_status = status;
        self.events.push(SocketEventKind::HttpStatus { status });
    }

    pub fn feed_complete(&mut self) {
        self.events.push(SocketEventKind::Complete);
    }

    pub fn emit_io_error(&mut self, message: impl Into<String>) {
        self.events.push(SocketEventKind::IoError {
            message: message.into(),
        });
    }

    pub fn emit_security_error(&mut self, message: impl Into<String>) {
        self.events.push(SocketEventKind::SecurityError {
            message: message.into(),
        });
    }

    pub fn read_byte(&mut self) -> Result<u8, SocketError> {
        if !self.opened {
            return Err(SocketError::StreamNotOpen);
        }
        match self.buffer.get(self.position) {
            Some(&byte) => {
                self.position += 1;
                self.bytes_available = (self.buffer.len() - self.position) as u32;
                Ok(byte)
            }
            None => Err(SocketError::EndOfFile),
        }
    }

    pub fn read_bytes(&mut self, count: usize) -> Result<Vec<u8>, SocketError> {
        if !self.opened {
            return Err(SocketError::StreamNotOpen);
        }
        let available = self.buffer.len() - self.position;
        if count > available {
            return Err(SocketError::EndOfFile);
        }
        let slice = self.buffer[self.position..self.position + count].to_vec();
        self.position += count;
        self.bytes_available = (self.buffer.len() - self.position) as u32;
        Ok(slice)
    }

    pub fn read_utf_bytes(&mut self, length: usize) -> Result<String, SocketError> {
        Ok(String::from_utf8_lossy(&self.read_bytes(length)?).into_owned())
    }

    pub fn close(&mut self) {
        self.opened = false;
        self.position = 0;
        self.buffer.clear();
        self.bytes_available = 0;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    struct TestBackend {
        inbound: Vec<u8>,
        sent: Vec<u8>,
        fail_connect: Option<SocketFetchErrorKind>,
        shutdown_called: bool,
    }

    impl TestBackend {
        fn new() -> Rc<RefCell<TestBackend>> {
            Rc::new(RefCell::new(TestBackend {
                inbound: Vec::new(),
                sent: Vec::new(),
                fail_connect: None,
                shutdown_called: false,
            }))
        }

        fn with_inbound(bytes: Vec<u8>) -> Rc<RefCell<TestBackend>> {
            let backend = TestBackend::new();
            backend.borrow_mut().inbound = bytes;
            backend
        }
    }

    impl SocketBackend for TestBackend {
        fn connect(&mut self, _request: &ConnectRequest) -> Result<(), SocketFetchError> {
            match &self.fail_connect {
                Some(kind) => Err(SocketFetchError::new(kind.clone(), "connect failed")),
                None => Ok(()),
            }
        }

        fn read_available(&mut self) -> Vec<u8> {
            std::mem::take(&mut self.inbound)
        }

        fn send(&mut self, data: &[u8]) -> Result<(), SocketFetchError> {
            self.sent.extend_from_slice(data);
            Ok(())
        }

        fn shutdown(&mut self) {
            self.shutdown_called = true;
        }
    }

    fn connected_socket() -> (Socket, Rc<RefCell<TestBackend>>) {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.connect("example.com", 1234).unwrap();
        (socket, backend)
    }

    #[test]
    fn socket_defaults() {
        let socket = Socket::new();
        assert_eq!(socket.timeout, 20000);
        assert_eq!(socket.endian, Endian::BigEndian);
        assert_eq!(socket.object_encoding, ObjectEncoding::Amf0);
        assert!(!socket.connected());
        assert_eq!(socket.bytes_available(), 0);
    }

    #[test]
    fn socket_connect_and_close_events() {
        let (mut socket, backend) = connected_socket();
        assert!(socket.connected());
        assert_eq!(socket.events, vec![SocketEventKind::Connect]);
        socket.close();
        assert!(!socket.connected());
        assert_eq!(socket.events.last(), Some(&SocketEventKind::Close));
        assert!(backend.borrow().shutdown_called);
    }

    #[test]
    fn socket_connect_empty_host() {
        let mut socket = Socket::new();
        assert!(matches!(
            socket.connect("", 80),
            Err(SocketError::NullParameter(_))
        ));
    }

    #[test]
    fn socket_connect_networking_disabled() {
        let mut socket = Socket::new();
        socket.networking_disabled = true;
        assert!(matches!(
            socket.connect("example.com", 80),
            Err(SocketError::NetworkingDisabled(_))
        ));
    }

    #[test]
    fn socket_connect_failure_maps_events() {
        let backend = TestBackend::new();
        backend.borrow_mut().fail_connect = Some(SocketFetchErrorKind::Security);
        let mut socket = Socket::with_backend(backend);
        assert!(matches!(
            socket.connect("bad.example", 80),
            Err(SocketError::Security(_))
        ));
        assert_eq!(
            socket.events.last().map(|event| event.event_type()),
            Some("securityError")
        );

        let backend = TestBackend::new();
        backend.borrow_mut().fail_connect = Some(SocketFetchErrorKind::Io);
        let mut socket = Socket::with_backend(backend);
        assert!(socket.connect("bad.example", 80).is_err());
        assert_eq!(
            socket.events.last().map(|event| event.event_type()),
            Some("ioError")
        );
    }

    #[test]
    fn socket_endian_and_encoding_validation() {
        let mut socket = Socket::new();
        assert!(socket.set_endian("littleEndian").is_ok());
        assert_eq!(socket.endian, Endian::LittleEndian);
        assert!(matches!(
            socket.set_endian("middleEndian"),
            Err(SocketError::InvalidValue(_))
        ));
        assert!(socket.set_object_encoding(3).is_ok());
        assert_eq!(socket.object_encoding, ObjectEncoding::Amf3);
        assert!(matches!(
            socket.set_object_encoding(2),
            Err(SocketError::InvalidValue(_))
        ));
        assert_eq!(ObjectEncoding::Amf0.code(), 0);
    }

    #[test]
    fn socket_write_read_roundtrip_big_endian() {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.connect("example.com", 1).unwrap();
        socket.write_int(0x01020304);
        socket.write_short(-2);
        socket.write_float(1.5);
        socket.write_double(2.5);
        socket.write_boolean(true);
        socket.flush().unwrap();
        assert_eq!(backend.borrow().sent[0..4], [1, 2, 3, 4]);
        assert_eq!(backend.borrow().sent[4..6], [0xFF, 0xFE]);
        // Feed the written bytes back as inbound.
        let sent = backend.borrow().sent.clone();
        backend.borrow_mut().inbound = sent;
        socket.poll();
        assert_eq!(socket.read_int().unwrap(), 0x01020304);
        assert_eq!(socket.read_short().unwrap(), -2);
        assert_eq!(socket.read_float().unwrap(), 1.5);
        assert_eq!(socket.read_double().unwrap(), 2.5);
        assert!(socket.read_boolean().unwrap());
    }

    #[test]
    fn socket_little_endian_writes() {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.set_endian("littleEndian").unwrap();
        socket.connect("example.com", 1).unwrap();
        socket.write_int(0x01020304);
        socket.flush().unwrap();
        assert_eq!(backend.borrow().sent, [4, 3, 2, 1]);
        backend.borrow_mut().inbound = vec![4, 3, 2, 1];
        socket.poll();
        assert_eq!(socket.read_int().unwrap(), 0x01020304);
    }

    #[test]
    fn socket_read_utf_roundtrip() {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.connect("example.com", 1).unwrap();
        socket.write_utf("hello").unwrap();
        socket.flush().unwrap();
        let sent = backend.borrow().sent.clone();
        backend.borrow_mut().inbound = sent;
        socket.poll();
        assert_eq!(socket.read_utf().unwrap(), "hello");
        assert_eq!(socket.bytes_available(), 0);
    }

    #[test]
    fn socket_read_requires_connected_and_available() {
        let mut socket = Socket::new();
        assert!(matches!(socket.read_byte(), Err(SocketError::IncorrectSequence)));
        let (mut socket, _backend) = connected_socket();
        assert!(matches!(socket.read_byte(), Err(SocketError::EndOfFile)));
    }

    #[test]
    fn socket_poll_emits_socket_data() {
        let backend = TestBackend::with_inbound(vec![1, 2, 3]);
        let mut socket = Socket::with_backend(backend);
        socket.connect("example.com", 1).unwrap();
        assert_eq!(socket.poll(), 3);
        assert_eq!(socket.bytes_available(), 3);
        assert_eq!(
            socket.events.last(),
            Some(&SocketEventKind::SocketData {
                bytes_loaded: 3,
                bytes_total: 3,
            })
        );
        assert_eq!(socket.read_unsigned_byte().unwrap(), 1);
    }

    #[test]
    fn socket_write_utf_too_long() {
        let mut socket = Socket::new();
        let long = "a".repeat(70000);
        assert!(matches!(
            socket.write_utf(&long),
            Err(SocketError::InvalidValue(_))
        ));
    }

    #[test]
    fn socket_read_object_is_todo() {
        let (mut socket, _backend) = connected_socket();
        assert!(matches!(socket.read_object(), Err(SocketError::NotAvailable)));
        assert!(matches!(socket.write_object(), Err(SocketError::NotAvailable)));
    }

    #[test]
    fn socket_write_bytes_with_offset() {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.write_bytes(&[1, 2, 3, 4], 1, 2);
        socket.flush().unwrap();
        assert_eq!(backend.borrow().sent, [2, 3]);
    }

    #[test]
    fn xml_socket_nul_delimited_data() {
        let mut xml = XmlSocket::new();
        xml.connect("example.com", 1).unwrap();
        xml.feed(b"<msg>hi</msg>\x00plain\x00");
        assert_eq!(
            xml.events,
            vec![
                XmlSocketEvent::Connect,
                XmlSocketEvent::Data {
                    data: "<msg>hi</msg>".to_string(),
                },
                XmlSocketEvent::Xml {
                    xml: "<msg>hi</msg>".to_string(),
                },
                XmlSocketEvent::Data {
                    data: "plain".to_string(),
                },
            ]
        );
    }

    #[test]
    fn xml_socket_buffers_partial() {
        let mut xml = XmlSocket::new();
        xml.connect("example.com", 1).unwrap();
        xml.feed(b"<msg>");
        assert!(xml.events.len() == 1);
        assert_eq!(xml.buffered_text(), "<msg>");
        xml.feed(b"hi</msg>\x00");
        assert_eq!(xml.events.len(), 3);
    }

    #[test]
    fn xml_socket_send_appends_nul() {
        let backend = TestBackend::new();
        let mut xml = XmlSocket::with_backend(backend.clone());
        xml.connect("example.com", 1).unwrap();
        xml.send("<ping/>").unwrap();
        assert_eq!(backend.borrow().sent, b"<ping/>\0".to_vec());
        assert!(matches!(
            XmlSocket::new().send("<ping/>"),
            Err(SocketError::IncorrectSequence)
        ));
    }

    #[test]
    fn xml_socket_close() {
        let mut xml = XmlSocket::new();
        xml.connect("example.com", 1).unwrap();
        xml.close();
        assert_eq!(xml.events.last(), Some(&XmlSocketEvent::Close));
    }

    #[test]
    fn complete_xml_detection() {
        assert!(is_complete_xml("<a><b/></a>"));
        assert!(!is_complete_xml("<a>"));
        assert!(!is_complete_xml("plain"));
        assert!(is_complete_xml("<a/>"));
        assert!(!is_complete_xml("<a></b>"));
    }

    #[test]
    fn url_stream_lifecycle() {
        let mut stream = URLStream::new();
        assert!(matches!(stream.read_byte(), Err(SocketError::StreamNotOpen)));
        stream.open("http://example.com/data.txt").unwrap();
        stream.feed(&[104, 105]);
        stream.feed_http_status(200);
        stream.feed_complete();
        assert_eq!(
            stream.events.iter().map(|event| event.event_type()).collect::<Vec<_>>(),
            vec!["open", "progress", "progress", "httpStatus", "complete"]
        );
        assert_eq!(stream.http_status, 200);
        assert_eq!(stream.read_byte().unwrap(), b'h');
        assert_eq!(stream.bytes_available, 1);
        stream.close();
        assert!(matches!(stream.read_byte(), Err(SocketError::StreamNotOpen)));
    }

    #[test]
    fn url_stream_read_bytes_and_eof() {
        let mut stream = URLStream::new();
        stream.open("http://example.com/x").unwrap();
        stream.feed(b"hello");
        assert_eq!(stream.read_bytes(3).unwrap(), b"hel".to_vec());
        assert!(matches!(stream.read_bytes(3), Err(SocketError::EndOfFile)));
        assert_eq!(stream.read_utf_bytes(2).unwrap(), "lo");
        assert!(matches!(stream.read_byte(), Err(SocketError::EndOfFile)));
    }

    #[test]
    fn url_stream_data_format_and_errors() {
        let mut stream = URLStream::new();
        assert!(stream.set_data_format("binary").is_ok());
        assert!(matches!(
            stream.set_data_format("csv"),
            Err(SocketError::InvalidValue(_))
        ));
        stream.emit_io_error("boom");
        stream.emit_security_error("sandbox");
        assert_eq!(
            stream.events.iter().map(|event| event.event_type()).collect::<Vec<_>>(),
            vec!["ioError", "securityError"]
        );
    }

    #[test]
    fn url_stream_open_empty_url() {
        let mut stream = URLStream::new();
        assert!(matches!(
            stream.open(""),
            Err(SocketError::NullParameter(_))
        ));
    }

    #[test]
    fn socket_event_type_names() {
        assert_eq!(SocketEventKind::Connect.event_type(), "connect");
        assert_eq!(SocketEventKind::Close.event_type(), "close");
        assert_eq!(
            SocketEventKind::SocketData {
                bytes_loaded: 1,
                bytes_total: 2,
            }
            .event_type(),
            "socketData"
        );
        assert_eq!(XmlSocketEvent::Xml { xml: String::new() }.event_type(), "xml");
    }

    #[test]
    fn socket_read_utf_bytes_and_multi_byte() {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.connect("example.com", 1).unwrap();
        socket.write_utf_bytes("abc");
        socket.flush().unwrap();
        let sent = backend.borrow().sent.clone();
        backend.borrow_mut().inbound = sent;
        socket.poll();
        assert_eq!(socket.read_utf_bytes(3).unwrap(), "abc");
    }

    #[test]
    fn socket_read_bytes_and_bytes_pending() {
        let backend = TestBackend::with_inbound(vec![10, 20, 30, 40]);
        let mut socket = Socket::with_backend(backend);
        socket.connect("example.com", 1).unwrap();
        socket.write_byte(1);
        assert_eq!(socket.bytes_pending(), 1);
        socket.flush().unwrap();
        assert_eq!(socket.bytes_pending(), 0);
        socket.poll();
        assert_eq!(socket.read_bytes(0, 2).unwrap(), vec![10, 20]);
        assert_eq!(socket.bytes_available(), 2);
        assert!(matches!(socket.read_bytes(0, 3), Err(SocketError::EndOfFile)));
    }

    #[test]
    fn socket_unsigned_and_boolean_writes() {
        let backend = TestBackend::new();
        let mut socket = Socket::with_backend(backend.clone());
        socket.connect("example.com", 1).unwrap();
        socket.write_unsigned_int(u32::MAX);
        socket.write_unsigned_short(u16::MAX);
        socket.write_boolean(false);
        socket.flush().unwrap();
        let sent = backend.borrow().sent.clone();
        assert_eq!(sent, [0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0xFF, 0x00]);
        backend.borrow_mut().inbound = sent;
        socket.poll();
        assert_eq!(socket.read_unsigned_int().unwrap(), u32::MAX);
        assert_eq!(socket.read_unsigned_short().unwrap(), u16::MAX);
        assert!(!socket.read_boolean().unwrap());
    }

    #[test]
    fn socket_flush_without_backend() {
        let mut socket = Socket::new();
        socket.write_byte(7);
        assert_eq!(socket.bytes_pending(), 1);
        assert!(socket.flush().is_ok());
        assert_eq!(socket.bytes_pending(), 0);
    }

    #[test]
    fn xml_socket_empty_chunk_skipped() {
        let mut xml = XmlSocket::new();
        xml.connect("example.com", 1).unwrap();
        xml.feed(b"\x00\x00");
        assert_eq!(xml.events.len(), 1); // only Connect
    }

    #[test]
    fn socket_event_data_and_progress_variants() {
        assert_eq!(SocketEventKind::Data { bytes_loaded: 5 }.event_type(), "data");
        assert_eq!(
            SocketEventKind::Progress { bytes_loaded: 1, bytes_total: 2 }.event_type(),
            "progress"
        );
        assert_eq!(
            SocketEventKind::HttpStatus { status: 404 }.event_type(),
            "httpStatus"
        );
        assert_eq!(SocketEventKind::Complete.event_type(), "complete");
    }

    #[test]
    fn socket_error_messages() {
        assert!(SocketError::StreamNotOpen.to_string().contains("#2029"));
        assert!(SocketError::EndOfFile.to_string().contains("#2030"));
        assert!(SocketError::Security("x".to_string()).to_string().contains("#2048"));
        assert!(SocketError::NetworkingDisabled("Socket.connect".to_string()).to_string().contains("#2146"));
    }
}
