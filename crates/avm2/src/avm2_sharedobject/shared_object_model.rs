use std::collections::HashMap;
use std::fmt;

// ---------------------------------------------------------------------------
// Errors (playerglobal ids/messages)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SharedObjectError {
    /// #2007: parameter must be non-null.
    NullParameter(&'static str),
    /// #2085: parameter must be a non-empty string.
    EmptyParameter(&'static str),
    /// #2004: one of the parameters is invalid.
    InvalidArgument,
    /// #2130: unable to flush SharedObject.
    FlushFailed,
    /// #2134: cannot create SharedObject.
    CannotCreate,
    /// #2146: security sandbox violation (allowNetworking).
    SecuritySandbox {
        method: &'static str,
        allow_networking: &'static str,
    },
    /// Host-specific: socket is not connected.
    NotConnected,
    /// Host-specific: not enough data to read.
    NotEnoughData,
}

impl SharedObjectError {
    pub fn error_id(&self) -> u32 {
        match self {
            SharedObjectError::NullParameter(_) => 2007,
            SharedObjectError::EmptyParameter(_) => 2085,
            SharedObjectError::InvalidArgument => 2004,
            SharedObjectError::FlushFailed => 2130,
            SharedObjectError::CannotCreate => 2134,
            SharedObjectError::SecuritySandbox { .. } => 2146,
            SharedObjectError::NotConnected | SharedObjectError::NotEnoughData => 0,
        }
    }

    pub fn message(&self) -> String {
        match self {
            SharedObjectError::NullParameter(p) => format!("Parameter {p} must be non-null."),
            SharedObjectError::EmptyParameter(p) => {
                format!("Parameter {p} must be non-empty string.")
            }
            SharedObjectError::InvalidArgument => "One of the parameters is invalid.".to_string(),
            SharedObjectError::FlushFailed => "Unable to flush SharedObject.".to_string(),
            SharedObjectError::CannotCreate => "Cannot create SharedObject.".to_string(),
            SharedObjectError::SecuritySandbox {
                method,
                allow_networking,
            } => format!(
                "Security sandbox violation: {method} cannot call SharedObject because the HTML/container parameter allowNetworking has the value {allow_networking}."
            ),
            SharedObjectError::NotConnected => "Socket is not connected.".to_string(),
            SharedObjectError::NotEnoughData => "Not enough data to read.".to_string(),
        }
    }
}

impl fmt::Display for SharedObjectError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let id = self.error_id();
        if id == 0 {
            write!(f, "{}", self.message())
        } else {
            write!(f, "Error #{}: {}", id, self.message())
        }
    }
}

impl std::error::Error for SharedObjectError {}

// ---------------------------------------------------------------------------
// AMF0 / AMF3-like value model and codec
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmfVersion {
    Amf0,
    Amf3,
}

/// Self-contained AMF value model for `SharedObject.data`.
#[derive(Clone, Debug, PartialEq)]
pub enum AmfValue {
    Undefined,
    Null,
    Bool(bool),
    /// AMF0 number / AMF3 double.
    Number(f64),
    /// AMF3 integer (encoded as a Number in AMF0).
    Integer(i32),
    String(String),
    /// Associative array / object properties, in insertion order.
    Object(Vec<(String, AmfValue)>),
    /// Strict (dense) array.
    Array(Vec<AmfValue>),
    /// milliseconds since the epoch.
    Date(f64),
    ByteArray(Vec<u8>),
    Xml(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AmfError {
    UnsupportedType(&'static str),
    TooDeep,
    InvalidData(&'static str),
}

impl fmt::Display for AmfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AmfError::UnsupportedType(t) => write!(f, "AMF unsupported type: {t}"),
            AmfError::TooDeep => write!(f, "AMF nesting too deep"),
            AmfError::InvalidData(m) => write!(f, "AMF invalid data: {m}"),
        }
    }
}

impl std::error::Error for AmfError {}

const MAX_DEPTH: usize = 256;

/// U29 variable-length integer (AMF3).
fn write_u29(out: &mut Vec<u8>, mut value: u32) {
    value &= 0x1FFF_FFFF;
    if value < 0x80 {
        out.push(value as u8);
    } else if value < 0x4000 {
        out.push(((value >> 7) as u8) | 0x80);
        out.push((value & 0x7F) as u8);
    } else if value < 0x20_0000 {
        out.push(((value >> 14) as u8) | 0x80);
        out.push((((value >> 7) & 0x7F) as u8) | 0x80);
        out.push((value & 0x7F) as u8);
    } else {
        out.push(((value >> 22) as u8) | 0x80);
        out.push((((value >> 15) & 0x7F) as u8) | 0x80);
        out.push((((value >> 8) & 0x7F) as u8) | 0x80);
        out.push((value & 0xFF) as u8);
    }
}

fn read_u29(bytes: &[u8], pos: &mut usize) -> Result<u32, AmfError> {
    let mut value: u32 = 0;
    for i in 0..4 {
        let b = *bytes.get(*pos).ok_or(AmfError::InvalidData("truncated U29"))?;
        *pos += 1;
        if i == 3 {
            value = (value << 8) | b as u32;
        } else {
            value = (value << 7) | (b & 0x7F) as u32;
            if b & 0x80 == 0 {
                return Ok(value);
            }
        }
    }
    Ok(value)
}

fn write_utf(out: &mut Vec<u8>, value: &str) {
    out.extend_from_slice(&value.as_bytes());
}

fn read_utf<'a>(bytes: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a str, AmfError> {
    let end = pos.checked_add(len).ok_or(AmfError::InvalidData("length overflow"))?;
    if end > bytes.len() {
        return Err(AmfError::InvalidData("truncated UTF-8"));
    }
    let s = std::str::from_utf8(&bytes[*pos..end])
        .map_err(|_| AmfError::InvalidData("invalid UTF-8"))?;
    *pos = end;
    Ok(s)
}

