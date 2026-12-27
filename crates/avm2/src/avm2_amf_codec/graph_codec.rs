use std::collections::HashMap;
use std::fmt;

/// Which AMF dialect to encode/decode.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AmfVersion {
    Amf0,
    Amf3,
}

/// Maximum container nesting depth accepted by the encoder and decoder.
pub const MAX_DEPTH: usize = 256;

/// Errors produced by encoding or decoding.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AmfError {
    /// Input ran out while `needed` bytes were still required.
    Eof { needed: usize, available: usize },
    /// A marker that cannot appear in a well-formed value was hit
    /// (AMF0 `0x04` MovieClip, `0x09` ObjectEnd, `0x0E` RecordSet; any
    /// unknown AMF3 marker).  The host may map this to a generic AMF error.
    UnsupportedType(u8),
    /// An object/reference index was outside the reference table.  On read
    /// Flash Player raises `RangeError` #2006 for AMF0 references; hosts
    /// should map this variant accordingly.
    ReferenceOutOfRange { index: u32 },
    /// An AMF3 string-table reference was outside the string table.
    StringReferenceOutOfRange { index: u32 },
    /// An AMF3 trait/class-definition reference was outside the trait table.
    TraitReferenceOutOfRange { index: u32 },
    /// A byte payload was not valid UTF-8 where a string was required.
    InvalidUtf8,
    /// A declared length was larger than the remaining input (OOM guard,
    /// mirroring the reference implementation's `TooLarge` errors).
    TooLarge { count: u64, available: usize },
    /// An `External`-attribute object was decoded without a registered
    /// [`AmfExternalDecoder`] for its class name.
    NoExternalDecoder { class_name: String },
    /// A registered external decoder rejected its payload.
    ExternalDecoderFailed { class_name: String, message: String },
    /// The value nest exceeded [`MAX_DEPTH`].
    TooDeep { depth: usize },
}

impl fmt::Display for AmfError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AmfError::Eof { needed, available } => write!(
                f,
                "unexpected end of AMF input (needed {} bytes, {} available)",
                needed, available
            ),
            AmfError::UnsupportedType(m) => write!(f, "unsupported AMF type marker 0x{:02X}", m),
            AmfError::ReferenceOutOfRange { index } => {
                write!(f, "AMF reference {} is out of range", index)
            }
            AmfError::StringReferenceOutOfRange { index } => {
                write!(f, "AMF3 string reference {} is out of range", index)
            }
            AmfError::TraitReferenceOutOfRange { index } => {
                write!(f, "AMF3 trait reference {} is out of range", index)
            }
            AmfError::InvalidUtf8 => write!(f, "AMF string payload is not valid UTF-8"),
            AmfError::TooLarge { count, available } => write!(
                f,
                "AMF declared length {} exceeds available input {}",
                count, available
            ),
            AmfError::NoExternalDecoder { class_name } => {
                write!(f, "no external decoder registered for class '{}'", class_name)
            }
            AmfError::ExternalDecoderFailed { class_name, message } => write!(
                f,
                "external decoder for class '{}' failed: {}",
                class_name, message
            ),
            AmfError::TooDeep { depth } => {
                write!(f, "AMF value nesting exceeds maximum depth {}", depth)
            }
        }
    }
}

impl std::error::Error for AmfError {}

/// Hook for decoding `External`-attribute (IExternalizable-style) objects.
///
/// `decode_external` receives the raw bytes that follow the class definition
/// and returns the number of bytes consumed plus the opaque payload to store.
pub trait AmfExternalDecoder {
    fn decode_external(&mut self, class_name: &str, data: &[u8])
        -> Result<(usize, Vec<u8>), AmfError>;
}

/// A neutral identifier for a node inside an [`AmfGraph`].
pub type NodeId = u32;

/// AMF3 class definition / AMF0 typed-object class name carrier.
#[derive(Clone, Debug, PartialEq, Eq, Hash, Default)]
pub struct ClassDef {
    /// Class (or alias) name; `""` for anonymous objects.
    pub name: String,
    /// AMF3 "dynamic" attribute: the object accepts arbitrary extra props.
    pub dynamic: bool,
    /// AMF3 "external" attribute: the payload is opaque externalizable data.
    pub external: bool,
    /// Statically declared property names (AMF3 trait statics).
    pub static_properties: Vec<String>,
}

impl ClassDef {
    /// A plain dynamic-ish class def with no name and no statics.
    pub fn anonymous() -> Self {
        ClassDef::default()
    }

    /// A dynamic class def with no name and no statics.
    pub fn anonymous_dynamic() -> Self {
        ClassDef {
            dynamic: true,
            ..ClassDef::default()
        }
    }

    /// A class def carrying just a name (AMF0 typed objects).
    pub fn named(name: impl Into<String>) -> Self {
        ClassDef {
            name: name.into(),
            ..ClassDef::default()
        }
    }
}

/// The value carried by one graph node.
#[derive(Clone, Debug, PartialEq)]
pub enum AmfKind {
    /// AMF0 Number / AMF3 Number: raw f64 bits (sign of zero preserved).
    Number(f64),
    /// AMF3 Integer marker (`0x04`); encodes as AMF0 Number in AMF0.
    Integer(i32),
    Bool(bool),
    Null,
    Undefined,
    /// A string value (AMF0 String/LongString, AMF3 String).
    Str(String),
    /// Date; `timezone` is only written in AMF0 (default 0).
    Date { time: f64, timezone: Option<u16> },
    /// XML document (AMF3 `0x07`) or XML string (AMF3 `0x0B`); AMF0 uses the
    /// single `0x0F` marker for both.
    Xml { text: String, is_string: bool },
    ByteArray(Vec<u8>),
    VectorInt { values: Vec<i32>, fixed: bool },
    VectorUInt { values: Vec<u32>, fixed: bool },
    VectorDouble { values: Vec<f64>, fixed: bool },
    /// Vector with element nodes in `items`; `type_name` is the class alias
    /// (or `""`).
    VectorObject { type_name: String, fixed: bool },
    /// Plain object (`class: None`) or object with a class definition.
    /// Properties live in `AmfNode::props`.
    Object { class: Option<ClassDef> },
    /// Array: dense values in `items`, named/assoc entries in `props`.
    Array { length: Option<u32> },
    /// Dictionary; `items` holds interleaved key/value node ids.
    Dictionary { weak_keys: bool },
    /// Externalizable object: class name in the kind, opaque payload in
    /// `items[0]` (a node whose payload bytes are written verbatim after the
    /// class definition).
    External { class_name: String },
    /// AMF0 Unsupported (`0x0D`); encodes as Undefined in AMF3.
    Unsupported,
}

impl AmfKind {
    /// Whether values of this kind take part in the reference tables of the
    /// given dialect.
    ///
    /// AMF0: objects, arrays, dates and XML (Flash Player gives Date and XML
    /// reference indices even though the spec does not list them).
    /// AMF3: objects, arrays, dates, byte arrays, vectors, dictionaries and
    /// external objects — but **not** XML, which is never referenced on the
    /// AMF3 wire.
    pub fn is_referenceable(&self, version: AmfVersion) -> bool {
        match version {
            AmfVersion::Amf0 => matches!(
                self,
                AmfKind::Object { .. }
                    | AmfKind::Array { .. }
                    | AmfKind::Date { .. }
                    | AmfKind::Xml { .. }
            ),
            AmfVersion::Amf3 => matches!(
                self,
                AmfKind::Object { .. }
                    | AmfKind::Array { .. }
                    | AmfKind::Date { .. }
                    | AmfKind::ByteArray(_)
                    | AmfKind::VectorInt { .. }
                    | AmfKind::VectorUInt { .. }
                    | AmfKind::VectorDouble { .. }
                    | AmfKind::VectorObject { .. }
                    | AmfKind::Dictionary { .. }
                    | AmfKind::External { .. }
            ),
        }
    }

