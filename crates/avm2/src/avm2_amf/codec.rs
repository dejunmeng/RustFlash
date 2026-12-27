/// A value decoded from / encodable to AMF.
#[derive(Clone, Debug, PartialEq)]
pub enum AmfValue {
    Undefined,
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    LongString(String),
    Date(f64),
    /// ActionScript `XML` value (AMF3 marker 0x0B, AMF0 XMLDocument).
    Xml(String),
    /// Legacy AMF3 XMLDocument value (AMF3 marker 0x07).
    XmlDocument(String),
    /// Dense array without associative entries.
    Array(Vec<AmfValue>),
    /// Array with a dense portion plus associative / sparse entries.
    AssocArray {
        dense: Vec<AmfValue>,
        assoc: Vec<(String, AmfValue)>,
    },
    Object {
        class_name: Option<String>,
        dynamic: Vec<(String, AmfValue)>,
        sealed: Vec<(String, AmfValue)>,
    },
    ByteArray(Vec<u8>),
    VectorInt(Vec<i32>),
    VectorUint(Vec<u32>),
    VectorDouble(Vec<f64>),
    VectorObject {
        class_name: Option<String>,
        fixed: bool,
        items: Vec<AmfValue>,
    },
    Dictionary {
        weak_keys: bool,
        entries: Vec<(AmfValue, AmfValue)>,
    },
    Unsupported(String),
}

impl AmfValue {
    /// Construct the codec's function placeholder. Functions serialize as
    /// `undefined` at the top level and are omitted from dynamic/array
    /// properties during recursive serialization.
    pub fn function() -> Self {
        AmfValue::Unsupported("function".to_string())
    }
}

/// Primitive vector with an explicit fixed-length flag. This supplementary
/// API avoids changing the long-standing `AmfValue::Vector*` variants.
#[derive(Clone, Debug, PartialEq)]
pub enum AmfVector {
    Int { items: Vec<i32>, fixed: bool },
    UInt { items: Vec<u32>, fixed: bool },
    Double { items: Vec<f64>, fixed: bool },
}

fn is_function_value(value: &AmfValue) -> bool {
    matches!(value, AmfValue::Unsupported(reason) if reason == "function")
}

// ---------------------------------------------------------------------------
// Common helpers
// ---------------------------------------------------------------------------

fn read_u8(data: &[u8], pos: &mut usize) -> Result<u8, String> {
    let b = *data
        .get(*pos)
        .ok_or_else(|| "unexpected end of AMF data".to_string())?;
    *pos += 1;
    Ok(b)
}

fn read_u16(data: &[u8], pos: &mut usize) -> Result<u16, String> {
    if *pos + 2 > data.len() {
        return Err("unexpected end of AMF data".to_string());
    }
    let v = u16::from_be_bytes([data[*pos], data[*pos + 1]]);
    *pos += 2;
    Ok(v)
}

fn read_u32(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    if *pos + 4 > data.len() {
        return Err("unexpected end of AMF data".to_string());
    }
    let v = u32::from_be_bytes([
        data[*pos],
        data[*pos + 1],
        data[*pos + 2],
        data[*pos + 3],
    ]);
    *pos += 4;
    Ok(v)
}

fn read_f64(data: &[u8], pos: &mut usize) -> Result<f64, String> {
    if *pos + 8 > data.len() {
        return Err("unexpected end of AMF data".to_string());
    }
    let mut b = [0u8; 8];
    b.copy_from_slice(&data[*pos..*pos + 8]);
    *pos += 8;
    Ok(f64::from_be_bytes(b))
}

fn read_bytes<'a>(data: &'a [u8], pos: &mut usize, len: usize) -> Result<&'a [u8], String> {
    if len > data.len().saturating_sub(*pos) {
        return Err("unexpected end of AMF data".to_string());
    }
    let s = &data[*pos..*pos + len];
    *pos += len;
    Ok(s)
}

fn read_utf8(data: &[u8], pos: &mut usize, len: usize) -> Result<String, String> {
    let bytes = read_bytes(data, pos, len)?;
    String::from_utf8(bytes.to_vec()).map_err(|_| "invalid UTF-8 in AMF string".to_string())
}