/// AMF0 encode one value.
fn encode_amf0(value: &AmfValue, out: &mut Vec<u8>, depth: usize) -> Result<(), AmfError> {
    if depth > MAX_DEPTH {
        return Err(AmfError::TooDeep);
    }
    match value {
        AmfValue::Number(n) => {
            out.push(0x00);
            out.extend_from_slice(&n.to_be_bytes());
        }
        AmfValue::Integer(i) => {
            out.push(0x00);
            out.extend_from_slice(&(*i as f64).to_be_bytes());
        }
        AmfValue::Bool(b) => {
            out.push(0x01);
            out.push(u8::from(*b));
        }
        AmfValue::String(s) => {
            if s.len() > 0xFFFF {
                out.push(0x0C);
                out.extend_from_slice(&(s.len() as u32).to_be_bytes());
            } else {
                out.push(0x02);
                out.extend_from_slice(&(s.len() as u16).to_be_bytes());
            }
            write_utf(out, s);
        }
        AmfValue::Object(props) => {
            out.push(0x03);
            for (key, value) in props {
                out.extend_from_slice(&(key.len() as u16).to_be_bytes());
                write_utf(out, key);
                encode_amf0(value, out, depth + 1)?;
            }
            out.extend_from_slice(&[0x00, 0x00, 0x09]);
        }
        AmfValue::Array(items) => {
            out.push(0x0A);
            out.extend_from_slice(&(items.len() as u32).to_be_bytes());
            for item in items {
                encode_amf0(item, out, depth + 1)?;
            }
        }
        AmfValue::Date(ms) => {
            out.push(0x0B);
            out.extend_from_slice(&ms.to_be_bytes());
            out.extend_from_slice(&0i16.to_be_bytes());
        }
        AmfValue::Xml(xml) => {
            out.push(0x0F);
            out.extend_from_slice(&(xml.len() as u32).to_be_bytes());
            write_utf(out, xml);
        }
        AmfValue::Null => out.push(0x05),
        AmfValue::Undefined => out.push(0x06),
        AmfValue::ByteArray(_) => {
            return Err(AmfError::UnsupportedType("ByteArray (AMF0)"));
        }
    }
    Ok(())
}

/// AMF3 encode one value.
fn encode_amf3(value: &AmfValue, out: &mut Vec<u8>, depth: usize) -> Result<(), AmfError> {
    if depth > MAX_DEPTH {
        return Err(AmfError::TooDeep);
    }
    match value {
        AmfValue::Undefined => out.push(0x00),
        AmfValue::Null => out.push(0x01),
        AmfValue::Bool(false) => out.push(0x02),
        AmfValue::Bool(true) => out.push(0x03),
        AmfValue::Integer(i) => {
            out.push(0x04);
            // 29-bit signed encoding: bias by 0x20000000, mask to 29
            // bits (flash-lso semantics; round-trips within the
            // biased 28-bit range).
            let biased = (*i as u32).wrapping_add(0x2000_0000) & 0x1FFF_FFFF;
            write_u29(out, biased);
        }
        AmfValue::Number(n) => {
            out.push(0x05);
            out.extend_from_slice(&n.to_be_bytes());
        }
        AmfValue::String(s) => {
            out.push(0x06);
            write_u29(out, ((s.len() as u32) << 1) | 1);
            write_utf(out, s);
        }
        AmfValue::Object(props) => {
            out.push(0x0A);
            // Inline dynamic traits: attr_count=0, externalizable=0,
            // dynamic=1, marker=3 -> 0b1011.
            write_u29(out, (1 << 3) | 3);
            // Empty class name (string reference 0 -> inline empty).
            write_u29(out, 1);
            for (key, value) in props {
                write_u29(out, ((key.len() as u32) << 1) | 1);
                write_utf(out, key);
                encode_amf3(value, out, depth + 1)?;
            }
            // Empty key terminates the property list.
            write_u29(out, 1);
        }
        AmfValue::Array(items) => {
            out.push(0x09);
            write_u29(out, ((items.len() as u32) << 1) | 1);
            write_u29(out, 1); // empty associative portion
            for item in items {
                encode_amf3(item, out, depth + 1)?;
            }
        }
        AmfValue::Date(ms) => {
            out.push(0x08);
            write_u29(out, 1);
            out.extend_from_slice(&ms.to_be_bytes());
        }
        AmfValue::ByteArray(bytes) => {
            out.push(0x0C);
            write_u29(out, ((bytes.len() as u32) << 1) | 1);
            out.extend_from_slice(&bytes);
        }
        AmfValue::Xml(xml) => {
            out.push(0x0B);
            write_u29(out, ((xml.len() as u32) << 1) | 1);
            write_utf(out, xml);
        }
    }
    Ok(())
}

/// Encode one value with the given AMF version.
pub fn encode_value(version: AmfVersion, value: &AmfValue) -> Result<Vec<u8>, AmfError> {
    let mut out = Vec::new();
    match version {
        AmfVersion::Amf0 => encode_amf0(value, &mut out, 0)?,
        AmfVersion::Amf3 => encode_amf3(value, &mut out, 0)?,
    }
    Ok(out)
}