    /// The AMF3 wire marker for referenceable kinds, or `None` when the kind
    /// is not referenceable in AMF3.
    pub fn amf3_marker(&self) -> Option<u8> {
        match self {
            AmfKind::Object { .. } | AmfKind::External { .. } => Some(marker3::OBJECT),
            AmfKind::Array { .. } => Some(marker3::ARRAY),
            AmfKind::Date { .. } => Some(marker3::DATE),
            AmfKind::ByteArray(_) => Some(marker3::BYTE_ARRAY),
            AmfKind::VectorInt { .. } => Some(marker3::VECTOR_INT),
            AmfKind::VectorUInt { .. } => Some(marker3::VECTOR_UINT),
            AmfKind::VectorDouble { .. } => Some(marker3::VECTOR_DOUBLE),
            AmfKind::VectorObject { .. } => Some(marker3::VECTOR_OBJECT),
            AmfKind::Dictionary { .. } => Some(marker3::DICTIONARY),
            _ => None,
        }
    }
}

/// One node of the decoded/decoded value graph.
#[derive(Clone, Debug)]
pub struct AmfNode {
    pub kind: AmfKind,
    /// Positional children (dense array values, vector elements, dictionary
    /// key/value pairs in stream order, external payload).
    pub items: Vec<NodeId>,
    /// Named children (object properties, array assoc entries), in stream
    /// order.
    pub props: Vec<(String, NodeId)>,
}

/// A graph of [`AmfNode`]s: the neutral interchange format between the AVM
/// object world and the codec.  Node identity is what drives reference
/// tables: placing the same `NodeId` at two positions makes the encoder emit
/// a value + reference pair, and the decoder hands the same `NodeId` back for
/// repeated references (restoring sharing and cycles).
#[derive(Clone, Debug, Default)]
pub struct AmfGraph {
    pub nodes: Vec<AmfNode>,
}

impl AmfGraph {
    pub fn new() -> Self {
        AmfGraph { nodes: Vec::new() }
    }

    pub fn len(&self) -> usize {
        self.nodes.len()
    }

    pub fn is_empty(&self) -> bool {
        self.nodes.is_empty()
    }

    pub fn node(&self, id: NodeId) -> Option<&AmfNode> {
        self.nodes.get(id as usize)
    }

    fn push(&mut self, kind: AmfKind) -> NodeId {
        let id = self.nodes.len() as NodeId;
        self.nodes.push(AmfNode {
            kind,
            items: Vec::new(),
            props: Vec::new(),
        });
        id
    }

    /// Append a named child (object property / assoc entry).  Invalid ids
    /// are ignored (host bug, never a panic).
    pub fn set_prop(&mut self, id: NodeId, name: impl Into<String>, child: NodeId) {
        if let Some(n) = self.nodes.get_mut(id as usize) {
            n.props.push((name.into(), child));
        }
    }

    /// Append a positional child (dense value / vector element / dict pair).
    /// Invalid ids are ignored (host bug, never a panic).
    pub fn add_item(&mut self, id: NodeId, child: NodeId) {
        if let Some(n) = self.nodes.get_mut(id as usize) {
            n.items.push(child);
        }
    }

    pub fn add_number(&mut self, v: f64) -> NodeId {
        self.push(AmfKind::Number(v))
    }
    pub fn add_integer(&mut self, v: i32) -> NodeId {
        self.push(AmfKind::Integer(v))
    }
    pub fn add_bool(&mut self, v: bool) -> NodeId {
        self.push(AmfKind::Bool(v))
    }
    pub fn add_null(&mut self) -> NodeId {
        self.push(AmfKind::Null)
    }
    pub fn add_undefined(&mut self) -> NodeId {
        self.push(AmfKind::Undefined)
    }
    pub fn add_string(&mut self, v: impl Into<String>) -> NodeId {
        self.push(AmfKind::Str(v.into()))
    }
    pub fn add_date(&mut self, time: f64, timezone: Option<u16>) -> NodeId {
        self.push(AmfKind::Date { time, timezone })
    }
    pub fn add_xml(&mut self, text: impl Into<String>, is_string: bool) -> NodeId {
        self.push(AmfKind::Xml {
            text: text.into(),
            is_string,
        })
    }
    pub fn add_byte_array(&mut self, bytes: Vec<u8>) -> NodeId {
        self.push(AmfKind::ByteArray(bytes))
    }
    pub fn add_vector_int(&mut self, values: Vec<i32>, fixed: bool) -> NodeId {
        self.push(AmfKind::VectorInt { values, fixed })
    }
    pub fn add_vector_uint(&mut self, values: Vec<u32>, fixed: bool) -> NodeId {
        self.push(AmfKind::VectorUInt { values, fixed })
    }
    pub fn add_vector_double(&mut self, values: Vec<f64>, fixed: bool) -> NodeId {
        self.push(AmfKind::VectorDouble { values, fixed })
    }
    pub fn add_vector_object(&mut self, type_name: impl Into<String>, fixed: bool) -> NodeId {
        self.push(AmfKind::VectorObject {
            type_name: type_name.into(),
            fixed,
        })
    }
    pub fn add_object(&mut self, class: Option<ClassDef>) -> NodeId {
        self.push(AmfKind::Object { class })
    }
    pub fn add_array(&mut self, length: Option<u32>) -> NodeId {
        self.push(AmfKind::Array { length })
    }
    pub fn add_dictionary(&mut self, weak_keys: bool) -> NodeId {
        self.push(AmfKind::Dictionary { weak_keys })
    }
    pub fn add_external(&mut self, class_name: impl Into<String>) -> NodeId {
        self.push(AmfKind::External {
            class_name: class_name.into(),
        })
    }
    pub fn add_unsupported(&mut self) -> NodeId {
        self.push(AmfKind::Unsupported)
    }
}

// ---------------------------------------------------------------------------
// Little-endian-free primitive readers/writers (AMF is big-endian throughout)
// ---------------------------------------------------------------------------

fn read_u8(data: &[u8], pos: usize) -> Result<(u8, usize), AmfError> {
    match data.get(pos) {
        Some(&b) => Ok((b, pos + 1)),
        None => Err(AmfError::Eof {
            needed: 1,
            available: data.len().saturating_sub(pos),
        }),
    }
}

fn read_u16(data: &[u8], pos: usize) -> Result<(u16, usize), AmfError> {
    if pos + 2 > data.len() {
        return Err(AmfError::Eof {
            needed: 2,
            available: data.len().saturating_sub(pos),
        });
    }
    Ok((
        ((data[pos] as u16) << 8) | data[pos + 1] as u16,
        pos + 2,
    ))
}

fn read_u32(data: &[u8], pos: usize) -> Result<(u32, usize), AmfError> {
    if pos + 4 > data.len() {
        return Err(AmfError::Eof {
            needed: 4,
            available: data.len().saturating_sub(pos),
        });
    }
    Ok((
        ((data[pos] as u32) << 24)
            | ((data[pos + 1] as u32) << 16)
            | ((data[pos + 2] as u32) << 8)
            | data[pos + 3] as u32,
        pos + 4,
    ))
}

fn read_f64(data: &[u8], pos: usize) -> Result<(f64, usize), AmfError> {
    let (bits, pos) = read_u64(data, pos)?;
    Ok((f64::from_bits(bits), pos))
}

fn read_u64(data: &[u8], pos: usize) -> Result<(u64, usize), AmfError> {
    if pos + 8 > data.len() {
        return Err(AmfError::Eof {
            needed: 8,
            available: data.len().saturating_sub(pos),
        });
    }
    let mut bits: u64 = 0;
    for i in 0..8 {
        bits = (bits << 8) | data[pos + i] as u64;
    }
    Ok((bits, pos + 8))
}

fn read_i32(data: &[u8], pos: usize) -> Result<(i32, usize), AmfError> {
    let (v, pos) = read_u32(data, pos)?;
    Ok((v as i32, pos))
}

fn push_u8(out: &mut Vec<u8>, v: u8) {
    out.push(v);
}

fn push_u16(out: &mut Vec<u8>, v: u16) {
    out.push((v >> 8) as u8);
    out.push(v as u8);
}