fn read_u29(data: &[u8], pos: &mut usize) -> Result<u32, String> {
    let mut byte = read_u8(data, pos)?;
    let mut value = (byte & 0x7f) as u32;
    if byte & 0x80 == 0 {
        return Ok(value);
    }
    for _ in 0..2 {
        byte = read_u8(data, pos)?;
        value = (value << 7) | (byte & 0x7f) as u32;
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    byte = read_u8(data, pos)?;
    value = (value << 8) | byte as u32;
    Ok(value)
}

fn u29_to_signed(value: u32) -> i32 {
    let value = value & 0x1fff_ffff;
    if value & 0x1000_0000 != 0 {
        (value as i32) - 0x2000_0000
    } else {
        value as i32
    }
}

fn write_u29(out: &mut Vec<u8>, value: u32) {
    let n = value & 0x1fff_ffff;
    if n < 0x80 {
        out.push(n as u8);
    } else if n < 0x4000 {
        out.push(((n >> 7) | 0x80) as u8);
        out.push((n & 0x7f) as u8);
    } else if n < 0x20_0000 {
        out.push(((n >> 14) | 0x80) as u8);
        out.push((((n >> 7) & 0x7f) | 0x80) as u8);
        out.push((n & 0x7f) as u8);
    } else {
        out.push(((n >> 22) | 0x80) as u8);
        out.push((((n >> 15) & 0x7f) | 0x80) as u8);
        out.push((((n >> 8) & 0x7f) | 0x80) as u8);
        out.push((n & 0xff) as u8);
    }
}

fn write_signed_u29(out: &mut Vec<u8>, value: i32) {
    let n = if value < 0 {
        (value as i64 + 0x2000_0000) as u32
    } else {
        value as u32
    };
    write_u29(out, n);
}

fn write_f64(out: &mut Vec<u8>, value: f64) {
    out.extend_from_slice(&value.to_be_bytes());
}

fn write_amf0_key(out: &mut Vec<u8>, key: &str) {
    let bytes = key.as_bytes();
    let len = bytes.len().min(u16::MAX as usize);
    out.extend_from_slice(&(len as u16).to_be_bytes());
    out.extend_from_slice(&bytes[..len]);
}

fn write_amf0_object_end(out: &mut Vec<u8>) {
    out.extend_from_slice(&[0, 0, 9]);
}

fn parse_array_index(s: &str) -> Option<usize> {
    if s.is_empty() {
        return None;
    }
    if s.len() > 1 && s.starts_with('0') {
        return None;
    }
    if !s.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    let v: u64 = s.parse().ok()?;
    // AS3 arrays reserve 0xFFFFFFFF as the maximum allowed index.
    if v <= 0xFFFF_FFFE {
        Some(v as usize)
    } else {
        None
    }
}

fn sparse_array_items(
    dense: &[AmfValue],
    assoc: &[(String, AmfValue)],
) -> (Vec<AmfValue>, Vec<(String, AmfValue)>) {
    let mut dense_out = Vec::new();
    let mut assoc_out = Vec::new();
    let mut skipped = false;
    for (index, item) in dense.iter().enumerate() {
        if is_function_value(item) {
            skipped = true;
            continue;
        }
        if !skipped && index == dense_out.len() {
            dense_out.push(item.clone());
        } else {
            assoc_out.push((index.to_string(), item.clone()));
        }
    }
    for (key, item) in assoc {
        if !is_function_value(item) {
            assoc_out.push((key.clone(), item.clone()));
        }
    }
    (dense_out, assoc_out)
}

fn amf0_array_length(dense: &[AmfValue], assoc: &[(String, AmfValue)]) -> usize {
    let mut length = dense.len();
    for (key, _) in assoc {
        if let Some(index) = parse_array_index(key) {
            length = length.max(index.saturating_add(1));
        }
    }
    length
}

fn entries_into_array(entries: Vec<(String, AmfValue)>) -> AmfValue {
    let mut dense: Vec<AmfValue> = Vec::new();
    let mut assoc: Vec<(String, AmfValue)> = Vec::new();
    for (key, value) in entries {
        if let Some(index) = parse_array_index(&key) {
            if index >= dense.len() {
                dense.resize(index + 1, AmfValue::Undefined);
            }
            dense[index] = value;
        } else {
            assoc.push((key, value));
        }
    }
    if assoc.is_empty() {
        AmfValue::Array(dense)
    } else {
        AmfValue::AssocArray { dense, assoc }
    }
}

// ---------------------------------------------------------------------------
// AMF3
// ---------------------------------------------------------------------------

const AMF3_UNDEFINED: u8 = 0x00;
const AMF3_NULL: u8 = 0x01;
const AMF3_FALSE: u8 = 0x02;
const AMF3_TRUE: u8 = 0x03;
const AMF3_INTEGER: u8 = 0x04;
const AMF3_DOUBLE: u8 = 0x05;
const AMF3_STRING: u8 = 0x06;
const AMF3_XML_DOCUMENT: u8 = 0x07;
const AMF3_DATE: u8 = 0x08;
const AMF3_ARRAY: u8 = 0x09;
const AMF3_OBJECT: u8 = 0x0a;
const AMF3_XML: u8 = 0x0b;
const AMF3_BYTE_ARRAY: u8 = 0x0c;
const AMF3_VECTOR_INT: u8 = 0x0d;
const AMF3_VECTOR_UINT: u8 = 0x0e;
const AMF3_VECTOR_DOUBLE: u8 = 0x0f;
const AMF3_VECTOR_OBJECT: u8 = 0x10;
const AMF3_DICTIONARY: u8 = 0x11;

#[derive(Clone, Debug, PartialEq)]
struct Traits {
    class_name: Option<String>,
    dynamic: bool,
    sealed: Vec<String>,
    external: bool,
}

struct Enc3 {
    out: Vec<u8>,
    strings: Vec<String>,
    traits: Vec<Traits>,
}

impl Enc3 {
    fn new() -> Self {
        Enc3 {
            out: Vec::new(),
            strings: Vec::new(),
            traits: Vec::new(),
        }
    }

    fn write_string_ref(&mut self, s: &str) {
        if s.is_empty() {
            // Empty strings are always inline and never enter the string table.
            write_u29(&mut self.out, 1);
            return;
        }
        if let Some(index) = self.strings.iter().position(|x| x == s) {
            write_u29(&mut self.out, (index as u32) << 1);
        } else {
            write_u29(&mut self.out, ((s.len() as u32) << 1) | 1);
            self.out.extend_from_slice(s.as_bytes());
            self.strings.push(s.to_string());
        }
    }

    fn write_number(&mut self, n: f64) {
        if n.is_finite() && n.fract() == 0.0 && (-268_435_456.0..=268_435_455.0).contains(&n) {
            self.out.push(AMF3_INTEGER);
            write_signed_u29(&mut self.out, n as i32);
        } else {
            self.out.push(AMF3_DOUBLE);
            write_f64(&mut self.out, n);
        }
    }

    fn write_value(&mut self, value: &AmfValue) {
        match value {
            AmfValue::Undefined => self.out.push(AMF3_UNDEFINED),
            AmfValue::Null => self.out.push(AMF3_NULL),
            AmfValue::Bool(false) => self.out.push(AMF3_FALSE),
            AmfValue::Bool(true) => self.out.push(AMF3_TRUE),
            AmfValue::Number(n) => self.write_number(*n),
            AmfValue::String(s) | AmfValue::LongString(s) => {
                self.out.push(AMF3_STRING);
                self.write_string_ref(s);
            }
            AmfValue::Date(ms) => {
                self.out.push(AMF3_DATE);
                // Inline object, zero-length payload header ("size 0").
                write_u29(&mut self.out, 1);
                write_f64(&mut self.out, *ms);
            }
            AmfValue::Xml(s) => self.write_xml(AMF3_XML, s),
            AmfValue::XmlDocument(s) => self.write_xml(AMF3_XML_DOCUMENT, s),
            AmfValue::Array(items) => {
                let (dense, assoc) = sparse_array_items(items, &[]);
                self.write_array(&dense, &assoc);
            }
            AmfValue::AssocArray { dense, assoc } => {
                let (dense, assoc) = sparse_array_items(dense, assoc);
                self.write_array(&dense, &assoc);
            }
            AmfValue::Object {
                class_name,
                dynamic,
                sealed,
            } => {
                let name = class_name.as_deref().unwrap_or("");
                // `Some("")` is the compatibility marker for an explicitly
                // sealed anonymous class. `None` remains the ordinary dynamic
                // anonymous-object representation used by existing callers.
                let explicitly_sealed = class_name.as_deref() == Some("");
                let is_dynamic = !explicitly_sealed
                    && (!dynamic.is_empty() || (sealed.is_empty() && name.is_empty()));
                let def = Traits {
                    class_name: if name.is_empty() {
                        None
                    } else {
                        Some(name.to_string())
                    },
                    dynamic: is_dynamic,
                    sealed: sealed.iter().map(|(n, _)| n.clone()).collect(),
                    external: false,
                };
                self.out.push(AMF3_OBJECT);
                if let Some(index) = self.traits.iter().position(|t| *t == def) {
                    write_u29(&mut self.out, ((index as u32) << 2) | 1);
                } else {
                    let word = ((def.sealed.len() as u32) << 4)
                        | (if is_dynamic { 0x08 } else { 0 })
                        | 0x03;
                    write_u29(&mut self.out, word);
                    self.write_string_ref(name);
                    for member in &def.sealed {
                        self.write_string_ref(member);
                    }
                    self.traits.push(def);
                }
                for (_, value) in sealed {
                    self.write_value(value);
                }
                if is_dynamic {
                    for (key, value) in dynamic {
                        if is_function_value(value) {
                            continue;
                        }
                        self.write_string_ref(key);
                        self.write_value(value);
                    }
                    self.write_string_ref("");
                }
            }
            AmfValue::ByteArray(bytes) => {
                self.out.push(AMF3_BYTE_ARRAY);
                write_u29(&mut self.out, ((bytes.len() as u32) << 1) | 1);
                self.out.extend_from_slice(bytes);
            }
            AmfValue::VectorInt(items) => self.write_int_vector(items, false),
            AmfValue::VectorUint(items) => self.write_uint_vector(items, false),
            AmfValue::VectorDouble(items) => self.write_double_vector(items, false),
            AmfValue::VectorObject {
                class_name,
                fixed,
                items,
            } => {
                self.out.push(AMF3_VECTOR_OBJECT);
                write_u29(&mut self.out, ((items.len() as u32) << 1) | 1);
                self.out.push(u8::from(*fixed));
                self.write_string_ref(class_name.as_deref().unwrap_or(""));
                for item in items {
                    self.write_value(item);
                }
            }
            AmfValue::Dictionary {
                weak_keys,
                entries,
            } => {
                self.out.push(AMF3_DICTIONARY);
                // The inline header carries the number of key/value pairs.
                write_u29(&mut self.out, ((entries.len() as u32) << 1) | 1);
                self.out.push(u8::from(*weak_keys));
                for (key, value) in entries {
                    self.write_value(key);
                    self.write_value(value);
                }
            }
            AmfValue::Unsupported(_) => self.out.push(AMF3_UNDEFINED),
        }
    }

    fn write_int_vector(&mut self, items: &[i32], fixed: bool) {
        self.out.push(AMF3_VECTOR_INT);
        write_u29(&mut self.out, ((items.len() as u32) << 1) | 1);
        self.out.push(u8::from(fixed));
        for item in items {
            self.out.extend_from_slice(&item.to_be_bytes());
        }
    }

    fn write_uint_vector(&mut self, items: &[u32], fixed: bool) {
        self.out.push(AMF3_VECTOR_UINT);
        write_u29(&mut self.out, ((items.len() as u32) << 1) | 1);
        self.out.push(u8::from(fixed));
        for item in items {
            self.out.extend_from_slice(&item.to_be_bytes());
        }
    }

    fn write_double_vector(&mut self, items: &[f64], fixed: bool) {
        self.out.push(AMF3_VECTOR_DOUBLE);
        write_u29(&mut self.out, ((items.len() as u32) << 1) | 1);
        self.out.push(u8::from(fixed));
        for item in items {
            write_f64(&mut self.out, *item);
        }
    }

    fn write_array(&mut self, dense: &[AmfValue], assoc: &[(String, AmfValue)]) {
        self.out.push(AMF3_ARRAY);
        write_u29(&mut self.out, ((dense.len() as u32) << 1) | 1);
        for (key, value) in assoc {
            self.write_string_ref(key);
            self.write_value(value);
        }
        self.write_string_ref("");
        for item in dense {
            self.write_value(item);
        }
    }

    fn write_xml(&mut self, marker: u8, s: &str) {
        self.out.push(marker);
        write_u29(&mut self.out, ((s.len() as u32) << 1) | 1);
        self.out.extend_from_slice(s.as_bytes());
    }
}

/// Encode a single value as AMF3.
pub fn encode_amf3(value: &AmfValue) -> Vec<u8> {
    let mut enc = Enc3::new();
    enc.write_value(value);
    enc.out
}

/// Encode a primitive vector with an explicit fixed-length flag.
pub fn encode_amf3_vector(vector: &AmfVector) -> Vec<u8> {
    let mut enc = Enc3::new();
    match vector {
        AmfVector::Int { items, fixed } => enc.write_int_vector(items, *fixed),
        AmfVector::UInt { items, fixed } => enc.write_uint_vector(items, *fixed),
        AmfVector::Double { items, fixed } => enc.write_double_vector(items, *fixed),
    }
    enc.out
}

struct Dec3<'a> {
    data: &'a [u8],
    pos: usize,
    strings: Vec<String>,
    traits: Vec<Traits>,
    objects: Vec<AmfValue>,
    last_vector_fixed: Option<bool>,
}