fn decode_amf0(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<AmfValue, AmfError> {
    if depth > MAX_DEPTH {
        return Err(AmfError::TooDeep);
    }
    let marker = *bytes.get(*pos).ok_or(AmfError::InvalidData("truncated AMF0"))?;
    *pos += 1;
    match marker {
        0x00 => {
            let end = pos.checked_add(8).ok_or(AmfError::InvalidData("overflow"))?;
            let arr: [u8; 8] = bytes
                .get(*pos..end)
                .ok_or(AmfError::InvalidData("truncated number"))?
                .try_into()
                .map_err(|_| AmfError::InvalidData("truncated number"))?;
            *pos = end;
            Ok(AmfValue::Number(f64::from_be_bytes(arr)))
        }
        0x01 => {
            let b = *bytes.get(*pos).ok_or(AmfError::InvalidData("truncated boolean"))?;
            *pos += 1;
            Ok(AmfValue::Bool(b != 0))
        }
        0x02 | 0x0C => {
            let len = if marker == 0x02 {
                let b = bytes.get(*pos..*pos + 2).ok_or(AmfError::InvalidData("truncated len"))?;
                *pos += 2;
                u16::from_be_bytes([b[0], b[1]]) as usize
            } else {
                let b = bytes.get(*pos..*pos + 4).ok_or(AmfError::InvalidData("truncated len"))?;
                *pos += 4;
                u32::from_be_bytes([b[0], b[1], b[2], b[3]]) as usize
            };
            Ok(AmfValue::String(read_utf(bytes, pos, len)?.to_string()))
        }
        0x03 => {
            let mut props = Vec::new();
            loop {
                let len_bytes = bytes.get(*pos..*pos + 2).ok_or(AmfError::InvalidData("truncated key"))?;
                let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
                if len == 0 {
                    // Object-end marker 00 00 09.
                    if bytes.get(*pos + 2) == Some(&0x09) {
                        *pos += 3;
                        break;
                    }
                    return Err(AmfError::InvalidData("bad object end"));
                }
                *pos += 2;
                let key = read_utf(bytes, pos, len)?.to_string();
                let value = decode_amf0(bytes, pos, depth + 1)?;
                props.push((key, value));
            }
            Ok(AmfValue::Object(props))
        }
        0x08 => {
            // ECMA array: u32 count then properties + object end.
            let count_bytes = bytes.get(*pos..*pos + 4).ok_or(AmfError::InvalidData("truncated count"))?;
            *pos += 4;
            let _count = u32::from_be_bytes([count_bytes[0], count_bytes[1], count_bytes[2], count_bytes[3]]);
            let mut props = Vec::new();
            loop {
                let len_bytes = bytes.get(*pos..*pos + 2).ok_or(AmfError::InvalidData("truncated key"))?;
                let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
                if len == 0 {
                    if bytes.get(*pos + 2) == Some(&0x09) {
                        *pos += 3;
                        break;
                    }
                    return Err(AmfError::InvalidData("bad ecma end"));
                }
                *pos += 2;
                let key = read_utf(bytes, pos, len)?.to_string();
                let value = decode_amf0(bytes, pos, depth + 1)?;
                props.push((key, value));
            }
            Ok(AmfValue::Object(props))
        }
        0x0A => {
            let count_bytes = bytes.get(*pos..*pos + 4).ok_or(AmfError::InvalidData("truncated count"))?;
            *pos += 4;
            let count = u32::from_be_bytes([count_bytes[0], count_bytes[1], count_bytes[2], count_bytes[3]]) as usize;
            let mut items = Vec::with_capacity(count.min(1024));
            for _ in 0..count {
                items.push(decode_amf0(bytes, pos, depth + 1)?);
            }
            Ok(AmfValue::Array(items))
        }
        0x0B => {
            let end = pos.checked_add(8).ok_or(AmfError::InvalidData("overflow"))?;
            let arr: [u8; 8] = bytes
                .get(*pos..end)
                .ok_or(AmfError::InvalidData("truncated date"))?
                .try_into()
                .map_err(|_| AmfError::InvalidData("truncated date"))?;
            *pos = end;
            *pos += 2; // timezone
            Ok(AmfValue::Date(f64::from_be_bytes(arr)))
        }
        0x0F => {
            let len_bytes = bytes.get(*pos..*pos + 4).ok_or(AmfError::InvalidData("truncated len"))?;
            *pos += 4;
            let len = u32::from_be_bytes([len_bytes[0], len_bytes[1], len_bytes[2], len_bytes[3]]) as usize;
            Ok(AmfValue::Xml(read_utf(bytes, pos, len)?.to_string()))
        }
        0x05 => Ok(AmfValue::Null),
        0x06 => Ok(AmfValue::Undefined),
        other => Err(AmfError::InvalidData(match other {
            0x11 => "AMF3-wrapped values are not supported by this decoder",
            _ => "unknown AMF0 marker",
        })),
    }
}

fn decode_amf3(bytes: &[u8], pos: &mut usize, depth: usize) -> Result<AmfValue, AmfError> {
    if depth > MAX_DEPTH {
        return Err(AmfError::TooDeep);
    }
    let marker = *bytes.get(*pos).ok_or(AmfError::InvalidData("truncated AMF3"))?;
    *pos += 1;
    match marker {
        0x00 => Ok(AmfValue::Undefined),
        0x01 => Ok(AmfValue::Null),
        0x02 => Ok(AmfValue::Bool(false)),
        0x03 => Ok(AmfValue::Bool(true)),
        0x04 => {
            let raw = read_u29(bytes, pos)?;
            let value = if raw & 0x1000_0000 != 0 {
                (raw as i32).wrapping_sub(0x2000_0000)
            } else {
                raw as i32
            };
            Ok(AmfValue::Integer(value))
        }
        0x05 => {
            let end = pos.checked_add(8).ok_or(AmfError::InvalidData("overflow"))?;
            let arr: [u8; 8] = bytes
                .get(*pos..end)
                .ok_or(AmfError::InvalidData("truncated double"))?
                .try_into()
                .map_err(|_| AmfError::InvalidData("truncated double"))?;
            *pos = end;
            Ok(AmfValue::Number(f64::from_be_bytes(arr)))
        }
        0x06 => {
            let header = read_u29(bytes, pos)?;
            if header & 1 == 0 {
                return Err(AmfError::InvalidData("string references not supported"));
            }
            let len = (header >> 1) as usize;
            Ok(AmfValue::String(read_utf(bytes, pos, len)?.to_string()))
        }
        0x09 => {
            let header = read_u29(bytes, pos)?;
            if header & 1 == 0 {
                return Err(AmfError::InvalidData("array references not supported"));
            }
            let count = (header >> 1) as usize;
            let assoc = read_u29(bytes, pos)?;
            if assoc & 1 == 0 {
                return Err(AmfError::InvalidData("array references not supported"));
            }
            let assoc_count = (assoc >> 1) as usize;
            for _ in 0..assoc_count {
                let key_header = read_u29(bytes, pos)?;
                if key_header & 1 == 0 {
                    return Err(AmfError::InvalidData("string references not supported"));
                }
                let key_len = (key_header >> 1) as usize;
                let _key = read_utf(bytes, pos, key_len)?;
                let _value = decode_amf3(bytes, pos, depth + 1)?;
            }
            let mut items = Vec::with_capacity(count.min(1024));
            for _ in 0..count {
                items.push(decode_amf3(bytes, pos, depth + 1)?);
            }
            Ok(AmfValue::Array(items))
        }
        0x0A => {
            let traits = read_u29(bytes, pos)?;
            if traits & 1 == 0 {
                return Err(AmfError::InvalidData("trait references not supported"));
            }
            let external = traits & 0b100 != 0;
            let dynamic = traits & 0b1000 != 0;
            if external {
                return Err(AmfError::UnsupportedType("externalizable AMF3 object"));
            }
            // Class name string.
            let class_header = read_u29(bytes, pos)?;
            if class_header & 1 == 0 {
                return Err(AmfError::InvalidData("string references not supported"));
            }
            let class_len = (class_header >> 1) as usize;
            let _class = read_utf(bytes, pos, class_len)?;
            let mut props = Vec::new();
            if dynamic {
                loop {
                    let key_header = read_u29(bytes, pos)?;
                    if key_header & 1 == 0 {
                        return Err(AmfError::InvalidData("string references not supported"));
                    }
                    let key_len = (key_header >> 1) as usize;
                    if key_len == 0 {
                        break;
                    }
                    let key = read_utf(bytes, pos, key_len)?.to_string();
                    let value = decode_amf3(bytes, pos, depth + 1)?;
                    props.push((key, value));
                }
            } else {
                let attr_count = (traits >> 4) as usize;
                for _ in 0..attr_count {
                    let key_header = read_u29(bytes, pos)?;
                    if key_header & 1 == 0 {
                        return Err(AmfError::InvalidData("string references not supported"));
                    }
                    let key_len = (key_header >> 1) as usize;
                    let key = read_utf(bytes, pos, key_len)?.to_string();
                    let value = decode_amf3(bytes, pos, depth + 1)?;
                    props.push((key, value));
                }
            }
            Ok(AmfValue::Object(props))
        }
        0x08 => {
            let header = read_u29(bytes, pos)?;
            if header & 1 == 0 {
                return Err(AmfError::InvalidData("date references not supported"));
            }
            let end = pos.checked_add(8).ok_or(AmfError::InvalidData("overflow"))?;
            let arr: [u8; 8] = bytes
                .get(*pos..end)
                .ok_or(AmfError::InvalidData("truncated date"))?
                .try_into()
                .map_err(|_| AmfError::InvalidData("truncated date"))?;
            *pos = end;
            Ok(AmfValue::Date(f64::from_be_bytes(arr)))
        }
        0x0C => {
            let header = read_u29(bytes, pos)?;
            if header & 1 == 0 {
                return Err(AmfError::InvalidData("bytearray references not supported"));
            }
            let len = (header >> 1) as usize;
            let end = pos.checked_add(len).ok_or(AmfError::InvalidData("overflow"))?;
            let data = bytes
                .get(*pos..end)
                .ok_or(AmfError::InvalidData("truncated bytearray"))?
                .to_vec();
            *pos = end;
            Ok(AmfValue::ByteArray(data))
        }
        0x0B => {
            let header = read_u29(bytes, pos)?;
            if header & 1 == 0 {
                return Err(AmfError::InvalidData("string references not supported"));
            }
            let len = (header >> 1) as usize;
            Ok(AmfValue::Xml(read_utf(bytes, pos, len)?.to_string()))
        }
        other => Err(AmfError::InvalidData(match other {
            0x07 | 0x0D => "AMF3 XML-document/vector markers are not supported",
            _ => "unknown AMF3 marker",
        })),
    }
}

/// Decode one value; returns the value and the number of bytes
/// consumed.
pub fn decode_value(version: AmfVersion, bytes: &[u8]) -> Result<(AmfValue, usize), AmfError> {
    let mut pos = 0;
    let value = match version {
        AmfVersion::Amf0 => decode_amf0(bytes, &mut pos, 0)?,
        AmfVersion::Amf3 => decode_amf3(bytes, &mut pos, 0)?,
    };
    Ok((value, pos))
}

// ---------------------------------------------------------------------------
// LSO (SharedObject persistence) model
// ---------------------------------------------------------------------------

/// A persisted shared object body. The framing is a documented
/// simplification: `[version byte][AMF string name][AMF object body]`.
#[derive(Clone, Debug, PartialEq)]
pub struct Lso {
    pub name: String,
    pub version: AmfVersion,
    pub body: Vec<(String, AmfValue)>,
}

impl Lso {
    pub fn new(name: &str, version: AmfVersion, body: Vec<(String, AmfValue)>) -> Lso {
        Lso {
            name: name.to_string(),
            version,
            body,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.body.is_empty()
    }
}

/// Encode an LSO. The version byte is 0 for AMF0 and 3 for AMF3.
pub fn encode_lso(lso: &Lso) -> Result<Vec<u8>, AmfError> {
    let mut out = Vec::new();
    out.push(match lso.version {
        AmfVersion::Amf0 => 0,
        AmfVersion::Amf3 => 3,
    });
    let name_value = AmfValue::String(lso.name.clone());
    out.extend_from_slice(&encode_value(lso.version, &name_value)?);
    let body = AmfValue::Object(lso.body.clone());
    out.extend_from_slice(&encode_value(lso.version, &body)?);
    Ok(out)
}

/// Decode an LSO produced by [`encode_lso`].
pub fn decode_lso(bytes: &[u8]) -> Result<Lso, AmfError> {
    let version_byte = *bytes.first().ok_or(AmfError::InvalidData("empty LSO"))?;
    let version = match version_byte {
        0 => AmfVersion::Amf0,
        3 => AmfVersion::Amf3,
        _ => return Err(AmfError::InvalidData("unknown LSO version byte")),
    };
    let mut pos = 1;
    let (name_value, consumed) = decode_value(version, &bytes[pos..])?;
    pos += consumed;
    let name = match name_value {
        AmfValue::String(s) => s,
        _ => return Err(AmfError::InvalidData("LSO name is not a string")),
    };
    let (body_value, consumed) = decode_value(version, &bytes[pos..])?;
    pos += consumed;
    if pos != bytes.len() {
        return Err(AmfError::InvalidData("trailing bytes after LSO"));
    }
    let body = match body_value {
        AmfValue::Object(props) => props,
        _ => return Err(AmfError::InvalidData("LSO body is not an object")),
    };
    Ok(Lso { name, version, body })
}

// ---------------------------------------------------------------------------
// Persistent storage backend
// ---------------------------------------------------------------------------

/// Persistence backend for shared objects. The host (AVM2
/// integration) supplies a real implementation; tests use
/// [`MemoryStorage`].
pub trait SharedObjectStorage {
    fn get(&self, key: &str) -> Option<Vec<u8>>;
    /// Returns false when the write fails (disk full / quota).
    fn put(&mut self, key: &str, bytes: &[u8]) -> bool;
    fn remove(&mut self, key: &str);
    fn free_space(&self) -> u64;
}

/// In-memory storage backend for tests and embedding.
#[derive(Default)]
pub struct MemoryStorage {
    pub map: HashMap<String, Vec<u8>>,
    pub free_space: u64,
    /// When true, `put` always fails (simulates a full disk).
    pub fail_puts: bool,
}

impl MemoryStorage {
    pub fn new(free_space: u64) -> MemoryStorage {
        MemoryStorage {
            map: HashMap::new(),
            free_space,
            fail_puts: false,
        }
    }
}

impl SharedObjectStorage for MemoryStorage {
    fn get(&self, key: &str) -> Option<Vec<u8>> {
        self.map.get(key).cloned()
    }

    fn put(&mut self, key: &str, bytes: &[u8]) -> bool {
        if self.fail_puts {
            return false;
        }
        self.map.insert(key.to_string(), bytes.to_vec());
        true
    }

    fn remove(&mut self, key: &str) {
        self.map.remove(key);
    }

    fn free_space(&self) -> u64 {
        self.free_space
    }
}

// ---------------------------------------------------------------------------
// Storage key computation (port of Ruffle's local_shared_object_key)
// ---------------------------------------------------------------------------

/// Characters Flash rejects in shared object names.
const INVALID_NAME_CHARS: &str = "~%&\\;:\"',<>?# ";

/// Compute the persistent storage key for
/// `SharedObject.getLocal(name, localPath, secure)` from a movie at
/// `movie_url`. Returns `None` when the shared object cannot be
/// created (invalid name characters, unparseable URL, secure from a
/// non-HTTPS origin, empty or non-prefix `localPath`, or `.`-path
/// segments).
///
/// The URL handling is a small built-in parser (scheme, host, path);
/// it does not implement the full URL standard.
pub fn local_shared_object_key(
    movie_url: &str,
    name: &str,
    local_path: Option<&str>,
    secure: bool,
) -> Option<String> {
    if name.chars().any(|c| INVALID_NAME_CHARS.contains(c)) {
        return None;
    }
    // Minimal URL parse: scheme://authority/path?query#fragment
    let (scheme, rest) = movie_url.split_once("://")?;
    let rest = rest.split(['?', '#']).next().unwrap_or(rest);
    let (authority, path) = match rest.find('/') {
        Some(index) => (&rest[..index], &rest[index..]),
        None => (rest, ""),
    };
    // Strip the port from the authority.
    let host = authority.split(':').next().unwrap_or(authority);
    if secure && scheme != "https" {
        return None;
    }
    let mut movie_path = path;
    movie_path = movie_path.strip_prefix('/').unwrap_or(movie_path);
    movie_path = movie_path.strip_suffix('/').unwrap_or(movie_path);
    // file:// URLs: drop a Windows drive letter ("C:/...").
    if scheme == "file" {
        let bytes = movie_path.as_bytes();
        if bytes.len() >= 3 && bytes[1] == b':' && bytes[2] == b'/' {
            movie_path = &movie_path[3..];
        }
    }
    let movie_host = if scheme == "file" {
        "localhost"
    } else if host == "localhost" {
        "#localhost"
    } else {
        host
    };
    let local_path = match local_path {
        Some(lp) => {
            if lp.is_empty() {
                return None;
            }
            let lp = lp.strip_suffix('/').unwrap_or(lp);
            let lp = lp.strip_prefix('/').unwrap_or(lp);
            let matches = movie_path.starts_with(lp)
                && (movie_path.len() == lp.len()
                    || movie_path[lp.len()..].starts_with('/'));
            if !matches {
                return None;
            }
            lp
        }
        None => movie_path,
    };
    // Names containing slashes get a '#' prefix (Flash behavior).
    let prefix = if name.contains('/') { "#" } else { "" };
    let full_name = format!("{movie_host}/{local_path}/{prefix}{name}");
    // Reject any path segment starting with '.'.
    if full_name.split('/').any(|segment| segment.starts_with('.')) {
        return None;
    }
    Some(full_name)
}

// ---------------------------------------------------------------------------
// SharedObject
// ---------------------------------------------------------------------------

/// `SharedObjectFlushStatus` string values.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FlushStatus {
    Flushed,
    Pending,
}

impl FlushStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            FlushStatus::Flushed => "flushed",
            FlushStatus::Pending => "pending",
        }
    }
}