fn push_u32(out: &mut Vec<u8>, v: u32) {
    out.push((v >> 24) as u8);
    out.push((v >> 16) as u8);
    out.push((v >> 8) as u8);
    out.push(v as u8);
}

fn push_f64(out: &mut Vec<u8>, v: f64) {
    push_u64(out, v.to_bits());
}

fn push_u64(out: &mut Vec<u8>, v: u64) {
    for i in (0..8).rev() {
        out.push((v >> (i * 8)) as u8);
    }
}

/// Validate + copy a UTF-8 payload.
fn utf8_payload(data: &[u8], pos: usize, len: usize) -> Result<(String, usize), AmfError> {
    if pos + len > data.len() {
        return Err(AmfError::Eof {
            needed: len,
            available: data.len().saturating_sub(pos),
        });
    }
    let s = std::str::from_utf8(&data[pos..pos + len])
        .map_err(|_| AmfError::InvalidUtf8)?
        .to_string();
    Ok((s, pos + len))
}// ---------------------------------------------------------------------------
// Variable-length integer encoding (AMF3)
// ---------------------------------------------------------------------------
//
// This mirrors the reference implementation byte-for-byte, including its
// quirks for large/negative values: negative numbers are biased by
// `+ 0x2000_0000` before encoding, the 4-byte form carries a full final byte,
// and the unsigned reader applies a `<< 1; + 1` correction when bit 28 is set.

/// Encode a 32-bit integer in the AMF3 variable-length format.
fn write_int(out: &mut Vec<u8>, i: i32) {
    let n: i32 = if i < 0 {
        i.wrapping_add(0x2000_0000)
    } else {
        i
    };

    if n > 0x1f_ffff {
        push_u8(out, ((n >> (7 * 3 + 1)) | 0x80) as u8);
        push_u8(out, ((n >> (7 * 2 + 1)) | 0x80) as u8);
        push_u8(out, ((n >> (7 + 1)) | 0x80) as u8);
        push_u8(out, (n & 0xff) as u8);
    } else if n > 0x3fff {
        push_u8(out, ((n >> (7 * 2)) | 0x80) as u8);
        push_u8(out, ((n >> 7) | 0x80) as u8);
        push_u8(out, (n & 0x7f) as u8);
    } else if n > 0x7f {
        push_u8(out, ((n >> 7) | 0x80) as u8);
        push_u8(out, (n & 0x7f) as u8);
    } else {
        push_u8(out, (n & 0x7f) as u8);
    }
}

/// Decode a 32-bit integer from the AMF3 variable-length format (signed).
fn read_int_signed(data: &[u8], pos: usize) -> Result<(i32, usize), AmfError> {
    let (num, mut pos) = read_u8(data, pos)?;
    let mut value: i32 = (num & 0x7f) as i32;
    if num & 0x80 == 0 {
        return Ok((value, pos));
    }

    for _ in 0..2 {
        let (num2, p) = read_u8(data, pos)?;
        pos = p;
        value = (value << 7) | (num2 & 0x7f) as i32;
        if num2 & 0x80 == 0 {
            return Ok((value, pos));
        }
    }
    let (num3, p) = read_u8(data, pos)?;
    pos = p;
    value = (value << 8) | num3 as i32;

    if value & 0x1000_0000 != 0 {
        value -= 0x2000_0000;
    }

    Ok((value, pos))
}

/// Decode a 32-bit integer from the AMF3 variable-length format (unsigned).
fn read_int(data: &[u8], pos: usize) -> Result<(u32, usize), AmfError> {
    let (num, mut pos) = read_u8(data, pos)?;
    let mut value: u32 = (num & 0x7f) as u32;
    if num & 0x80 == 0 {
        return Ok((value, pos));
    }

    for _ in 0..2 {
        let (num2, p) = read_u8(data, pos)?;
        pos = p;
        value = (value << 7) | (num2 & 0x7f) as u32;
        if num2 & 0x80 == 0 {
            return Ok((value, pos));
        }
    }
    let (num3, p) = read_u8(data, pos)?;
    pos = p;
    value = (value << 8) | num3 as u32;

    if value & 0x1000_0000 != 0 {
        value = value.wrapping_shl(1);
        value = value.wrapping_add(1);
    }

    Ok((value, pos))
}

/// AMF3 "length" field: odd values are inline sizes, even values are
/// references into the relevant table.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Length {
    Size(u32),
    Reference(u32),
}

fn read_length(data: &[u8], pos: usize) -> Result<(Length, usize), AmfError> {
    let (val, pos) = read_int(data, pos)?;
    Ok((
        if val & 0x01 == 0 {
            Length::Reference(val >> 1)
        } else {
            Length::Size(val >> 1)
        },
        pos,
    ))
}

fn write_length_size(out: &mut Vec<u8>, x: u32) {
    let v = x.wrapping_shl(1) | 1;
    write_int(out, v as i32);
}

fn write_length_reference(out: &mut Vec<u8>, x: u32) {
    let v = x.wrapping_shl(1);
    write_int(out, v as i32);
}

// ---------------------------------------------------------------------------
// AMF0 / AMF3 encoder
// ---------------------------------------------------------------------------

/// AMF0 type markers.
mod marker0 {
    pub const NUMBER: u8 = 0x00;
    pub const BOOLEAN: u8 = 0x01;
    pub const STRING: u8 = 0x02;
    pub const OBJECT: u8 = 0x03;
    pub const MOVIE_CLIP: u8 = 0x04;
    pub const NULL: u8 = 0x05;
    pub const UNDEFINED: u8 = 0x06;
    pub const REFERENCE: u8 = 0x07;
    pub const ECMA_ARRAY: u8 = 0x08;
    pub const OBJECT_END: u8 = 0x09;
    pub const STRICT_ARRAY: u8 = 0x0A;
    pub const DATE: u8 = 0x0B;
    pub const LONG_STRING: u8 = 0x0C;
    pub const UNSUPPORTED: u8 = 0x0D;
    pub const RECORD_SET: u8 = 0x0E;
    pub const XML: u8 = 0x0F;
    pub const TYPED_OBJECT: u8 = 0x10;
    pub const AMF3: u8 = 0x11;
}

/// AMF3 type markers.
mod marker3 {
    pub const UNDEFINED: u8 = 0x00;
    pub const NULL: u8 = 0x01;
    pub const FALSE: u8 = 0x02;
    pub const TRUE: u8 = 0x03;
    pub const INTEGER: u8 = 0x04;
    pub const NUMBER: u8 = 0x05;
    pub const STRING: u8 = 0x06;
    pub const XML: u8 = 0x07;
    pub const DATE: u8 = 0x08;
    pub const ARRAY: u8 = 0x09;
    pub const OBJECT: u8 = 0x0A;
    pub const XML_STRING: u8 = 0x0B;
    pub const BYTE_ARRAY: u8 = 0x0C;
    pub const VECTOR_INT: u8 = 0x0D;
    pub const VECTOR_UINT: u8 = 0x0E;
    pub const VECTOR_DOUBLE: u8 = 0x0F;
    pub const VECTOR_OBJECT: u8 = 0x10;
    pub const DICTIONARY: u8 = 0x11;
}

/// Encoder state for one `writeObject`-style pass.
///
/// Reference tables are keyed by [`NodeId`]: putting the same node at several
/// positions in the graph makes the encoder write the value once and a
/// reference thereafter (AMF0: `0x07` + u16; AMF3: marker + even U29).
pub struct AmfEncoder {
    version: AmfVersion,
    out: Vec<u8>,
    // AMF0 object reference table (index -> node).
    refs0: Vec<NodeId>,
    seen0: HashMap<NodeId, u16>,
    // AMF3 object reference table (index -> node).
    refs3: Vec<NodeId>,
    seen3: HashMap<NodeId, u32>,
    // AMF3 string table (content-based).
    strings: Vec<Vec<u8>>,
    string_index: HashMap<Vec<u8>, u32>,
    // AMF3 trait table (content-based class definitions).
    traits: Vec<ClassDef>,
    trait_index: HashMap<ClassDef, u32>,
}