impl<'a> Dec3<'a> {
    fn new(data: &'a [u8]) -> Self {
        Dec3 {
            data,
            pos: 0,
            strings: Vec::new(),
            traits: Vec::new(),
            objects: Vec::new(),
            last_vector_fixed: None,
        }
    }

    fn read_string(&mut self) -> Result<String, String> {
        let header = read_u29(self.data, &mut self.pos)?;
        if header & 1 == 0 {
            let index = (header >> 1) as usize;
            self.strings
                .get(index)
                .cloned()
                .ok_or_else(|| format!("invalid AMF3 string reference {index}"))
        } else {
            let len = (header >> 1) as usize;
            let s = read_utf8(self.data, &mut self.pos, len)?;
            if len > 0 {
                self.strings.push(s.clone());
            }
            Ok(s)
        }
    }

    fn object_ref(&self, index: usize) -> Result<AmfValue, String> {
        self.objects
            .get(index)
            .cloned()
            .ok_or_else(|| format!("invalid AMF3 object reference {index}"))
    }


    fn decode(&mut self) -> Result<AmfValue, String> {
        let marker = read_u8(self.data, &mut self.pos)?;
        match marker {
            AMF3_UNDEFINED => Ok(AmfValue::Undefined),
            AMF3_NULL => Ok(AmfValue::Null),
            AMF3_FALSE => Ok(AmfValue::Bool(false)),
            AMF3_TRUE => Ok(AmfValue::Bool(true)),
            AMF3_INTEGER => {
                let v = read_u29(self.data, &mut self.pos)?;
                Ok(AmfValue::Number(u29_to_signed(v) as f64))
            }
            AMF3_DOUBLE => Ok(AmfValue::Number(read_f64(self.data, &mut self.pos)?)),
            AMF3_STRING => Ok(AmfValue::String(self.read_string()?)),
            AMF3_XML | AMF3_XML_DOCUMENT => self.decode_xml(marker),
            AMF3_DATE => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let ms = read_f64(self.data, &mut self.pos)?;
                let result = AmfValue::Date(ms);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF3_ARRAY => self.decode_array(),
            AMF3_OBJECT => self.decode_object(),
            AMF3_BYTE_ARRAY => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let len = (header >> 1) as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let bytes = read_bytes(self.data, &mut self.pos, len)?.to_vec();
                let result = AmfValue::ByteArray(bytes);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF3_VECTOR_INT => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let len = (header >> 1) as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let fixed = read_u8(self.data, &mut self.pos)? != 0;
                self.last_vector_fixed = Some(fixed);
                if len > self.data.len().saturating_sub(self.pos) / 4 {
                    return Err("AMF3 vector too large".to_string());
                }
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    items.push(read_u32(self.data, &mut self.pos)? as i32);
                }
                let result = AmfValue::VectorInt(items);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF3_VECTOR_UINT => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let len = (header >> 1) as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let fixed = read_u8(self.data, &mut self.pos)? != 0;
                self.last_vector_fixed = Some(fixed);
                if len > self.data.len().saturating_sub(self.pos) / 4 {
                    return Err("AMF3 vector too large".to_string());
                }
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    items.push(read_u32(self.data, &mut self.pos)?);
                }
                let result = AmfValue::VectorUint(items);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF3_VECTOR_DOUBLE => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let len = (header >> 1) as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let fixed = read_u8(self.data, &mut self.pos)? != 0;
                self.last_vector_fixed = Some(fixed);
                if len > self.data.len().saturating_sub(self.pos) / 8 {
                    return Err("AMF3 vector too large".to_string());
                }
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    items.push(read_f64(self.data, &mut self.pos)?);
                }
                let result = AmfValue::VectorDouble(items);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF3_VECTOR_OBJECT => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let len = (header >> 1) as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let fixed = read_u8(self.data, &mut self.pos)? != 0;
                let type_name = self.read_string()?;
                if len > self.data.len() {
                    return Err("AMF3 vector too large".to_string());
                }
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    let item = self.decode()?;
                    // Flash converts Undefined vector elements to Null when
                    // materializing a Vector.<Object>.
                    items.push(if matches!(item, AmfValue::Undefined) {
                        AmfValue::Null
                    } else {
                        item
                    });
                }
                let result = AmfValue::VectorObject {
                    class_name: if type_name.is_empty() {
                        None
                    } else {
                        Some(type_name)
                    },
                    fixed,
                    items,
                };
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF3_DICTIONARY => {
                let header = read_u29(self.data, &mut self.pos)?;
                if header & 1 == 0 {
                    return self.object_ref((header >> 1) as usize);
                }
                let count = (header >> 1) as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Null);
                let weak_keys = read_u8(self.data, &mut self.pos)? != 0;
                if count > self.data.len() {
                    return Err("AMF3 dictionary too large".to_string());
                }
                let mut entries = Vec::with_capacity(count);
                for _ in 0..count {
                    let key = self.decode()?;
                    let value = self.decode()?;
                    entries.push((key, value));
                }
                let result = AmfValue::Dictionary { weak_keys, entries };
                self.objects[idx] = result.clone();
                Ok(result)
            }
            other => Err(format!("unsupported AMF3 marker 0x{other:02x}")),
        }
    }

    fn decode_xml(&mut self, marker: u8) -> Result<AmfValue, String> {
        let header = read_u29(self.data, &mut self.pos)?;
        if header & 1 == 0 {
            return self.object_ref((header >> 1) as usize);
        }
        let len = (header >> 1) as usize;
        let idx = self.objects.len();
        self.objects.push(AmfValue::Null);
        let text = read_utf8(self.data, &mut self.pos, len)?;
        let result = if marker == AMF3_XML_DOCUMENT {
            AmfValue::XmlDocument(text)
        } else {
            AmfValue::Xml(text)
        };
        self.objects[idx] = result.clone();
        Ok(result)
    }

    fn decode_array(&mut self) -> Result<AmfValue, String> {
        let header = read_u29(self.data, &mut self.pos)?;
        if header & 1 == 0 {
            return self.object_ref((header >> 1) as usize);
        }
        let dense_len = (header >> 1) as usize;
        let idx = self.objects.len();
        self.objects.push(AmfValue::Null);

        let mut assoc = Vec::new();
        loop {
            let key = self.read_string()?;
            if key.is_empty() {
                break;
            }
            let value = self.decode()?;
            assoc.push((key, value));
        }
        if dense_len > self.data.len() {
            return Err("AMF3 array too large".to_string());
        }
        let mut dense = Vec::with_capacity(dense_len);
        for _ in 0..dense_len {
            dense.push(self.decode()?);
        }

        let mut leftover = Vec::new();
        for (k, v) in assoc {
            if let Some(index) = parse_array_index(&k) {
                if index >= dense.len() {
                    dense.resize(index + 1, AmfValue::Undefined);
                }
                dense[index] = v;
            } else {
                leftover.push((k, v));
            }
        }

        let result = if leftover.is_empty() {
            AmfValue::Array(dense)
        } else {
            AmfValue::AssocArray {
                dense,
                assoc: leftover,
            }
        };
        self.objects[idx] = result.clone();
        Ok(result)
    }

    fn decode_object(&mut self) -> Result<AmfValue, String> {
        let header = read_u29(self.data, &mut self.pos)?;
        if header & 1 == 0 {
            return self.object_ref((header >> 1) as usize);
        }
        let def = if header & 2 == 0 {
            let index = (header >> 2) as usize;
            self.traits
                .get(index)
                .cloned()
                .ok_or_else(|| format!("invalid AMF3 traits reference {index}"))?
        } else {
            let external = header & 0x04 != 0;
            let dynamic = header & 0x08 != 0;
            let sealed_count = (header >> 4) as usize;
            let class_name = self.read_string()?;
            let mut sealed = Vec::with_capacity(sealed_count);
            for _ in 0..sealed_count {
                sealed.push(self.read_string()?);
            }
            let def = Traits {
                class_name: if class_name.is_empty() {
                    None
                } else {
                    Some(class_name)
                },
                dynamic,
                sealed,
                external,
            };
            self.traits.push(def.clone());
            def
        };
        if def.external {
            return Err("externalizable AMF3 objects are not supported".to_string());
        }
        let idx = self.objects.len();
        self.objects.push(AmfValue::Null);

        let mut sealed_pairs = Vec::with_capacity(def.sealed.len());
        for name in &def.sealed {
            let value = self.decode()?;
            sealed_pairs.push((name.clone(), value));
        }
        let mut dynamic_pairs = Vec::new();
        if def.dynamic {
            loop {
                let key = self.read_string()?;
                if key.is_empty() {
                    break;
                }
                let value = self.decode()?;
                dynamic_pairs.push((key, value));
            }
        }
        let result_class_name = if def.class_name.as_deref().is_some_and(|name| !name.is_empty()) {
            def.class_name.clone()
        } else if !def.dynamic && def.sealed.is_empty() {
            // Preserve an explicitly sealed anonymous class without adding a
            // new public enum variant. The encoder recognizes Some("") as the
            // sealed marker; dynamic anonymous objects continue to use None.
            Some(String::new())
        } else {
            None
        };
        let result = AmfValue::Object {
            class_name: result_class_name,
            dynamic: dynamic_pairs,
            sealed: sealed_pairs,
        };
        self.objects[idx] = result.clone();
        Ok(result)
    }
}