/// Status event dispatched to the `client.onStatus` handler.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SharedObjectEvent {
    pub code: String,
    pub level: String,
}

impl SharedObjectEvent {
    pub fn flush_success() -> SharedObjectEvent {
        SharedObjectEvent {
            code: "SharedObject.Flush.Success".to_string(),
            level: "status".to_string(),
        }
    }

    pub fn flush_failed() -> SharedObjectEvent {
        SharedObjectEvent {
            code: "SharedObject.Flush.Failed".to_string(),
            level: "error".to_string(),
        }
    }

    pub fn flush_pending() -> SharedObjectEvent {
        SharedObjectEvent {
            code: "SharedObject.Flush.Pending".to_string(),
            level: "status".to_string(),
        }
    }
}

/// `client` handler (`client.onStatus`).
pub type ClientHandler = Box<dyn FnMut(&SharedObjectEvent)>;

/// A `flash.net.SharedObject` instance.
pub struct SharedObject {
    /// Full persistent storage key.
    pub name: String,
    /// The `data` dynamic object, in insertion order.
    pub data: Vec<(String, AmfValue)>,
    pub object_encoding: AmfVersion,
    /// True for the `getRemote` stub.
    pub is_remote: bool,
    pub dirty: bool,
    pub event_log: Vec<SharedObjectEvent>,
    pub client: Option<ClientHandler>,
}