impl AmfEncoder {
    pub fn new(version: AmfVersion) -> Self {
        AmfEncoder {
            version,
            out: Vec::new(),
            refs0: Vec::new(),
            seen0: HashMap::new(),
            refs3: Vec::new(),
            seen3: HashMap::new(),
            strings: Vec::new(),
            string_index: HashMap::new(),
            traits: Vec::new(),
            trait_index: HashMap::new(),
        }
    }

    /// Encode `root` from `graph` and return the wire bytes.
    pub fn encode(&mut self, graph: &AmfGraph, root: NodeId) -> Result<Vec<u8>, AmfError> {
        self.out.clear();
        self.refs0.clear();
        self.seen0.clear();
        self.refs3.clear();
        self.seen3.clear();
        self.strings.clear();
        self.string_index.clear();
        self.traits.clear();
        self.trait_index.clear();
        match self.version {
            AmfVersion::Amf0 => self.value0(graph, root, 0)?,
            AmfVersion::Amf3 => self.value3(graph, root, 0)?,
        }
        Ok(std::mem::take(&mut self.out))
    }

    fn node<'g>(&self, graph: &'g AmfGraph, id: NodeId) -> Result<&'g AmfNode, AmfError> {
        graph
            .node(id)
            .ok_or(AmfError::ReferenceOutOfRange { index: id })
    }

    fn check_depth(&self, depth: usize) -> Result<(), AmfError> {
        if depth > MAX_DEPTH {
            Err(AmfError::TooDeep { depth })
        } else {
            Ok(())
        }
    }

    // -- AMF3 helpers -------------------------------------------------------

    /// Write an AMF3 byte string with the content-based string table.
    fn string3(&mut self, bytes: &[u8]) {
        if bytes.is_empty() {
            write_length_size(&mut self.out, 0);
            return;
        }
        let key = bytes.to_vec();
        match self.string_index.get(&key) {
            Some(&idx) => write_length_reference(&mut self.out, idx),
            None => {
                let idx = self.strings.len() as u32;
                self.strings.push(key.clone());
                self.string_index.insert(key, idx);
                write_length_size(&mut self.out, bytes.len() as u32);
                self.out.extend_from_slice(bytes);
            }
        }
    }

    fn string3_str(&mut self, s: &str) {
        self.string3(s.as_bytes());
    }

    // -- AMF0 value writer --------------------------------------------------

    fn value0(&mut self, graph: &AmfGraph, id: NodeId, depth: usize) -> Result<(), AmfError> {
        self.check_depth(depth)?;
        let node = self.node(graph, id)?;

        // Identity references for the referenceable kinds (Flash Player gives
        // Date and XML reference indices too; the container gets index 0).
        if node.kind.is_referenceable(AmfVersion::Amf0) {
            if let Some(&idx) = self.seen0.get(&id) {
                push_u8(&mut self.out, marker0::REFERENCE);
                push_u16(&mut self.out, idx);
                return Ok(());
            }
            let idx = self.refs0.len() as u16;
            self.refs0.push(id);
            self.seen0.insert(id, idx);
        }

        match &node.kind {
            AmfKind::Number(f) => {
                push_u8(&mut self.out, marker0::NUMBER);
                push_f64(&mut self.out, *f);
            }
            // AMF0 has no Integer marker; integers become Numbers.
            AmfKind::Integer(i) => {
                push_u8(&mut self.out, marker0::NUMBER);
                push_f64(&mut self.out, *i as f64);
            }
            AmfKind::Bool(b) => {
                // AMF0 booleans are a single marker plus a value byte.
                push_u8(&mut self.out, marker0::BOOLEAN);
                push_u8(&mut self.out, *b as u8);
            }
            AmfKind::Null => push_u8(&mut self.out, marker0::NULL),
            AmfKind::Undefined => push_u8(&mut self.out, marker0::UNDEFINED),
            AmfKind::Unsupported => push_u8(&mut self.out, marker0::UNSUPPORTED),
            AmfKind::Str(s) => {
                let bytes = s.as_bytes();
                if bytes.len() > 65535 {
                    push_u8(&mut self.out, marker0::LONG_STRING);
                    push_u32(&mut self.out, bytes.len() as u32);
                    self.out.extend_from_slice(bytes);
                } else {
                    push_u8(&mut self.out, marker0::STRING);
                    push_u16(&mut self.out, bytes.len() as u16);
                    self.out.extend_from_slice(bytes);
                }
            }
            AmfKind::Date { time, timezone } => {
                push_u8(&mut self.out, marker0::DATE);
                push_f64(&mut self.out, *time);
                push_u16(&mut self.out, timezone.unwrap_or(0));
            }
            AmfKind::Xml { text, .. } => {
                push_u8(&mut self.out, marker0::XML);
                let bytes = text.as_bytes();
                push_u32(&mut self.out, bytes.len() as u32);
                self.out.extend_from_slice(bytes);
            }
            AmfKind::Object { class } => match class {
                Some(cd) => {
                    // Typed object: 0x10 + class name + entries + end.
                    push_u8(&mut self.out, marker0::TYPED_OBJECT);
                    self.amf0_name(cd.name.as_bytes());
                    self.object0_entries(graph, node, depth)?;
                }
                None => {
                    push_u8(&mut self.out, marker0::OBJECT);
                    self.object0_entries(graph, node, depth)?;
                }
            },
            AmfKind::Array { length } => {
                // ByteArray.writeObject always uses ECMAArray in AMF0.
                push_u8(&mut self.out, marker0::ECMA_ARRAY);
                let len = length.unwrap_or(node.items.len() as u32);
                push_u32(&mut self.out, len);
                for (i, child) in node.items.iter().enumerate() {
                    self.amf0_name(i.to_string().as_bytes());
                    self.value0(graph, *child, depth + 1)?;
                }
                for (name, child) in &node.props {
                    self.amf0_name(name.as_bytes());
                    self.value0(graph, *child, depth + 1)?;
                }
                push_u16(&mut self.out, 0);
                push_u8(&mut self.out, marker0::OBJECT_END);
            }
            // Types without an AMF0 representation become Unsupported,
            // matching the reference implementation.
            AmfKind::ByteArray(_)
            | AmfKind::VectorInt { .. }
            | AmfKind::VectorUInt { .. }
            | AmfKind::VectorDouble { .. }
            | AmfKind::VectorObject { .. }
            | AmfKind::Dictionary { .. }
            | AmfKind::External { .. } => {
                push_u8(&mut self.out, marker0::UNSUPPORTED);
            }
        }
        Ok(())
    }

    fn amf0_name(&mut self, bytes: &[u8]) {
        // The reference implementation truncates oversized names; mirrored.
        push_u16(&mut self.out, bytes.len() as u16);
        self.out.extend_from_slice(bytes);
    }

    fn object0_entries(
        &mut self,
        graph: &AmfGraph,
        node: &AmfNode,
        depth: usize,
    ) -> Result<(), AmfError> {
        for (name, child) in &node.props {
            self.amf0_name(name.as_bytes());
            self.value0(graph, *child, depth + 1)?;
        }
        push_u16(&mut self.out, 0);
        push_u8(&mut self.out, marker0::OBJECT_END);
        Ok(())
    }

    // -- AMF3 value writer --------------------------------------------------

    fn value3(&mut self, graph: &AmfGraph, id: NodeId, depth: usize) -> Result<(), AmfError> {
        self.check_depth(depth)?;
        let node = self.node(graph, id)?;

        // Identity reference check for referenceable kinds.  The index is
        // assigned *before* children are written so that cycles and shared
        // subgraphs terminate and stay consistent.
        if let Some(marker) = node.kind.amf3_marker() {
            if let Some(&idx) = self.seen3.get(&id) {
                push_u8(&mut self.out, marker);
                write_length_reference(&mut self.out, idx);
                return Ok(());
            }
            let idx = self.refs3.len() as u32;
            self.refs3.push(id);
            self.seen3.insert(id, idx);
        }

        match &node.kind {
            AmfKind::Number(f) => {
                push_u8(&mut self.out, marker3::NUMBER);
                push_f64(&mut self.out, *f);
            }
            AmfKind::Integer(i) => {
                push_u8(&mut self.out, marker3::INTEGER);
                write_int(&mut self.out, *i);
            }
            AmfKind::Bool(b) => {
                push_u8(
                    &mut self.out,
                    if *b { marker3::TRUE } else { marker3::FALSE },
                );
            }
            AmfKind::Null => push_u8(&mut self.out, marker3::NULL),
            AmfKind::Undefined => push_u8(&mut self.out, marker3::UNDEFINED),
            // AMF3 has no Unsupported marker; it becomes Undefined.
            AmfKind::Unsupported => push_u8(&mut self.out, marker3::UNDEFINED),
            AmfKind::Str(s) => {
                push_u8(&mut self.out, marker3::STRING);
                self.string3_str(s);
            }
            AmfKind::Date { time, .. } => {
                push_u8(&mut self.out, marker3::DATE);
                write_length_size(&mut self.out, 0);
                push_f64(&mut self.out, *time);
            }
            AmfKind::Xml { text, is_string } => {
                push_u8(
                    &mut self.out,
                    if *is_string {
                        marker3::XML_STRING
                    } else {
                        marker3::XML
                    },
                );
                let bytes = text.as_bytes();
                write_length_size(&mut self.out, bytes.len() as u32);
                self.out.extend_from_slice(bytes);
            }
            AmfKind::ByteArray(bytes) => {
                push_u8(&mut self.out, marker3::BYTE_ARRAY);
                write_length_size(&mut self.out, bytes.len() as u32);
                self.out.extend_from_slice(bytes);
            }
            AmfKind::VectorInt { values, fixed } => {
                push_u8(&mut self.out, marker3::VECTOR_INT);
                write_length_size(&mut self.out, values.len() as u32);
                push_u8(&mut self.out, *fixed as u8);
                for &v in values {
                    push_u32(&mut self.out, v as u32);
                }
            }
            AmfKind::VectorUInt { values, fixed } => {
                push_u8(&mut self.out, marker3::VECTOR_UINT);
                write_length_size(&mut self.out, values.len() as u32);
                push_u8(&mut self.out, *fixed as u8);
                for &v in values {
                    push_u32(&mut self.out, v);
                }
            }
            AmfKind::VectorDouble { values, fixed } => {
                push_u8(&mut self.out, marker3::VECTOR_DOUBLE);
                write_length_size(&mut self.out, values.len() as u32);
                push_u8(&mut self.out, *fixed as u8);
                for &v in values {
                    push_f64(&mut self.out, v);
                }
            }
            AmfKind::VectorObject { type_name, fixed } => {
                push_u8(&mut self.out, marker3::VECTOR_OBJECT);
                write_length_size(&mut self.out, node.items.len() as u32);
                push_u8(&mut self.out, *fixed as u8);
                self.string3_str(type_name);
                for &child in &node.items {
                    self.value3(graph, child, depth + 1)?;
                }
            }
            AmfKind::Dictionary { weak_keys } => {
                push_u8(&mut self.out, marker3::DICTIONARY);
                write_length_size(&mut self.out, (node.items.len() / 2) as u32);
                push_u8(&mut self.out, *weak_keys as u8);
                for &child in &node.items {
                    self.value3(graph, child, depth + 1)?;
                }
            }
            AmfKind::Object { class } => {
                push_u8(&mut self.out, marker3::OBJECT);
                self.object3(graph, node, class.as_ref(), depth)?;
            }
            AmfKind::External { class_name } => {
                push_u8(&mut self.out, marker3::OBJECT);
                let cd = ClassDef {
                    name: class_name.clone(),
                    dynamic: false,
                    external: true,
                    static_properties: Vec::new(),
                };
                self.object3(graph, node, Some(&cd), depth)?;
            }
            AmfKind::Array { .. } => {
                push_u8(&mut self.out, marker3::ARRAY);
                write_length_size(&mut self.out, node.items.len() as u32);
                for (name, child) in &node.props {
                    self.string3_str(name);
                    self.value3(graph, *child, depth + 1)?;
                }
                self.string3(&[]); // empty key terminates the assoc part
                for &child in &node.items {
                    self.value3(graph, child, depth + 1)?;
                }
            }
        }
        Ok(())
    }

    /// Write the class-definition header plus properties for an AMF3 object.
    fn object3(
        &mut self,
        graph: &AmfGraph,
        node: &AmfNode,
        class: Option<&ClassDef>,
        depth: usize,
    ) -> Result<(), AmfError> {
        let def = class.cloned().unwrap_or_default();

        // Trait table lookup (content-based class definitions).
        let existing = self.trait_index.get(&def).copied();

        let static_count = def.static_properties.len() as u32;
        let encoding: u32 = if def.external {
            0b01
        } else if def.dynamic {
            0b10
        } else {
            0b00
        };
        let x = static_count.wrapping_shl(2) | encoding;
        let header = x.wrapping_shl(2) | 3;

        match existing {
            Some(idx) => {
                // Trait reference: index << 2 | 1, then the property payload.
                let v = idx.wrapping_shl(2) | 1;
                write_int(&mut self.out, v as i32);
            }
            None => {
                write_int(&mut self.out, header as i32);
                // Inline class definition: name + static property names.
                self.string3(def.name.as_bytes());
                for sp in &def.static_properties {
                    self.string3_str(sp);
                }
                let idx = self.traits.len() as u32;
                self.traits.push(def.clone());
                self.trait_index.insert(def.clone(), idx);
            }
        }

        if def.external {
            // Opaque payload: bytes of items[0] (a ByteArray node), verbatim.
            if let Some(&payload_id) = node.items.first() {
                if let Some(pn) = graph.node(payload_id) {
                    if let AmfKind::ByteArray(bytes) = &pn.kind {
                        self.out.extend_from_slice(bytes);
                    }
                }
            }
            return Ok(());
        }

        if !def.dynamic {
            // Sealed, non-external: only the declared static properties.
            for (name, child) in &node.props {
                if def.static_properties.iter().any(|sp| sp == name) {
                    self.value3(graph, *child, depth + 1)?;
                }
            }
            return Ok(());
        }

        // Dynamic: static values first, then named dynamic props, then the
        // empty-string terminator.
        for (name, child) in &node.props {
            if def.static_properties.iter().any(|sp| sp == name) {
                self.value3(graph, *child, depth + 1)?;
            }
        }
        for (name, child) in &node.props {
            if !def.static_properties.iter().any(|sp| sp == name) {
                self.string3_str(name);
                self.value3(graph, *child, depth + 1)?;
            }
        }
        self.string3(&[]);
        Ok(())
    }
}// ---------------------------------------------------------------------------
// Decoder
// ---------------------------------------------------------------------------