/// Decode one AMF3 value from `data`, returning `(value, bytes_consumed)`.
pub fn decode_amf3(data: &[u8]) -> Result<(AmfValue, usize), String> {
    let mut dec = Dec3::new(data);
    let value = dec.decode()?;
    Ok((value, dec.pos))
}

/// Decode a primitive vector while retaining its fixed-length flag.
pub fn decode_amf3_vector(data: &[u8]) -> Result<(AmfVector, usize), String> {
    let mut dec = Dec3::new(data);
    let value = dec.decode()?;
    let fixed = dec
        .last_vector_fixed
        .ok_or_else(|| "AMF3 value is not a primitive vector".to_string())?;
    let vector = match value {
        AmfValue::VectorInt(items) => AmfVector::Int { items, fixed },
        AmfValue::VectorUint(items) => AmfVector::UInt { items, fixed },
        AmfValue::VectorDouble(items) => AmfVector::Double { items, fixed },
        _ => return Err("AMF3 value is not a primitive vector".to_string()),
    };
    Ok((vector, dec.pos))
}

// ---------------------------------------------------------------------------
// AMF0
// ---------------------------------------------------------------------------

const AMF0_NUMBER: u8 = 0x00;
const AMF0_BOOLEAN: u8 = 0x01;
const AMF0_STRING: u8 = 0x02;
const AMF0_OBJECT: u8 = 0x03;
const AMF0_NULL: u8 = 0x05;
const AMF0_UNDEFINED: u8 = 0x06;
const AMF0_REFERENCE: u8 = 0x07;
const AMF0_ECMA_ARRAY: u8 = 0x08;
const AMF0_OBJECT_END: u8 = 0x09;
const AMF0_STRICT_ARRAY: u8 = 0x0a;
const AMF0_DATE: u8 = 0x0b;
const AMF0_LONG_STRING: u8 = 0x0c;
const AMF0_UNSUPPORTED: u8 = 0x0d;
const AMF0_XML_DOCUMENT: u8 = 0x0f;
const AMF0_TYPED_OBJECT: u8 = 0x10;
const AMF0_AMF3: u8 = 0x11;