impl SharedObject {
    pub fn new(name: &str, is_remote: bool) -> SharedObject {
        SharedObject {
            name: name.to_string(),
            data: Vec::new(),
            object_encoding: AmfVersion::Amf3,
            is_remote,
            dirty: false,
            event_log: Vec::new(),
            client: None,
        }
    }

    /// `data` property lookup.
    pub fn get(&self, key: &str) -> Option<&AmfValue> {
        self.data
            .iter()
            .find(|(k, _)| k == key)
            .map(|(_, v)| v)
    }

    /// `setProperty` / `data[key] = value`.
    pub fn set(&mut self, key: &str, value: AmfValue) {
        if let Some(entry) = self.data.iter_mut().find(|(k, _)| k == key) {
            entry.1 = value;
        } else {
            self.data.push((key.to_string(), value));
        }
        self.dirty = true;
    }

    /// Remove a data property.
    pub fn remove(&mut self, key: &str) -> bool {
        let before = self.data.len();
        self.data.retain(|(k, _)| k != key);
        before != self.data.len()
    }

    pub fn set_client(&mut self, handler: Option<ClientHandler>) {
        self.client = handler;
    }

    fn dispatch(&mut self, event: SharedObjectEvent) {
        if let Some(client) = &mut self.client {
            client(&event);
        }
        self.event_log.push(event);
    }