/// Result of a successful decode: the value graph, its root, and how many
/// bytes of input the root value consumed (ByteArray `readObject` leaves the
/// position just past the value; trailing bytes are untouched).
#[derive(Debug)]
pub struct AmfDecodeOutput {
    pub graph: AmfGraph,
    pub root: NodeId,
    pub consumed: usize,
}

/// Decoder for AMF0 or AMF3 streams.
///
/// Each [`AmfDecoder::decode`] call models one `ByteArray.readObject`: the
/// AMF3 string/object/trait tables and the AMF0 reference table start empty
/// for every call (a fresh writer produces fresh tables), while registered
/// external decoders persist.  AMF0 `0x11`-embedded AMF3 values share the
/// table state of the enclosing call, mirroring the reference implementation.
pub struct AmfDecoder {
    version: AmfVersion,
    // AMF3 string table (content-based, index order = first-write order).
    strings: Vec<Vec<u8>>,
    string_index: HashMap<Vec<u8>, u32>,
    // AMF3 object reference table (index order = first-parse order).
    objects: Vec<NodeId>,
    // AMF3 trait table (content-based class definitions).
    traits: Vec<ClassDef>,
    // AMF0 object reference table (index order = first-parse order).
    refs0: Vec<NodeId>,
    external: HashMap<String, Box<dyn AmfExternalDecoder>>,
}