struct Enc0 {
    out: Vec<u8>,
    /// AMF0's reference table contains arrays, objects, dates, and XML
    /// documents. `AmfValue` is an owned tree rather than an identity graph,
    /// so equal values are used as a conservative content-based fallback.
    references: Vec<AmfValue>,
}

impl Enc0 {
    fn write_key_value(&mut self, key: &str, value: &AmfValue) {
        write_amf0_key(&mut self.out, key);
        self.write_value(value);
    }

    fn write_value(&mut self, value: &AmfValue) {
        if Self::is_referenceable(value) {
            if let Some(index) = self.references.iter().position(|old| old == value) {
                if index <= u16::MAX as usize {
                    self.out.push(AMF0_REFERENCE);
                    self.out.extend_from_slice(&(index as u16).to_be_bytes());
                    return;
                }
            }
            if self.references.len() <= u16::MAX as usize {
                self.references.push(value.clone());
            }
        }
        self.write_value_inner(value);
    }

    fn is_referenceable(value: &AmfValue) -> bool {
        matches!(
            value,
            AmfValue::Array(_)
                | AmfValue::AssocArray { .. }
                | AmfValue::Object { .. }
                | AmfValue::Date(_)
                | AmfValue::Xml(_)
                | AmfValue::XmlDocument(_)
        )
    }