    /// Serialize the data body as an LSO.
    pub fn to_lso(&self) -> Result<Lso, AmfError> {
        Ok(Lso::new(&self.name, self.object_encoding, self.data.clone()))
    }

    /// `size()`: 0 for empty bodies, otherwise the serialized byte
    /// length (including the LSO framing).
    pub fn size(&self) -> Result<usize, AmfError> {
        let lso = self.to_lso()?;
        if lso.is_empty() {
            return Ok(0);
        }
        Ok(encode_lso(&lso)?.len())
    }
}

// ---------------------------------------------------------------------------
// SharedObjectManager (integration hub)
// ---------------------------------------------------------------------------

/// Host-facing manager for shared objects. `src/avm2.rs` integration
/// owns one manager per player context and routes the AVM2 native
/// methods through it.
pub struct SharedObjectManager {
    pub storage: Box<dyn SharedObjectStorage>,
    /// Identity cache: full name -> shared object instance.
    pub objects: HashMap<String, SharedObject>,
    pub movie_url: String,
    pub allow_networking: bool,
}

impl SharedObjectManager {
    pub fn new(
        storage: Box<dyn SharedObjectStorage>,
        movie_url: &str,
        allow_networking: bool,
    ) -> SharedObjectManager {
        SharedObjectManager {
            storage,
            objects: HashMap::new(),
            movie_url: movie_url.to_string(),
            allow_networking,
        }
    }

    fn check_networking(&self, method: &'static str) -> Result<(), SharedObjectError> {
        if !self.allow_networking {
            return Err(SharedObjectError::SecuritySandbox {
                method,
                allow_networking: "none",
            });
        }
        Ok(())
    }

    /// `SharedObject.getLocal(name, localPath, secure)`. Returns the
    /// full storage key; repeated calls with the same key return the
    /// cached instance. Persisted LSO data is loaded when present.
    pub fn get_local(
        &mut self,
        name: &str,
        local_path: Option<&str>,
        secure: bool,
    ) -> Result<String, SharedObjectError> {
        self.check_networking("SharedObject.getLocal")?;
        let full_name =
            local_shared_object_key(&self.movie_url, name, local_path, secure)
                .ok_or(SharedObjectError::CannotCreate)?;
        if self.objects.contains_key(&full_name) {
            return Ok(full_name);
        }
        let data = self
            .storage
            .get(&full_name)
            .and_then(|bytes| decode_lso(&bytes).ok())
            .map(|lso| lso.body)
            .unwrap_or_default();
        let mut object = SharedObject::new(&full_name, false);
        object.data = data;
        self.objects.insert(full_name.clone(), object);
        Ok(full_name)
    }

    /// `SharedObject.getRemote` stub: returns a remote shared object
    /// handle. Remote flush/sync is unsupported; `flush` on a remote
    /// object raises #2130.
    pub fn get_remote(&mut self, name: &str) -> Result<String, SharedObjectError> {
        self.check_networking("SharedObject.getRemote")?;
        if name.is_empty() {
            return Err(SharedObjectError::EmptyParameter("name"));
        }
        if self.objects.contains_key(name) {
            return Ok(name.to_string());
        }
        self.objects
            .insert(name.to_string(), SharedObject::new(name, true));
        Ok(name.to_string())
    }

    pub fn object(&self, key: &str) -> Option<&SharedObject> {
        self.objects.get(key)
    }

    pub fn object_mut(&mut self, key: &str) -> Option<&mut SharedObject> {
        self.objects.get_mut(key)
    }

    /// `data` property access.
    pub fn data(&self, key: &str) -> Option<&[(String, AmfValue)]> {
        self.objects.get(key).map(|object| object.data.as_slice())
    }

    /// `setProperty` / `data[key] = value`.
    pub fn set_property(
        &mut self,
        key: &str,
        property: &str,
        value: AmfValue,
    ) -> Result<(), SharedObjectError> {
        let object = self
            .objects
            .get_mut(key)
            .ok_or(SharedObjectError::CannotCreate)?;
        object.set(property, value);
        Ok(())
    }

    /// `size()`.
    pub fn size(&self, key: &str) -> Result<usize, SharedObjectError> {
        let object = self
            .objects
            .get(key)
            .ok_or(SharedObjectError::CannotCreate)?;
        object.size().map_err(|_| SharedObjectError::FlushFailed)
    }

    /// `flush(minDiskSpace)`. Empty bodies are not written and
    /// return `Flushed`; insufficient requested disk space returns
    /// `Pending`; storage failure raises #2130. Status events are
    /// dispatched to `client.onStatus` and logged.
    pub fn flush(
        &mut self,
        key: &str,
        min_disk_space: i32,
    ) -> Result<FlushStatus, SharedObjectError> {
        let object = self
            .objects
            .get_mut(key)
            .ok_or(SharedObjectError::CannotCreate)?;
        if object.is_remote {
            object.dispatch(SharedObjectEvent::flush_failed());
            return Err(SharedObjectError::FlushFailed);
        }
        let lso = object.to_lso().map_err(|_| SharedObjectError::FlushFailed)?;
        if lso.is_empty() {
            object.dispatch(SharedObjectEvent::flush_success());
            object.dirty = false;
            return Ok(FlushStatus::Flushed);
        }
        let bytes = encode_lso(&lso).map_err(|_| SharedObjectError::FlushFailed)?;
        if min_disk_space > 0 && self.storage.free_space() < min_disk_space as u64 {
            object.dispatch(SharedObjectEvent::flush_pending());
            return Ok(FlushStatus::Pending);
        }
        if self.storage.put(key, &bytes) {
            object.dispatch(SharedObjectEvent::flush_success());
            object.dirty = false;
            Ok(FlushStatus::Flushed)
        } else {
            object.dispatch(SharedObjectEvent::flush_failed());
            Err(SharedObjectError::FlushFailed)
        }
    }