impl AmfDecoder {
    pub fn new(version: AmfVersion) -> Self {
        AmfDecoder {
            version,
            strings: Vec::new(),
            string_index: HashMap::new(),
            objects: Vec::new(),
            traits: Vec::new(),
            refs0: Vec::new(),
            external: HashMap::new(),
        }
    }

    /// Register a decoder for `External`-attribute objects of `class_name`.
    pub fn register_external_decoder(
        &mut self,
        class_name: impl Into<String>,
        decoder: Box<dyn AmfExternalDecoder>,
    ) {
        self.external.insert(class_name.into(), decoder);
    }

    /// Decode one root value from `data`.
    pub fn decode(&mut self, data: &[u8]) -> Result<AmfDecodeOutput, AmfError> {
        // Fresh tables per value, like a fresh parse of one stream element.
        self.strings.clear();
        self.string_index.clear();
        self.objects.clear();
        self.traits.clear();
        self.refs0.clear();
        let mut graph = AmfGraph::new();
        let (root, consumed) = self.single_element(&mut graph, data, 0)?;
        Ok(AmfDecodeOutput {
            graph,
            root,
            consumed,
        })
    }

    fn single_element(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        depth: usize,
    ) -> Result<(NodeId, usize), AmfError> {
        match self.version {
            AmfVersion::Amf0 => self.single_element0(g, data, depth),
            AmfVersion::Amf3 => self.single_element3(g, data, depth),
        }
    }

    fn check_depth(&self, depth: usize) -> Result<(), AmfError> {
        if depth > MAX_DEPTH {
            Err(AmfError::TooDeep { depth })
        } else {
            Ok(())
        }
    }

    // -- AMF3 primitives ----------------------------------------------------

    /// AMF3 byte stream with the content-based string table.
    fn byte_stream(&mut self, data: &[u8], pos: usize) -> Result<(Vec<u8>, usize), AmfError> {
        let (len, pos) = read_length(data, pos)?;
        match len {
            Length::Size(len) => {
                let len = len as usize;
                if len > data.len().saturating_sub(pos) {
                    return Err(AmfError::Eof {
                        needed: len,
                        available: data.len().saturating_sub(pos),
                    });
                }
                let bytes = data[pos..pos + len].to_vec();
                if !bytes.is_empty() {
                    let idx = self.strings.len() as u32;
                    self.strings.push(bytes.clone());
                    self.string_index.insert(bytes.clone(), idx);
                }
                Ok((bytes, pos + len))
            }
            Length::Reference(idx) => {
                let got = self
                    .strings
                    .get(idx as usize)
                    .cloned()
                    .ok_or(AmfError::StringReferenceOutOfRange { index: idx })?;
                Ok((got, pos))
            }
        }
    }

    fn string3(&mut self, data: &[u8], pos: usize) -> Result<(String, usize), AmfError> {
        let (bytes, pos) = self.byte_stream(data, pos)?;
        if bytes.is_empty() {
            return Ok((String::new(), pos));
        }
        let s = String::from_utf8(bytes).map_err(|_| AmfError::InvalidUtf8)?;
        Ok((s, pos))
    }

    fn object_ref3(&self, index: u32) -> Result<NodeId, AmfError> {
        self.objects
            .get(index as usize)
            .copied()
            .ok_or(AmfError::ReferenceOutOfRange { index })
    }

    /// Parse an inline or referenced AMF3 class definition.  `length` is the
    /// header value already shifted right once by the object parser (odd =
    /// inline, even = trait-table reference).
    fn class_def3(&mut self, data: &[u8], pos: usize, length: u32)
        -> Result<(ClassDef, usize), AmfError>
    {
        if length & 0x01 == 0 {
            let idx = length >> 1;
            return self
                .traits
                .get(idx as usize)
                .cloned()
                .map(|cd| (cd, pos))
                .ok_or(AmfError::TraitReferenceOutOfRange { index: idx });
        }

        let length = length >> 1;
        let (name_bytes, pos) = self.byte_stream(data, pos)?;
        let name = if name_bytes.is_empty() {
            String::new()
        } else {
            String::from_utf8(name_bytes).map_err(|_| AmfError::InvalidUtf8)?
        };

        let encoding = length & 0x03;
        let attr_count = (length >> 2) as usize;
        // OOM guard: each static property name needs at least one byte.
        if attr_count > data.len().saturating_sub(pos) {
            return Err(AmfError::TooLarge {
                count: attr_count as u64,
                available: data.len().saturating_sub(pos),
            });
        }
        let mut statics = Vec::with_capacity(attr_count);
        let mut pos = pos;
        for _ in 0..attr_count {
            let (s, p) = self.string3(data, pos)?;
            statics.push(s);
            pos = p;
        }

        let cd = ClassDef {
            name,
            dynamic: encoding & 0b10 == 0b10,
            external: encoding & 0b01 == 0b01,
            static_properties: statics,
        };
        self.traits.push(cd.clone());
        Ok((cd, pos))
    }

    // -- AMF0 ----------------------------------------------------------------

    fn single_element0(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        depth: usize,
    ) -> Result<(NodeId, usize), AmfError> {
        self.check_depth(depth)?;
        let (marker, pos) = read_u8(data, 0)?;
        match marker {
            marker0::NUMBER => {
                let (f, pos) = read_f64(data, pos)?;
                Ok((g.push(AmfKind::Number(f)), pos))
            }
            marker0::BOOLEAN => {
                let (v, pos) = read_u8(data, pos)?;
                Ok((g.push(AmfKind::Bool(v > 0)), pos))
            }
            marker0::STRING => {
                let (s, pos) = self.read_amf0_string(data, pos)?;
                Ok((g.push(AmfKind::Str(s)), pos))
            }
            marker0::OBJECT => {
                // The reference index is claimed before children are parsed so
                // nested references can point back at this container.
                let id = g.push(AmfKind::Object { class: None });
                self.refs0.push(id);
                let pos = self.object_entries0(g, data, pos, depth, id)?;
                Ok((id, pos))
            }
            marker0::MOVIE_CLIP | marker0::RECORD_SET | marker0::OBJECT_END => {
                Err(AmfError::UnsupportedType(marker))
            }
            marker0::NULL => Ok((g.push(AmfKind::Null), pos)),
            marker0::UNDEFINED => Ok((g.push(AmfKind::Undefined), pos)),
            marker0::REFERENCE => {
                let (idx, pos) = read_u16(data, pos)?;
                let id = self
                    .refs0
                    .get(idx as usize)
                    .copied()
                    .ok_or(AmfError::ReferenceOutOfRange { index: idx as u32 })?;
                Ok((id, pos))
            }
            marker0::ECMA_ARRAY => {
                let (length, pos) = read_u32(data, pos)?;
                let id = g.push(AmfKind::Array {
                    length: Some(length),
                });
                self.refs0.push(id);
                // Mirrors the reference implementation: ECMAArray decodes
                // with an empty dense part; every entry (including index
                // names) lands in the named-properties list.
                let pos = self.object_entries0(g, data, pos, depth, id)?;
                Ok((id, pos))
            }
            marker0::STRICT_ARRAY => {
                let (count, pos) = read_u32(data, pos)?;
                // OOM guard: each element needs at least one byte.
                if (count as usize) > data.len().saturating_sub(pos) {
                    return Err(AmfError::TooLarge {
                        count: count as u64,
                        available: data.len().saturating_sub(pos),
                    });
                }
                let id = g.push(AmfKind::Array { length: None });
                self.refs0.push(id);
                let mut pos = pos;
                for _ in 0..count {
                    let (child, consumed) = self.single_element0(g, &data[pos..], depth + 1)?;
                    g.add_item(id, child);
                    pos += consumed;
                }
                Ok((id, pos))
            }
            marker0::DATE => {
                let (time, pos) = read_f64(data, pos)?;
                let (tz, pos) = read_u16(data, pos)?;
                let id = g.push(AmfKind::Date {
                    time,
                    timezone: Some(tz),
                });
                self.refs0.push(id);
                Ok((id, pos))
            }
            marker0::LONG_STRING => {
                let (len, pos) = read_u32(data, pos)?;
                let (s, pos) = utf8_payload(data, pos, len as usize)?;
                Ok((g.push(AmfKind::Str(s)), pos))
            }
            marker0::UNSUPPORTED => Ok((g.push(AmfKind::Unsupported), pos)),
            marker0::XML => {
                let (len, pos) = read_u32(data, pos)?;
                let (s, pos) = utf8_payload(data, pos, len as usize)?;
                // The reference implementation reports AMF0 XML as a string.
                let id = g.push(AmfKind::Xml {
                    text: s,
                    is_string: true,
                });
                self.refs0.push(id);
                Ok((id, pos))
            }
            marker0::TYPED_OBJECT => {
                let (name, pos) = self.read_amf0_string(data, pos)?;
                let id = g.push(AmfKind::Object {
                    class: Some(ClassDef::named(name)),
                });
                self.refs0.push(id);
                let pos = self.object_entries0(g, data, pos, depth, id)?;
                Ok((id, pos))
            }
            marker0::AMF3 => {
                // Embedded AMF3 value; shares this call's AMF3 table state.
                let saved = self.version;
                self.version = AmfVersion::Amf3;
                let res = self.single_element3(g, &data[pos..], depth);
                self.version = saved;
                let (id, consumed) = res?;
                Ok((id, pos + consumed))
            }
            _ => {
                // Unknown markers decode as Unsupported (reference behavior).
                Ok((g.push(AmfKind::Unsupported), pos))
            }
        }
    }