    fn write_value_inner(&mut self, value: &AmfValue) {
        match value {
            AmfValue::Undefined => self.out.push(AMF0_UNDEFINED),
            AmfValue::Null => self.out.push(AMF0_NULL),
            AmfValue::Bool(b) => {
                self.out.push(AMF0_BOOLEAN);
                self.out.push(u8::from(*b));
            }
            AmfValue::Number(n) => {
                self.out.push(AMF0_NUMBER);
                write_f64(&mut self.out, *n);
            }
            AmfValue::String(s) => {
                let bytes = s.as_bytes();
                if bytes.len() > u16::MAX as usize {
                    self.out.push(AMF0_LONG_STRING);
                    self.out
                        .extend_from_slice(&(bytes.len() as u32).to_be_bytes());
                } else {
                    self.out.push(AMF0_STRING);
                    self.out
                        .extend_from_slice(&(bytes.len() as u16).to_be_bytes());
                }
                self.out.extend_from_slice(bytes);
            }
            AmfValue::LongString(s) => {
                self.out.push(AMF0_LONG_STRING);
                self.out
                    .extend_from_slice(&(s.len() as u32).to_be_bytes());
                self.out.extend_from_slice(s.as_bytes());
            }
            AmfValue::Date(ms) => {
                self.out.push(AMF0_DATE);
                write_f64(&mut self.out, *ms);
                self.out.extend_from_slice(&0u16.to_be_bytes());
            }
            AmfValue::Xml(s) | AmfValue::XmlDocument(s) => {
                self.out.push(AMF0_XML_DOCUMENT);
                self.out
                    .extend_from_slice(&(s.len() as u32).to_be_bytes());
                self.out.extend_from_slice(s.as_bytes());
            }
            AmfValue::Array(items) => {
                let (dense, assoc) = sparse_array_items(items, &[]);
                let length = amf0_array_length(&dense, &assoc);
                self.out.push(AMF0_ECMA_ARRAY);
                self.out
                    .extend_from_slice(&(length as u32).to_be_bytes());
                for (index, item) in dense.iter().enumerate() {
                    let key = index.to_string();
                    self.write_key_value(&key, item);
                }
                for (key, item) in &assoc {
                    self.write_key_value(key, item);
                }
                write_amf0_object_end(&mut self.out);
            }
            AmfValue::AssocArray { dense, assoc } => {
                let (dense, assoc) = sparse_array_items(dense, assoc);
                let length = amf0_array_length(&dense, &assoc);
                self.out.push(AMF0_ECMA_ARRAY);
                self.out
                    .extend_from_slice(&(length as u32).to_be_bytes());
                for (index, item) in dense.iter().enumerate() {
                    let key = index.to_string();
                    self.write_key_value(&key, item);
                }
                for (key, item) in &assoc {
                    self.write_key_value(key, item);
                }
                write_amf0_object_end(&mut self.out);
            }
            AmfValue::Object {
                class_name,
                dynamic,
                sealed,
            } => {
                let name = class_name.as_deref().unwrap_or("");
                if !name.is_empty() {
                    self.out.push(AMF0_TYPED_OBJECT);
                    let bytes = name.as_bytes();
                    let len = bytes.len().min(u16::MAX as usize);
                    self.out
                        .extend_from_slice(&(len as u16).to_be_bytes());
                    self.out.extend_from_slice(&bytes[..len]);
                } else {
                    self.out.push(AMF0_OBJECT);
                }
                for (key, value) in sealed {
                    self.write_key_value(key, value);
                }
                for (key, value) in dynamic {
                    if is_function_value(value) {
                        continue;
                    }
                    self.write_key_value(key, value);
                }
                write_amf0_object_end(&mut self.out);
            }
            AmfValue::Unsupported(_) if is_function_value(value) => {
                self.out.push(AMF0_UNDEFINED);
            }
            AmfValue::Unsupported(_)
            | AmfValue::ByteArray(_)
            | AmfValue::VectorInt(_)
            | AmfValue::VectorUint(_)
            | AmfValue::VectorDouble(_)
            | AmfValue::VectorObject { .. }
            | AmfValue::Dictionary { .. } => {
                self.out.push(AMF0_UNSUPPORTED);
            }
        }
    }
}