    /// `clear()`: reset the data object and remove the storage key.
    pub fn clear(&mut self, key: &str) -> Result<(), SharedObjectError> {
        let object = self
            .objects
            .get_mut(key)
            .ok_or(SharedObjectError::CannotCreate)?;
        object.data.clear();
        object.dirty = true;
        self.storage.remove(key);
        Ok(())
    }

    /// `close()`: stub, matching Ruffle (no-op; data stays
    /// accessible).
    pub fn close(&mut self, key: &str) -> Result<(), SharedObjectError> {
        if !self.objects.contains_key(key) {
            return Err(SharedObjectError::CannotCreate);
        }
        Ok(())
    }

    /// `setDirty()`.
    pub fn set_dirty(&mut self, key: &str) -> Result<(), SharedObjectError> {
        let object = self
            .objects
            .get_mut(key)
            .ok_or(SharedObjectError::CannotCreate)?;
        object.dirty = true;
        Ok(())
    }

    /// `objectEncoding` setter.
    pub fn set_object_encoding(
        &mut self,
        key: &str,
        version: AmfVersion,
    ) -> Result<(), SharedObjectError> {
        let object = self
            .objects
            .get_mut(key)
            .ok_or(SharedObjectError::CannotCreate)?;
        object.object_encoding = version;
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// LocalConnection (minimal in-memory bus)
// ---------------------------------------------------------------------------

/// A message delivered to a connected LocalConnection.
#[derive(Clone, Debug, PartialEq)]
pub struct LcMessage {
    pub method: String,
    pub args: Vec<AmfValue>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LcEvent {
    Connected(String),
    Closed,
    Message(String),
    Status(String),
}

/// One endpoint of the LocalConnection bus.
pub struct LocalConnection {
    pub domain: String,
    pub connection_name: Option<String>,
    pub closed: bool,
    /// Messages delivered by `send` from other connections.
    pub received: Vec<LcMessage>,
    pub event_log: Vec<LcEvent>,
}

impl LocalConnection {
    pub fn new(domain: &str) -> LocalConnection {
        LocalConnection {
            domain: domain.to_string(),
            connection_name: None,
            closed: false,
            received: Vec::new(),
            event_log: Vec::new(),
        }
    }

    pub fn domain(&self) -> &str {
        &self.domain
    }
}

/// In-memory LocalConnection registry + message bus.
#[derive(Default)]
pub struct LocalConnectionBus {
    /// (domain, connection name) -> endpoint index.
    pub connections: HashMap<(String, String), usize>,
    /// All endpoints, indexed by id.
    pub endpoints: Vec<LocalConnection>,
    /// Messages sent to nonexistent connections (dropped).
    pub dropped: usize,
}

impl LocalConnectionBus {
    pub fn new() -> LocalConnectionBus {
        LocalConnectionBus::default()
    }

    fn alloc_endpoint(&mut self, domain: &str) -> usize {
        self.endpoints.push(LocalConnection::new(domain));
        self.endpoints.len() - 1
    }
}

/// Host-facing LocalConnection manager.
pub struct LocalConnectionManager {
    pub bus: LocalConnectionBus,
    pub allow_networking: bool,
}

impl LocalConnectionManager {
    pub fn new(allow_networking: bool) -> LocalConnectionManager {
        LocalConnectionManager {
            bus: LocalConnectionBus::new(),
            allow_networking,
        }
    }

    fn check_networking(&self, method: &'static str) -> Result<(), SharedObjectError> {
        if !self.allow_networking {
            return Err(SharedObjectError::SecuritySandbox {
                method,
                allow_networking: "none",
            });
        }
        Ok(())
    }

    /// Create a new endpoint and `connect(connectionName)`.
    /// Returns `Ok(false)` when already connected or the name is
    /// taken in this domain (Flash `connect` return value).
    pub fn connect(
        &mut self,
        domain: &str,
        connection_name: &str,
    ) -> Result<(usize, bool), SharedObjectError> {
        self.check_networking("LocalConnection.connect")?;
        if connection_name.is_empty() {
            return Err(SharedObjectError::EmptyParameter("connectionName"));
        }
        let id = self.bus.alloc_endpoint(domain);
        let key = (domain.to_string(), connection_name.to_string());
        if self.bus.connections.contains_key(&key) {
            // Name already in use: the endpoint stays unconnected.
            return Ok((id, false));
        }
        self.bus.connections.insert(key, id);
        let endpoint = &mut self.bus.endpoints[id];
        endpoint.connection_name = Some(connection_name.to_string());
        endpoint
            .event_log
            .push(LcEvent::Connected(connection_name.to_string()));
        Ok((id, true))
    }

    /// `connect` on an existing endpoint.
    pub fn connect_endpoint(
        &mut self,
        id: usize,
        connection_name: &str,
    ) -> Result<bool, SharedObjectError> {
        self.check_networking("LocalConnection.connect")?;
        if connection_name.is_empty() {
            return Err(SharedObjectError::EmptyParameter("connectionName"));
        }
        if id >= self.bus.endpoints.len() {
            return Err(SharedObjectError::InvalidArgument);
        }
        if self.bus.endpoints[id].connection_name.is_some() {
            return Ok(false);
        }
        let domain = self.bus.endpoints[id].domain.clone();
        let key = (domain, connection_name.to_string());
        if self.bus.connections.contains_key(&key) {
            return Ok(false);
        }
        self.bus.connections.insert(key, id);
        let endpoint = &mut self.bus.endpoints[id];
        endpoint.connection_name = Some(connection_name.to_string());
        endpoint
            .event_log
            .push(LcEvent::Connected(connection_name.to_string()));
        Ok(true)
    }

    /// `send(connectionName, methodName, ...args)`. Reserved method
    /// names raise #2004; empty names raise #2085. Messages are
    /// delivered to the endpoint connected under `connectionName` in
    /// the sender's domain; unknown names are dropped.
    pub fn send(
        &mut self,
        domain: &str,
        connection_name: &str,
        method_name: &str,
        args: Vec<AmfValue>,
    ) -> Result<(), SharedObjectError> {
        self.check_networking("LocalConnection.send")?;
        if connection_name.is_empty() {
            return Err(SharedObjectError::EmptyParameter("connectionName"));
        }
        if method_name.is_empty() {
            return Err(SharedObjectError::EmptyParameter("methodName"));
        }
        if matches!(
            method_name,
            "send" | "connect" | "close" | "allowDomain" | "allowInsecureDomain" | "domain"
        ) {
            return Err(SharedObjectError::InvalidArgument);
        }
        let key = (domain.to_string(), connection_name.to_string());
        if let Some(&id) = self.bus.connections.get(&key) {
            let message = LcMessage {
                method: method_name.to_string(),
                args,
            };
            let endpoint = &mut self.bus.endpoints[id];
            endpoint
                .event_log
                .push(LcEvent::Message(method_name.to_string()));
            endpoint.received.push(message);
        } else {
            self.bus.dropped += 1;
        }
        Ok(())
    }

    /// `close()` on an endpoint.
    pub fn close(&mut self, id: usize) -> Result<(), SharedObjectError> {
        if id >= self.bus.endpoints.len() {
            return Err(SharedObjectError::InvalidArgument);
        }
        let endpoint = &mut self.bus.endpoints[id];
        if let Some(name) = endpoint.connection_name.take() {
            let domain = endpoint.domain.clone();
            self.bus
                .connections
                .remove(&(domain, name));
        }
        endpoint.closed = true;
        endpoint.event_log.push(LcEvent::Closed);
        Ok(())
    }

    pub fn endpoint(&self, id: usize) -> Option<&LocalConnection> {
        self.bus.endpoints.get(id)
    }

    pub fn endpoint_mut(&mut self, id: usize) -> Option<&mut LocalConnection> {
        self.bus.endpoints.get_mut(id)
    }
}

// ---------------------------------------------------------------------------
// Socket (minimal connection state machine + UTF framing)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum SocketEvent {
    Connect,
    Close,
    Error(String),
    Data(usize),
}

/// Minimal `flash.net.Socket` model.
pub struct Socket {
    pub host: String,
    pub port: u16,
    pub connected: bool,
    /// Bytes written via `writeUTF`/`writeByte`.
    pub write_buffer: Vec<u8>,
    /// Read buffer (fed by the host or tests).
    pub read_buffer: Vec<u8>,
    pub read_pos: usize,
    pub events: Vec<SocketEvent>,
}

impl Default for Socket {
    fn default() -> Self {
        Socket::new()
    }
}

impl Socket {
    pub fn new() -> Socket {
        Socket {
            host: String::new(),
            port: 0,
            connected: false,
            write_buffer: Vec::new(),
            read_buffer: Vec::new(),
            read_pos: 0,
            events: Vec::new(),
        }
    }

    /// `connect(host, port)`. An empty host raises #2004.
    pub fn connect(&mut self, host: &str, port: u16) -> Result<(), SharedObjectError> {
        if host.is_empty() {
            return Err(SharedObjectError::InvalidArgument);
        }
        self.host = host.to_string();
        self.port = port;
        self.connected = true;
        self.events.push(SocketEvent::Connect);
        Ok(())
    }

    pub fn close(&mut self) {
        self.connected = false;
        self.events.push(SocketEvent::Close);
    }

    /// `writeByte`.
    pub fn write_byte(&mut self, byte: u8) -> Result<(), SharedObjectError> {
        if !self.connected {
            return Err(SharedObjectError::NotConnected);
        }
        self.write_buffer.push(byte);
        Ok(())
    }

    /// `writeUTF`: u16 big-endian byte length + UTF-8 bytes.
    pub fn write_utf(&mut self, value: &str) -> Result<(), SharedObjectError> {
        if !self.connected {
            return Err(SharedObjectError::NotConnected);
        }
        let bytes = value.as_bytes();
        let len = u16::try_from(bytes.len())
            .map_err(|_| SharedObjectError::InvalidArgument)?;
        self.write_buffer.extend_from_slice(&len.to_be_bytes());
        self.write_buffer.extend_from_slice(&bytes);
        Ok(())
    }

    pub fn bytes_available(&self) -> usize {
        self.read_buffer.len().saturating_sub(self.read_pos)
    }

    /// Host/test helper: feed bytes into the read buffer.
    pub fn feed_read(&mut self, bytes: &[u8]) {
        self.read_buffer.extend_from_slice(&bytes);
        self.events.push(SocketEvent::Data(bytes.len()));
    }

    /// `readUTF`.
    pub fn read_utf(&mut self) -> Result<String, SharedObjectError> {
        if !self.connected {
            return Err(SharedObjectError::NotConnected);
        }
        let len_bytes = self
            .read_buffer
            .get(self.read_pos..self.read_pos + 2)
            .ok_or(SharedObjectError::NotEnoughData)?;
        let len = u16::from_be_bytes([len_bytes[0], len_bytes[1]]) as usize;
        self.read_pos += 2;
        let end = self.read_pos + len;
        let bytes = self
            .read_buffer
            .get(self.read_pos..end)
            .ok_or(SharedObjectError::NotEnoughData)?;
        let value = std::str::from_utf8(bytes)
            .map_err(|_| SharedObjectError::InvalidArgument)?
            .to_string();
        self.read_pos = end;
        Ok(value)
    }

    /// `readByte`.
    pub fn read_byte(&mut self) -> Result<u8, SharedObjectError> {
        if !self.connected {
            return Err(SharedObjectError::NotConnected);
        }
        let byte = *self
            .read_buffer
            .get(self.read_pos)
            .ok_or(SharedObjectError::NotEnoughData)?;
        self.read_pos += 1;
        Ok(byte)
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