    fn read_amf0_string(&mut self, data: &[u8], pos: usize) -> Result<(String, usize), AmfError> {
        let (len, pos) = read_u16(data, pos)?;
        let (s, pos) = utf8_payload(data, pos, len as usize)?;
        Ok((s, pos))
    }

    /// Parse `name + value` entries until an empty name followed by the
    /// object-end marker (`00 00 09`).  Entries are collected locally and
    /// assigned to `owner` at the end (children parsed in between may append
    /// nodes to the graph).
    fn object_entries0(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        pos: usize,
        depth: usize,
        owner: NodeId,
    ) -> Result<usize, AmfError> {
        let mut pos = pos;
        let mut props: Vec<(String, NodeId)> = Vec::new();
        loop {
            let (name_len, p) = read_u16(data, pos)?;
            let (name, p) = utf8_payload(data, p, name_len as usize)?;
            let (next, p2) = read_u8(data, p)?;
            if next == marker0::OBJECT_END {
                pos = p2;
                break;
            }
            let (child, consumed) = self.single_element0(g, &data[p..], depth + 1)?;
            props.push((name, child));
            pos = p + consumed;
        }
        if let Some(node) = g.nodes.get_mut(owner as usize) {
            node.props = props;
        }
        Ok(pos)
    }

    // -- AMF3 ----------------------------------------------------------------

    fn single_element3(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        depth: usize,
    ) -> Result<(NodeId, usize), AmfError> {
        self.check_depth(depth)?;
        let (marker, pos) = read_u8(data, 0)?;
        match marker {
            marker3::UNDEFINED => Ok((g.push(AmfKind::Undefined), pos)),
            marker3::NULL => Ok((g.push(AmfKind::Null), pos)),
            marker3::FALSE => Ok((g.push(AmfKind::Bool(false)), pos)),
            marker3::TRUE => Ok((g.push(AmfKind::Bool(true)), pos)),
            marker3::INTEGER => {
                let (v, pos) = read_int_signed(data, pos)?;
                Ok((g.push(AmfKind::Integer(v)), pos))
            }
            marker3::NUMBER => {
                let (f, pos) = read_f64(data, pos)?;
                Ok((g.push(AmfKind::Number(f)), pos))
            }
            marker3::STRING => {
                let (s, pos) = self.string3(data, pos)?;
                Ok((g.push(AmfKind::Str(s)), pos))
            }
            marker3::XML | marker3::XML_STRING => {
                let is_string = marker == marker3::XML_STRING;
                // XML takes a plain Length + raw UTF-8 (not the string table).
                let (len, pos) = read_length(data, pos)?;
                match len {
                    Length::Size(len) => {
                        let len = len as usize;
                        if len > data.len().saturating_sub(pos) {
                            return Err(AmfError::Eof {
                                needed: len,
                                available: data.len().saturating_sub(pos),
                            });
                        }
                        let text = std::str::from_utf8(&data[pos..pos + len])
                            .map_err(|_| AmfError::InvalidUtf8)?
                            .to_string();
                        Ok((g.push(AmfKind::Xml { text, is_string }), pos + len))
                    }
                    // XML is never referenced on the wire; an even length is
                    // malformed input.
                    Length::Reference(idx) => {
                        Err(AmfError::StringReferenceOutOfRange { index: idx })
                    }
                }
            }
            marker3::DATE => {
                let (len, pos) = read_length(data, pos)?;
                match len {
                    Length::Reference(idx) => self.object_ref3(idx).map(|id| (id, pos)),
                    Length::Size(_) => {
                        let (time, pos) = read_f64(data, pos)?;
                        let id = g.push(AmfKind::Date { time, timezone: None });
                        self.objects.push(id);
                        Ok((id, pos))
                    }
                }
            }
            marker3::ARRAY => self.single_element3_array(g, data, pos, depth),
            marker3::OBJECT => self.single_element3_object(g, data, pos, depth),
            marker3::BYTE_ARRAY => {
                let (len, pos) = read_length(data, pos)?;
                match len {
                    Length::Reference(idx) => self.object_ref3(idx).map(|id| (id, pos)),
                    Length::Size(len) => {
                        let len = len as usize;
                        if len > data.len().saturating_sub(pos) {
                            return Err(AmfError::Eof {
                                needed: len,
                                available: data.len().saturating_sub(pos),
                            });
                        }
                        let bytes = data[pos..pos + len].to_vec();
                        let id = g.push(AmfKind::ByteArray(bytes));
                        self.objects.push(id);
                        Ok((id, pos + len))
                    }
                }
            }
            marker3::VECTOR_INT | marker3::VECTOR_UINT | marker3::VECTOR_DOUBLE => {
                self.single_element3_vector(g, data, pos, marker, depth)
            }
            marker3::VECTOR_OBJECT => {
                let (len, pos) = read_length(data, pos)?;
                match len {
                    Length::Reference(idx) => self.object_ref3(idx).map(|id| (id, pos)),
                    Length::Size(count) => {
                        let count = count as usize;
                        // OOM guard: fixed byte + type name + elements.
                        if count > data.len().saturating_sub(pos) {
                            return Err(AmfError::TooLarge {
                                count: count as u64,
                                available: data.len().saturating_sub(pos),
                            });
                        }
                        let id = g.push(AmfKind::VectorObject {
                            type_name: String::new(),
                            fixed: false,
                        });
                        self.objects.push(id);
                        let (fixed, pos) = read_u8(data, pos)?;
                        let (type_name, pos) = self.string3(data, pos)?;
                        if let Some(node) = g.nodes.get_mut(id as usize) {
                            node.kind = AmfKind::VectorObject { type_name, fixed: fixed == 1 };
                        }
                        let mut pos = pos;
                        for _ in 0..count {
                            let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
                            g.add_item(id, child);
                            pos += consumed;
                        }
                        Ok((id, pos))
                    }
                }
            }
            marker3::DICTIONARY => {
                let (len, pos) = read_length(data, pos)?;
                match len {
                    Length::Reference(idx) => self.object_ref3(idx).map(|id| (id, pos)),
                    Length::Size(pairs) => {
                        let pairs = pairs as usize;
                        // OOM guard: weak byte + at least one byte per entry
                        // of the 2*pairs elements.
                        if pairs * 2 > data.len().saturating_sub(pos) {
                            return Err(AmfError::TooLarge {
                                count: (pairs * 2) as u64,
                                available: data.len().saturating_sub(pos),
                            });
                        }
                        let id = g.push(AmfKind::Dictionary { weak_keys: false });
                        self.objects.push(id);
                        let (weak, pos) = read_u8(data, pos)?;
                        if let Some(node) = g.nodes.get_mut(id as usize) {
                            node.kind = AmfKind::Dictionary { weak_keys: weak == 1 };
                        }
                        let mut pos = pos;
                        for _ in 0..pairs * 2 {
                            let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
                            g.add_item(id, child);
                            pos += consumed;
                        }
                        Ok((id, pos))
                    }
                }
            }
            _ => Err(AmfError::UnsupportedType(marker)),
        }
    }