/// Encode a single value as AMF0.
pub fn encode_amf0(value: &AmfValue) -> Vec<u8> {
    let mut enc = Enc0 {
        out: Vec::new(),
        references: Vec::new(),
    };
    enc.write_value(value);
    enc.out
}

struct Dec0<'a> {
    data: &'a [u8],
    pos: usize,
    objects: Vec<AmfValue>,
}

impl<'a> Dec0<'a> {
    fn new(data: &'a [u8]) -> Self {
        Dec0 {
            data,
            pos: 0,
            objects: Vec::new(),
        }
    }

    fn read_short_string(&mut self) -> Result<String, String> {
        let len = read_u16(self.data, &mut self.pos)? as usize;
        read_utf8(self.data, &mut self.pos, len)
    }

    fn read_entries(&mut self) -> Result<Vec<(String, AmfValue)>, String> {
        let mut entries = Vec::new();
        loop {
            let len = read_u16(self.data, &mut self.pos)? as usize;
            if len == 0 {
                let marker = read_u8(self.data, &mut self.pos)?;
                if marker == AMF0_OBJECT_END {
                    break;
                }
                return Err(format!(
                    "invalid AMF0 object terminator 0x{marker:02x}"
                ));
            }
            let key = read_utf8(self.data, &mut self.pos, len)?;
            let value = self.decode()?;
            entries.push((key, value));
        }
        Ok(entries)
    }