    /// AMF3 Array: first key empty => strict (dense values only); otherwise
    /// assoc pairs until the empty key, then the dense values.  The decoded
    /// `length` quirk (assoc count, mirroring the reference implementation)
    /// is preserved for ECMA-shaped arrays.
    fn single_element3_array(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        pos: usize,
        depth: usize,
    ) -> Result<(NodeId, usize), AmfError> {
        let (len, pos) = read_length(data, pos)?;
        let count = match len {
            Length::Reference(idx) => return self.object_ref3(idx).map(|id| (id, pos)),
            Length::Size(count) => count as usize,
        };
        // OOM guard: dense part needs at least one byte per value.
        if count > data.len().saturating_sub(pos) {
            return Err(AmfError::TooLarge {
                count: count as u64,
                available: data.len().saturating_sub(pos),
            });
        }
        let id = g.push(AmfKind::Array { length: None });
        self.objects.push(id);

        let (first_key, pos) = self.byte_stream(data, pos)?;
        if first_key.is_empty() {
            // Strict array: `count` dense values.
            let mut pos = pos;
            for _ in 0..count {
                let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
                g.add_item(id, child);
                pos += consumed;
            }
            return Ok((id, pos));
        }

        // ECMA array: assoc pairs first, then `count` dense values.
        let mut props: Vec<(String, NodeId)> = Vec::new();
        let mut key = first_key;
        let mut pos = pos;
        while !key.is_empty() {
            let name = String::from_utf8(std::mem::take(&mut key))
                .map_err(|_| AmfError::InvalidUtf8)?;
            let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
            props.push((name, child));
            pos += consumed;
            let (next_key, p) = self.byte_stream(data, pos)?;
            key = next_key;
            pos = p;
        }
        for _ in 0..count {
            let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
            g.add_item(id, child);
            pos += consumed;
        }
        if let Some(node) = g.nodes.get_mut(id as usize) {
            node.props = props;
            // Reference-implementation quirk: length = assoc entry count.
            node.kind = AmfKind::Array {
                length: Some(node.props.len() as u32),
            };
        }
        Ok((id, pos))
    }

    /// AMF3 Object: header (even = object reference), class definition
    /// (reference or inline), then static/dynamic/external property payload.
    fn single_element3_object(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        pos: usize,
        depth: usize,
    ) -> Result<(NodeId, usize), AmfError> {
        let (header, pos) = read_int(data, pos)?;
        if header & 0x01 == 0 {
            return self.object_ref3(header >> 1).map(|id| (id, pos));
        }
        let header = header >> 1;

        // Placeholder node; the reference slot is claimed before children are
        // parsed so nested references can point back at this object.
        let id = g.push(AmfKind::Object { class: None });
        self.objects.push(id);

        let (cd, pos) = self.class_def3(data, pos, header)?;
        if let Some(node) = g.nodes.get_mut(id as usize) {
            node.kind = AmfKind::Object {
                class: Some(cd.clone()),
            };
        }

        if cd.external {
            // Take the decoder out of the map so `self` is not borrowed while
            // the hook runs; re-home it afterwards.
            let mut taken = self.external.remove(&cd.name);
            let result = match taken.as_mut() {
                Some(dec) => dec.decode_external(&cd.name, &data[pos..]),
                None => Err(AmfError::NoExternalDecoder {
                    class_name: cd.name.clone(),
                }),
            };
            if let Some(dec) = taken {
                self.external.insert(cd.name.clone(), dec);
            }
            let (consumed, payload) = result?;
            if consumed > data.len().saturating_sub(pos) {
                return Err(AmfError::ExternalDecoderFailed {
                    class_name: cd.name.clone(),
                    message: "decoder consumed past end of input".to_string(),
                });
            }
            // Re-home the node as External with the opaque payload.
            let payload_id = g.push(AmfKind::ByteArray(payload));
            if let Some(node) = g.nodes.get_mut(id as usize) {
                node.kind = AmfKind::External {
                    class_name: cd.name.clone(),
                };
                node.items.push(payload_id);
            }
            return Ok((id, pos + consumed));
        }

        let mut props: Vec<(String, NodeId)> = Vec::new();
        let mut pos = pos;
        if cd.dynamic {
            // Static values first.
            for sp in &cd.static_properties {
                let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
                props.push((sp.clone(), child));
                pos += consumed;
            }
            // Then named dynamic properties until the empty-name terminator.
            loop {
                let (name_bytes, p) = self.byte_stream(data, pos)?;
                if name_bytes.is_empty() {
                    pos = p;
                    break;
                }
                let name = String::from_utf8(name_bytes).map_err(|_| AmfError::InvalidUtf8)?;
                // The value starts AFTER the name bytes (`p`), not at `pos`.
                let (child, consumed) = self.single_element3(g, &data[p..], depth + 1)?;
                props.push((name, child));
                pos = p + consumed;
            }
        } else {
            // Sealed, non-external: only declared statics appear on the wire.
            for sp in &cd.static_properties {
                let (child, consumed) = self.single_element3(g, &data[pos..], depth + 1)?;
                props.push((sp.clone(), child));
                pos += consumed;
            }
        }

        if let Some(node) = g.nodes.get_mut(id as usize) {
            node.props = props;
        }
        Ok((id, pos))
    }

    /// AMF3 VectorInt / VectorUInt / VectorDouble: Length (even = object
    /// reference), fixed flag, then raw big-endian elements.
    fn single_element3_vector(
        &mut self,
        g: &mut AmfGraph,
        data: &[u8],
        pos: usize,
        marker: u8,
        depth: usize,
    ) -> Result<(NodeId, usize), AmfError> {
        let _ = depth;
        let (len, pos) = read_length(data, pos)?;
        let count = match len {
            Length::Reference(idx) => return self.object_ref3(idx).map(|id| (id, pos)),
            Length::Size(count) => count as usize,
        };
        let stride: usize = if marker == marker3::VECTOR_DOUBLE {
            8
        } else {
            4
        };
        if count.saturating_mul(stride) > data.len().saturating_sub(pos) {
            return Err(AmfError::TooLarge {
                count: (count.saturating_mul(stride)) as u64,
                available: data.len().saturating_sub(pos),
            });
        }
        let (fixed, pos) = read_u8(data, pos)?;
        let fixed = fixed == 1;
        let mut pos = pos;
        match marker {
            marker3::VECTOR_INT => {
                let mut values = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let (v, p) = read_i32(data, pos)?;
                    values.push(v);
                    pos = p;
                }
                let id = g.push(AmfKind::VectorInt { values, fixed });
                self.objects.push(id);
                Ok((id, pos))
            }
            marker3::VECTOR_UINT => {
                let mut values = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let (v, p) = read_u32(data, pos)?;
                    values.push(v);
                    pos = p;
                }
                let id = g.push(AmfKind::VectorUInt { values, fixed });
                self.objects.push(id);
                Ok((id, pos))
            }
            _ => {
                let mut values = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    let (v, p) = read_f64(data, pos)?;
                    values.push(v);
                    pos = p;
                }
                let id = g.push(AmfKind::VectorDouble { values, fixed });
                self.objects.push(id);
                Ok((id, pos))
            }
        }
    }
}// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