    fn decode(&mut self) -> Result<AmfValue, String> {
        let marker = read_u8(self.data, &mut self.pos)?;
        match marker {
            AMF0_NUMBER => Ok(AmfValue::Number(read_f64(self.data, &mut self.pos)?)),
            AMF0_BOOLEAN => Ok(AmfValue::Bool(read_u8(self.data, &mut self.pos)? != 0)),
            AMF0_STRING => Ok(AmfValue::String(self.read_short_string()?)),
            AMF0_OBJECT => {
                let idx = self.objects.len();
                self.objects.push(AmfValue::Undefined);
                let entries = self.read_entries()?;
                let result = AmfValue::Object {
                    class_name: None,
                    sealed: Vec::new(),
                    dynamic: entries,
                };
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF0_NULL => Ok(AmfValue::Null),
            AMF0_UNDEFINED => Ok(AmfValue::Undefined),
            AMF0_REFERENCE => {
                let index = read_u16(self.data, &mut self.pos)? as usize;
                let value = self
                    .objects
                    .get(index)
                    .cloned()
                    .ok_or_else(|| format!("invalid AMF0 reference {index}"))?;
                if matches!(value, AmfValue::Undefined) {
                    // The target container is still being decoded. Defer the
                    // reference until the complete object table is available.
                    Ok(AmfValue::Unsupported(format!("@amf0-reference:{index}")))
                } else {
                    Ok(value)
                }
            }
            AMF0_ECMA_ARRAY => {
                let _count_hint = read_u32(self.data, &mut self.pos)?;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Undefined);
                let entries = self.read_entries()?;
                let result = entries_into_array(entries);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF0_STRICT_ARRAY => {
                let len = read_u32(self.data, &mut self.pos)? as usize;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Undefined);
                if len > self.data.len().saturating_sub(self.pos) {
                    return Err("AMF0 strict array too large".to_string());
                }
                let mut items = Vec::with_capacity(len);
                for _ in 0..len {
                    items.push(self.decode()?);
                }
                let result = AmfValue::Array(items);
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF0_DATE => {
                let ms = read_f64(self.data, &mut self.pos)?;
                let _tz = read_u16(self.data, &mut self.pos)?;
                let result = AmfValue::Date(ms);
                self.objects.push(result.clone());
                Ok(result)
            }
            AMF0_LONG_STRING => {
                let len = read_u32(self.data, &mut self.pos)? as usize;
                Ok(AmfValue::String(read_utf8(
                    self.data,
                    &mut self.pos,
                    len,
                )?))
            }
            AMF0_UNSUPPORTED => Ok(AmfValue::Unsupported("amf0-unsupported".to_string())),
            AMF0_XML_DOCUMENT => {
                let len = read_u32(self.data, &mut self.pos)? as usize;
                let text = read_utf8(self.data, &mut self.pos, len)?;
                let result = AmfValue::Xml(text);
                self.objects.push(result.clone());
                Ok(result)
            }
            AMF0_TYPED_OBJECT => {
                let name = self.read_short_string()?;
                let idx = self.objects.len();
                self.objects.push(AmfValue::Undefined);
                let entries = self.read_entries()?;
                let result = AmfValue::Object {
                    class_name: if name.is_empty() { None } else { Some(name) },
                    sealed: Vec::new(),
                    dynamic: entries,
                };
                self.objects[idx] = result.clone();
                Ok(result)
            }
            AMF0_AMF3 => {
                let (value, consumed) = decode_amf3(&self.data[self.pos..])?;
                self.pos += consumed;
                Ok(value)
            }
            other => Err(format!("unsupported AMF0 marker 0x{other:02x}")),
        }
    }
}

/// Decode one AMF0 value from `data`, returning `(value, bytes_consumed)`.
pub fn decode_amf0(data: &[u8]) -> Result<(AmfValue, usize), String> {
    let mut dec = Dec0::new(data);
    let mut value = dec.decode()?;
    let objects = dec.objects.clone();
    let mut expanding = std::collections::HashSet::new();
    resolve_amf0_references(&mut value, &objects, &mut expanding, 0);
    Ok((value, dec.pos))
}

fn resolve_amf0_references(
    value: &mut AmfValue,
    objects: &[AmfValue],
    expanding: &mut std::collections::HashSet<usize>,
    depth: usize,
) {
    if depth > 128 {
        *value = AmfValue::Undefined;
        return;
    }
    if let AmfValue::Unsupported(reason) = value {
        if let Some(index) = reason
            .strip_prefix("@amf0-reference:")
            .and_then(|index| index.parse::<usize>().ok())
        {
            let Some(target) = objects.get(index).cloned() else {
                *value = AmfValue::Undefined;
                return;
            };
            if !expanding.insert(index) {
                // Owned AMF values cannot represent a true cycle. Expand the
                // container once and degrade the cyclic tail to Undefined;
                // the AVM integration layer must retain object identity.
                *value = AmfValue::Undefined;
                return;
            }
            *value = target;
            resolve_amf0_references(value, objects, expanding, depth + 1);
            expanding.remove(&index);
            return;
        }
    }
    match value {
        AmfValue::Array(items) => {
            for item in items {
                resolve_amf0_references(item, objects, expanding, depth + 1);
            }
        }
        AmfValue::AssocArray { dense, assoc } => {
            for item in dense {
                resolve_amf0_references(item, objects, expanding, depth + 1);
            }
            for (_, item) in assoc {
                resolve_amf0_references(item, objects, expanding, depth + 1);
            }
        }
        AmfValue::Object {
            sealed, dynamic, ..
        } => {
            for (_, item) in sealed.iter_mut().chain(dynamic.iter_mut()) {
                resolve_amf0_references(item, objects, expanding, depth + 1);
            }
        }
        AmfValue::Dictionary { entries, .. } => {
            for (key, item) in entries {
                resolve_amf0_references(key, objects, expanding, depth + 1);
                resolve_amf0_references(item, objects, expanding, depth + 1);
            }
        }
        AmfValue::VectorObject { items, .. } => {
            for item in items {
                resolve_amf0_references(item, objects, expanding, depth + 1);
            }
        }
        _ => {}
    }
}

