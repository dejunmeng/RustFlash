//! Clean-room, std-only CPU model of Flash Player's Pixel Bender
//! API surface (`flash.display.Shader`, `ShaderData`, `ShaderInput`,
//! `ShaderParameter`, `ShaderJob`, `flash.filters.ShaderFilter`,
//! `flash.events.ShaderEvent`) for future AVM2 integration and
//! unit tests.
//!
//! Design notes:
//! * Bytecode validation: PBJ blobs start with `0xa5` (version
//!   `01 00 00 00`); PBK files are XML text. Anything else (or an
//!   empty blob) is Error #2004.
//! * Metadata discovery uses a *minimal* PBJ metadata parser:
//!   `0xa0` records (u16 big-endian key length, NUL-terminated
//!   key, one value tag byte) are collected, and `0xa1`/`0xa2`/
//!   `0xa3`/`0xa4` section headers begin a binding whose name is
//!   the first following `a0` record. Sections carrying
//!   `minValue`/`maxValue`/`defaultValue` become `ShaderParameter`s;
//!   sections with an image-input type byte become `ShaderInput`s.
//!   This reproduces the corpus `pixelbender_shaderdata` dump
//!   (name/namespace/version/description, `radius` default 25,
//!   `otherSrc` input with 4 channels).
//! * `ShaderJob::start` executes synchronously on the CPU: a
//!   small set of builtins keyed off the shader name (`invert`,
//!   `gray`/`grayscale`, `threshold`), otherwise an identity copy
//!   of the first input. `start_async` records the same work as
//!   an event-producing stub.
//! * Error numbers follow Ruffle's `error_messages.rs`: #2004
//!   invalid parameter, #2005 wrong parameter type, #2006 index
//!   out of bounds, #2007 parameter must be non-null.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_shader.rs`.

use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ShaderError {
    /// Error #2004: invalid parameter / invalid bytecode.
    InvalidParameter(String),
    /// Error #2005: parameter of the incorrect type.
    WrongType {
        parameter: String,
        expected: String,
    },
    /// Error #2006: index out of bounds.
    IndexOutOfBounds(String),
    /// Error #2007: parameter must be non-null.
    NullParameter(String),
}

impl fmt::Display for ShaderError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShaderError::InvalidParameter(detail) => {
                if detail.is_empty() {
                    write!(f, "Error #2004: One of the parameters is invalid.")
                } else {
                    write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
                }
            }
            ShaderError::WrongType { parameter, expected } => {
                write!(
                    f,
                    "Error #2005: Parameter {parameter} is of the incorrect type. Should be type {expected}."
                )
            }
            ShaderError::IndexOutOfBounds(detail) => {
                write!(f, "Error #2006: The supplied index is out of bounds. ({detail})")
            }
            ShaderError::NullParameter(parameter) => {
                write!(f, "Error #2007: Parameter {parameter} must be non-null.")
            }
        }
    }
}

impl std::error::Error for ShaderError {}

fn invalid(detail: impl Into<String>) -> ShaderError {
    ShaderError::InvalidParameter(detail.into())
}

// ---------------------------------------------------------------------------
// Precision / parameter types
// ---------------------------------------------------------------------------

pub mod shader_precision {
    pub const FULL: &str = "full";
    pub const FAST: &str = "fast";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderPrecision {
    Full,
    Fast,
}

impl ShaderPrecision {
    pub fn parse(value: &str) -> Option<ShaderPrecision> {
        match value {
            shader_precision::FULL => Some(ShaderPrecision::Full),
            shader_precision::FAST => Some(ShaderPrecision::Fast),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ShaderPrecision::Full => shader_precision::FULL,
            ShaderPrecision::Fast => shader_precision::FAST,
        }
    }
}

pub mod shader_parameter_type {
    pub const FLOAT: &str = "float";
    pub const FLOAT2: &str = "float2";
    pub const FLOAT3: &str = "float3";
    pub const FLOAT4: &str = "float4";
    pub const INT: &str = "int";
    pub const INT2: &str = "int2";
    pub const INT3: &str = "int3";
    pub const INT4: &str = "int4";
    pub const BOOL: &str = "bool";
    pub const BOOL2: &str = "bool2";
    pub const BOOL3: &str = "bool3";
    pub const BOOL4: &str = "bool4";
    pub const MATRIX2X2: &str = "matrix2x2";
    pub const MATRIX3X3: &str = "matrix3x3";
    pub const MATRIX4X4: &str = "matrix4x4";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderParameterType {
    Float,
    Float2,
    Float3,
    Float4,
    Int,
    Int2,
    Int3,
    Int4,
    Bool,
    Bool2,
    Bool3,
    Bool4,
    Matrix2x2,
    Matrix3x3,
    Matrix4x4,
}

impl ShaderParameterType {
    pub fn parse(value: &str) -> Option<ShaderParameterType> {
        Some(match value {
            shader_parameter_type::FLOAT => ShaderParameterType::Float,
            shader_parameter_type::FLOAT2 => ShaderParameterType::Float2,
            shader_parameter_type::FLOAT3 => ShaderParameterType::Float3,
            shader_parameter_type::FLOAT4 => ShaderParameterType::Float4,
            shader_parameter_type::INT => ShaderParameterType::Int,
            shader_parameter_type::INT2 => ShaderParameterType::Int2,
            shader_parameter_type::INT3 => ShaderParameterType::Int3,
            shader_parameter_type::INT4 => ShaderParameterType::Int4,
            shader_parameter_type::BOOL => ShaderParameterType::Bool,
            shader_parameter_type::BOOL2 => ShaderParameterType::Bool2,
            shader_parameter_type::BOOL3 => ShaderParameterType::Bool3,
            shader_parameter_type::BOOL4 => ShaderParameterType::Bool4,
            shader_parameter_type::MATRIX2X2 => ShaderParameterType::Matrix2x2,
            shader_parameter_type::MATRIX3X3 => ShaderParameterType::Matrix3x3,
            shader_parameter_type::MATRIX4X4 => ShaderParameterType::Matrix4x4,
            _ => return None,
        })
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            ShaderParameterType::Float => shader_parameter_type::FLOAT,
            ShaderParameterType::Float2 => shader_parameter_type::FLOAT2,
            ShaderParameterType::Float3 => shader_parameter_type::FLOAT3,
            ShaderParameterType::Float4 => shader_parameter_type::FLOAT4,
            ShaderParameterType::Int => shader_parameter_type::INT,
            ShaderParameterType::Int2 => shader_parameter_type::INT2,
            ShaderParameterType::Int3 => shader_parameter_type::INT3,
            ShaderParameterType::Int4 => shader_parameter_type::INT4,
            ShaderParameterType::Bool => shader_parameter_type::BOOL,
            ShaderParameterType::Bool2 => shader_parameter_type::BOOL2,
            ShaderParameterType::Bool3 => shader_parameter_type::BOOL3,
            ShaderParameterType::Bool4 => shader_parameter_type::BOOL4,
            ShaderParameterType::Matrix2x2 => shader_parameter_type::MATRIX2X2,
            ShaderParameterType::Matrix3x3 => shader_parameter_type::MATRIX3X3,
            ShaderParameterType::Matrix4x4 => shader_parameter_type::MATRIX4X4,
        }
    }

    pub fn component_count(&self) -> usize {
        match self {
            ShaderParameterType::Float | ShaderParameterType::Int | ShaderParameterType::Bool => 1,
            ShaderParameterType::Float2 | ShaderParameterType::Int2 | ShaderParameterType::Bool2 => 2,
            ShaderParameterType::Float3 | ShaderParameterType::Int3 | ShaderParameterType::Bool3 => 3,
            ShaderParameterType::Float4 | ShaderParameterType::Int4 | ShaderParameterType::Bool4 => 4,
            ShaderParameterType::Matrix2x2 => 4,
            ShaderParameterType::Matrix3x3 => 9,
            ShaderParameterType::Matrix4x4 => 16,
        }
    }

    pub fn is_float(&self) -> bool {
        matches!(
            self,
            ShaderParameterType::Float
                | ShaderParameterType::Float2
                | ShaderParameterType::Float3
                | ShaderParameterType::Float4
                | ShaderParameterType::Matrix2x2
                | ShaderParameterType::Matrix3x3
                | ShaderParameterType::Matrix4x4
        )
    }

    pub fn is_int(&self) -> bool {
        matches!(
            self,
            ShaderParameterType::Int
                | ShaderParameterType::Int2
                | ShaderParameterType::Int3
                | ShaderParameterType::Int4
        )
    }

    pub fn is_bool(&self) -> bool {
        matches!(
            self,
            ShaderParameterType::Bool
                | ShaderParameterType::Bool2
                | ShaderParameterType::Bool3
                | ShaderParameterType::Bool4
        )
    }
}

// ---------------------------------------------------------------------------
// Parameter scalar values
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum ShaderScalar {
    Float(f32),
    Int(i32),
    Bool(bool),
}

impl ShaderScalar {
    pub fn as_f64(&self) -> f64 {
        match self {
            ShaderScalar::Float(value) => *value as f64,
            ShaderScalar::Int(value) => *value as f64,
            ShaderScalar::Bool(value) => {
                if *value {
                    1.0
                } else {
                    0.0
                }
            }
        }
    }
}

/// Validate that `value` matches `param_type` in length and kind
/// (coercing ints to floats for float types, as Flash does).
pub fn validate_parameter_value(
    param_type: ShaderParameterType,
    value: &[ShaderScalar],
) -> Result<(), ShaderError> {
    if value.len() != param_type.component_count() {
        return Err(invalid(format!(
            "parameter of type {} expects {} values, got {}",
            param_type.as_str(),
            param_type.component_count(),
            value.len()
        )));
    }
    let ok = value.iter().all(|scalar| match param_type {
        p if p.is_float() => matches!(scalar, ShaderScalar::Float(_) | ShaderScalar::Int(_)),
        p if p.is_int() => matches!(scalar, ShaderScalar::Int(_) | ShaderScalar::Bool(_)),
        p if p.is_bool() => matches!(scalar, ShaderScalar::Bool(_) | ShaderScalar::Int(_)),
        _ => false,
    });
    if !ok {
        return Err(ShaderError::WrongType {
            parameter: param_type.as_str().to_string(),
            expected: param_type.as_str().to_string(),
        });
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Metadata values
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum MetaValue {
    String(String),
    Int(i32),
    Float(f32),
    Double(f64),
    Bool(bool),
}

impl MetaValue {
    pub fn as_f64(&self) -> Option<f64> {
        Some(match self {
            MetaValue::String(_) => return None,
            MetaValue::Int(value) => *value as f64,
            MetaValue::Float(value) => *value as f64,
            MetaValue::Double(value) => *value,
            MetaValue::Bool(value) => {
                if *value {
                    1.0
                } else {
                    0.0
                }
            }
        })
    }

    pub fn as_string(&self) -> Option<&str> {
        match self {
            MetaValue::String(value) => Some(value),
            _ => None,
        }
    }

    /// Numeric view that also parses numeric strings (some
    /// metadata writers emit `minValue` as a string).
    pub fn as_f64_lenient(&self) -> Option<f64> {
        self.as_f64()
            .or_else(|| match self {
                MetaValue::String(text) => text.parse::<f64>().ok(),
                _ => None,
            })
    }
}

// ---------------------------------------------------------------------------
// PBJ metadata parser (minimal)
// ---------------------------------------------------------------------------

/// One parsed metadata section: a binding name plus its `a0`
/// records.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MetadataSection {
    pub name: Option<String>,
    pub records: Vec<(String, MetaValue)>,
}

impl MetadataSection {
    pub fn get(&self, key: &str) -> Option<&MetaValue> {
        self.records.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct ParsedMetadata {
    /// Top-level `a0` records before the first section header.
    pub top_level: Vec<(String, MetaValue)>,
    pub sections: Vec<MetadataSection>,
    /// Raw section-header markers (`0xa1`..`0xa4`) in order.
    pub section_kinds: Vec<u8>,
}

impl ParsedMetadata {
    pub fn top_level_get(&self, key: &str) -> Option<&MetaValue> {
        self.top_level.iter().rev().find(|(k, _)| k == key).map(|(_, v)| v)
    }

    pub fn name(&self) -> Option<&str> {
        self.top_level_get("name").and_then(MetaValue::as_string)
    }

    pub fn namespace(&self) -> Option<&str> {
        self.top_level_get("namespace").and_then(MetaValue::as_string)
    }

    pub fn version(&self) -> Option<&str> {
        self.top_level_get("version").and_then(MetaValue::as_string)
    }

    pub fn description(&self) -> Option<&str> {
        self.top_level_get("description").and_then(MetaValue::as_string)
    }
}

/// Parse one tagged metadata value starting at `*cursor`
/// (the tag byte itself). Returns `None` when the input ends
/// mid-value or the tag is unknown.
fn parse_value_tag(bytes: &[u8], cursor: &mut usize) -> Option<MetaValue> {
    if *cursor >= bytes.len() {
        return None;
    }
    let tag = bytes[*cursor];
    *cursor += 1;
    match tag {
        0x41 => {
            let start = *cursor;
            while *cursor < bytes.len() && bytes[*cursor] != 0 {
                *cursor += 1;
            }
            let value = String::from_utf8_lossy(&bytes[start..*cursor]).into_owned();
            if *cursor < bytes.len() {
                *cursor += 1; // NUL terminator
            }
            Some(MetaValue::String(value))
        }
        0x40 => {
            if *cursor + 4 > bytes.len() {
                return None;
            }
            let value = i32::from_be_bytes([
                bytes[*cursor],
                bytes[*cursor + 1],
                bytes[*cursor + 2],
                bytes[*cursor + 3],
            ]);
            *cursor += 4;
            Some(MetaValue::Int(value))
        }
        0x42 => {
            if *cursor + 4 > bytes.len() {
                return None;
            }
            let value = f32::from_be_bytes([
                bytes[*cursor],
                bytes[*cursor + 1],
                bytes[*cursor + 2],
                bytes[*cursor + 3],
            ]);
            *cursor += 4;
            Some(MetaValue::Float(value))
        }
        0x43 => {
            if *cursor + 8 > bytes.len() {
                return None;
            }
            let value = f64::from_be_bytes([
                bytes[*cursor],
                bytes[*cursor + 1],
                bytes[*cursor + 2],
                bytes[*cursor + 3],
                bytes[*cursor + 4],
                bytes[*cursor + 5],
                bytes[*cursor + 6],
                bytes[*cursor + 7],
            ]);
            *cursor += 8;
            Some(MetaValue::Double(value))
        }
        0x44 => {
            if *cursor >= bytes.len() {
                return None;
            }
            let value = bytes[*cursor] != 0;
            *cursor += 1;
            Some(MetaValue::Bool(value))
        }
        _ => None,
    }
}

/// Parse the minimal PBJ metadata subset: `0xa0` records with a
/// u16 big-endian key length, NUL-terminated key, and a value tag
/// byte (`0x41` string, `0x40` int32, `0x42` float32, `0x43`
/// float64, `0x44` bool). `0xa1`/`0xa2`/`0xa3`/`0xa4` begin new
/// sections; any other byte is skipped (kernel bytecode).
pub fn parse_pbj_metadata(bytes: &[u8]) -> Result<ParsedMetadata, ShaderError> {
    if bytes.is_empty() {
        return Err(invalid("empty bytecode"));
    }
    let mut parsed = ParsedMetadata::default();
    let mut cursor = 0usize;
    let mut current_section: Option<usize> = None;
    let mut section_named = false;

    while cursor < bytes.len() {
        match bytes[cursor] {
            0xa0 => {
                cursor += 1;
                if cursor + 2 > bytes.len() {
                    break;
                }
                let key_len = u16::from_be_bytes([bytes[cursor], bytes[cursor + 1]]) as usize;
                cursor += 2;
                if cursor + key_len > bytes.len() {
                    break;
                }
                let key = String::from_utf8_lossy(&bytes[cursor..cursor + key_len]).into_owned();
                cursor += key_len;
                // Optional NUL terminator after the key.
                if cursor < bytes.len() && bytes[cursor] == 0 {
                    cursor += 1;
                }
                let Some(value) = parse_value_tag(bytes, &mut cursor) else {
                    break;
                };
                if let Some(section_index) = current_section {
                    if !section_named {
                        // The first record in a section is its name
                        // (the key itself is the binding name in the
                        // corpus sample, e.g. "radius").
                        parsed.sections[section_index].name = Some(key.clone());
                        section_named = true;
                    }
                    parsed.sections[section_index].records.push((key, value));
                } else {
                    parsed.top_level.push((key, value));
                }
            }
            0xa4 => {
                // Metadata container: following `a0` records are
                // top-level until a binding section starts.
                parsed.section_kinds.push(bytes[cursor]);
                current_section = None;
                section_named = false;
                cursor += 1;
            }
            0xa1 | 0xa2 | 0xa3 => {
                parsed.section_kinds.push(bytes[cursor]);
                parsed.sections.push(MetadataSection::default());
                current_section = Some(parsed.sections.len() - 1);
                section_named = false;
                cursor += 1;
                // Skip a u16 section header (type/length) when
                // it looks like one; the parser is tolerant here.
                if cursor + 2 <= bytes.len() && bytes[cursor] <= 4 && bytes[cursor + 1] <= 16 {
                    cursor += 2;
                }
            }
            // Bare record inside a section: u8 length + ASCII
            // key + NUL + tag + value (no 0xa0 marker).
            1..=64 if current_section.is_some() && cursor + 1 < bytes.len()
                && bytes[cursor + 1].is_ascii_graphic() => {
                let key_len = bytes[cursor] as usize;
                let start = cursor + 1;
                if start + key_len <= bytes.len()
                    && bytes[start..start + key_len]
                        .iter()
                        .all(|byte| byte.is_ascii_graphic())
                    && bytes.get(start + key_len).copied() == Some(0)
                {
                    let key = String::from_utf8_lossy(&bytes[start..start + key_len]).into_owned();
                    cursor = start + key_len + 1;
                    if let Some(value) = parse_value_tag(bytes, &mut cursor) {
                        let section_index = current_section.unwrap();
                        if !section_named {
                            parsed.sections[section_index].name = Some(key.clone());
                            section_named = true;
                        }
                        parsed.sections[section_index].records.push((key, value));
                    }
                } else {
                    cursor += 1;
                }
            }
            _ => cursor += 1,
        }
    }
    Ok(parsed)
}

fn validate_bytecode(bytes: &[u8]) -> Result<(), ShaderError> {
    if bytes.is_empty() {
        return Err(invalid("empty bytecode"));
    }
    if bytes[0] == 0xa5 {
        return Ok(());
    }
    // PBK files are XML text.
    let mut first = 0usize;
    while first < bytes.len() && (bytes[first] as char).is_whitespace() {
        first += 1;
    }
    if first < bytes.len() && bytes[first] == b'<' {
        return Ok(());
    }
    Err(invalid("unrecognized shader bytecode header"))
}

// ---------------------------------------------------------------------------
// ShaderInput / ShaderParameter / ShaderOutput
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum InputData {
    /// Raw bytes (BGRA, width * height * channels).
    ByteArray(Vec<u8>),
    /// Floating-point samples (width * height * channels).
    Vector(Vec<f32>),
    /// Numeric array samples (width * height * channels).
    Array(Vec<f32>),
}

impl InputData {
    pub fn len(&self) -> usize {
        match self {
            InputData::ByteArray(bytes) => bytes.len(),
            InputData::Vector(values) | InputData::Array(values) => values.len(),
        }
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderInput {
    pub name: String,
    pub index: i32,
    pub channels: i32,
    pub width: i32,
    pub height: i32,
    pub input: Option<InputData>,
}

impl ShaderInput {
    pub fn new(name: String, index: i32, channels: i32) -> Result<ShaderInput, ShaderError> {
        if !(1..=4).contains(&channels) {
            return Err(invalid(format!("channels must be 1..=4, got {channels}")));
        }
        Ok(ShaderInput {
            name,
            index,
            channels,
            width: 0,
            height: 0,
            input: None,
        })
    }

    pub fn set_width(&mut self, width: i32) -> Result<(), ShaderError> {
        if width < 0 {
            return Err(invalid(format!("width must be >= 0, got {width}")));
        }
        self.width = width;
        Ok(())
    }

    pub fn set_height(&mut self, height: i32) -> Result<(), ShaderError> {
        if height < 0 {
            return Err(invalid(format!("height must be >= 0, got {height}")));
        }
        self.height = height;
        Ok(())
    }

    pub fn set_input(&mut self, input: Option<InputData>) -> Result<(), ShaderError> {
        if let Some(data) = &input {
            if self.width > 0 && self.height > 0 && self.channels > 0 {
                let expected = (self.width * self.height * self.channels) as usize;
                let actual = match data {
                    InputData::ByteArray(bytes) => bytes.len(),
                    InputData::Vector(values) | InputData::Array(values) => values.len(),
                };
                if actual != expected {
                    return Err(ShaderError::WrongType {
                        parameter: self.name.clone(),
                        expected: format!("{expected} samples for {}x{}x{}", self.width, self.height, self.channels),
                    });
                }
            }
        }
        self.input = input;
        Ok(())
    }

    /// Expected sample count for the current dimensions.
    pub fn expected_samples(&self) -> usize {
        if self.width < 0 || self.height < 0 || self.channels < 0 {
            0
        } else {
            (self.width * self.height * self.channels) as usize
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderParameter {
    pub name: String,
    pub index: i32,
    pub param_type: ShaderParameterType,
    pub value: Vec<ShaderScalar>,
    pub min_value: Option<ShaderScalar>,
    pub max_value: Option<ShaderScalar>,
    pub default_value: Vec<ShaderScalar>,
}

impl ShaderParameter {
    pub fn new(
        name: String,
        index: i32,
        param_type: ShaderParameterType,
    ) -> Result<ShaderParameter, ShaderError> {
        let default_value: Vec<ShaderScalar> = (0..param_type.component_count())
            .map(|_| ShaderScalar::Float(0.0))
            .collect();
        Ok(ShaderParameter {
            name,
            index,
            param_type,
            value: default_value.clone(),
            min_value: None,
            max_value: None,
            default_value,
        })
    }

    pub fn set_value(&mut self, value: Vec<ShaderScalar>) -> Result<(), ShaderError> {
        validate_parameter_value(self.param_type, &value)
            .map_err(|_| ShaderError::WrongType {
                parameter: self.name.clone(),
                expected: self.param_type.as_str().to_string(),
            })?;
        self.value = value;
        Ok(())
    }

    pub fn set_min_value(&mut self, value: ShaderScalar) {
        self.min_value = Some(value);
    }

    pub fn set_max_value(&mut self, value: ShaderScalar) {
        self.max_value = Some(value);
    }

    pub fn set_default_value(&mut self, value: Vec<ShaderScalar>) -> Result<(), ShaderError> {
        validate_parameter_value(self.param_type, &value).map_err(|_| {
            ShaderError::WrongType {
                parameter: self.name.clone(),
                expected: self.param_type.as_str().to_string(),
            }
        })?;
        self.default_value = value;
        Ok(())
    }

    /// Reset `value` to the default.
    pub fn reset(&mut self) {
        self.value = self.default_value.clone();
    }

    /// Clamp each scalar of `value` into `[min_value, max_value]`
    /// when bounds are set.
    pub fn clamp_to_range(&mut self) {
        for scalar in &mut self.value {
            let (Some(min), Some(max)) = (self.min_value, self.max_value) else {
                return;
            };
            let current = scalar.as_f64();
            let clamped = current.clamp(min.as_f64(), max.as_f64());
            *scalar = match *scalar {
                ShaderScalar::Float(_) => ShaderScalar::Float(clamped as f32),
                ShaderScalar::Int(_) => ShaderScalar::Int(clamped.round() as i32),
                ShaderScalar::Bool(_) => ShaderScalar::Bool(clamped != 0.0),
            };
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderOutput {
    pub name: String,
    pub index: i32,
    pub channels: i32,
}

// ---------------------------------------------------------------------------
// ShaderData
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct ShaderData {
    pub byte_code: Vec<u8>,
    pub metadata: ParsedMetadata,
    pub inputs: Vec<ShaderInput>,
    pub outputs: Vec<ShaderOutput>,
    pub parameters: Vec<ShaderParameter>,
}

impl ShaderData {
    pub fn new(byte_code: &[u8]) -> Result<ShaderData, ShaderError> {
        validate_bytecode(byte_code)?;
        let metadata = parse_pbj_metadata(byte_code)?;
        let mut inputs = Vec::new();
        let mut outputs = Vec::new();
        let mut parameters = Vec::new();

        for section in &metadata.sections {
            let Some(name) = section.name.clone() else {
                continue;
            };
            let has_range = section.get("minValue").is_some()
                || section.get("maxValue").is_some()
                || section.get("defaultValue").is_some();
            if has_range {
                let param_type = section
                    .get("type")
                    .and_then(MetaValue::as_string)
                    .and_then(ShaderParameterType::parse)
                    .unwrap_or(ShaderParameterType::Float);
                let mut parameter = ShaderParameter::new(name.clone(), parameters.len() as i32, param_type)?;
                if let Some(value) = section.get("minValue").and_then(MetaValue::as_f64_lenient) {
                    parameter.set_min_value(ShaderScalar::Float(value as f32));
                }
                if let Some(value) = section.get("maxValue").and_then(MetaValue::as_f64_lenient) {
                    parameter.set_max_value(ShaderScalar::Float(value as f32));
                }
                if let Some(value) = section.get("defaultValue").and_then(MetaValue::as_f64_lenient) {
                    parameter.set_default_value(vec![ShaderScalar::Float(value as f32)])?;
                    parameter.value = parameter.default_value.clone();
                }
                parameters.push(parameter);
            } else if section.get("channels").is_some() {
                let channels = match section.get("channels") {
                    Some(MetaValue::String(text)) => text.parse::<i32>().unwrap_or(4),
                    other => other.and_then(MetaValue::as_f64).map(|value| value as i32).unwrap_or(4),
                }
                .clamp(1, 4);
                inputs.push(ShaderInput::new(name, inputs.len() as i32, channels)?);
            } else if name == "dst" || name == "_OutCoord" || name.starts_with("dst") {
                outputs.push(ShaderOutput {
                    name,
                    index: outputs.len() as i32,
                    channels: 4,
                });
            }
        }

        Ok(ShaderData {
            byte_code: byte_code.to_vec(),
            metadata,
            inputs,
            outputs,
            parameters,
        })
    }

    pub fn name(&self) -> Option<&str> {
        self.metadata.name()
    }

    pub fn namespace(&self) -> Option<&str> {
        self.metadata.namespace()
    }

    pub fn version(&self) -> Option<&str> {
        self.metadata.version()
    }

    pub fn description(&self) -> Option<&str> {
        self.metadata.description()
    }

    pub fn input_by_index(&self, index: i32) -> Option<&ShaderInput> {
        self.inputs.iter().find(|input| input.index == index)
    }

    pub fn parameter_by_index(&self, index: i32) -> Option<&ShaderParameter> {
        self.parameters.iter().find(|parameter| parameter.index == index)
    }
}

// ---------------------------------------------------------------------------
// Shader
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Shader {
    byte_code: Option<Vec<u8>>,
    data: Option<ShaderData>,
    precision_hint: ShaderPrecision,
}

impl Default for Shader {
    fn default() -> Shader {
        Shader {
            byte_code: None,
            data: None,
            precision_hint: ShaderPrecision::Full,
        }
    }
}

impl Shader {
    pub fn new(byte_code: Option<&[u8]>) -> Result<Shader, ShaderError> {
        let mut shader = Shader {
            precision_hint: ShaderPrecision::Full,
            ..Default::default()
        };
        if let Some(code) = byte_code {
            shader.set_byte_code(code)?;
        }
        Ok(shader)
    }

    pub fn set_byte_code(&mut self, code: &[u8]) -> Result<(), ShaderError> {
        let data = ShaderData::new(code)?;
        self.byte_code = Some(code.to_vec());
        self.data = Some(data);
        Ok(())
    }

    pub fn byte_code(&self) -> Option<&[u8]> {
        self.byte_code.as_deref()
    }

    pub fn data(&self) -> Option<&ShaderData> {
        self.data.as_ref()
    }

    pub fn set_data(&mut self, data: Option<ShaderData>) {
        self.byte_code = data.as_ref().map(|shader_data| shader_data.byte_code.clone());
        self.data = data;
    }

    pub fn precision_hint(&self) -> ShaderPrecision {
        self.precision_hint
    }

    pub fn set_precision_hint(&mut self, value: &str) -> Result<(), ShaderError> {
        match ShaderPrecision::parse(value) {
            Some(precision) => {
                self.precision_hint = precision;
                Ok(())
            }
            None => Err(invalid(format!("unknown precision hint \"{value}\""))),
        }
    }

    pub fn inputs(&self) -> &[ShaderInput] {
        self.data.as_ref().map_or(&[], |data| &data.inputs)
    }

    pub fn outputs(&self) -> &[ShaderOutput] {
        self.data.as_ref().map_or(&[], |data| &data.outputs)
    }

    pub fn parameters(&self) -> &[ShaderParameter] {
        self.data.as_ref().map_or(&[], |data| &data.parameters)
    }

    /// Width of the first input, or 0 when there is none.
    pub fn width(&self) -> i32 {
        self.inputs().first().map_or(0, |input| input.width)
    }

    /// Height of the first input, or 0 when there is none.
    pub fn height(&self) -> i32 {
        self.inputs().first().map_or(0, |input| input.height)
    }
}

// ---------------------------------------------------------------------------
// Events
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderEventType {
    Complete,
}

impl ShaderEventType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShaderEventType::Complete => "complete",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderEvent {
    pub event_type: ShaderEventType,
    pub bubbles: bool,
    pub cancelable: bool,
    pub bitmap_data: Option<Vec<u32>>,
    pub byte_array: Option<Vec<u8>>,
    pub vector: Option<Vec<f32>>,
}

impl ShaderEvent {
    pub fn new(event_type: ShaderEventType) -> ShaderEvent {
        ShaderEvent {
            event_type,
            bubbles: false,
            cancelable: false,
            bitmap_data: None,
            byte_array: None,
            vector: None,
        }
    }

    pub fn complete() -> ShaderEvent {
        ShaderEvent::new(ShaderEventType::Complete)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderJobStatus {
    Idle,
    Running,
    Complete,
    Cancelled,
    Error,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShaderJobEvent {
    pub status: ShaderJobStatus,
    pub progress: f64,
    pub message: Option<String>,
}

impl ShaderJobEvent {
    pub fn new(status: ShaderJobStatus, progress: f64) -> ShaderJobEvent {
        ShaderJobEvent {
            status,
            progress,
            message: None,
        }
    }
}

// ---------------------------------------------------------------------------
// ShaderJob
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum JobTarget {
    /// Raw ARGB pixels (width * height).
    BitmapData(Vec<u32>),
    /// Raw BGRA bytes (width * height * 4).
    ByteArray(Vec<u8>),
    /// Floating-point samples (width * height * 4).
    Vector(Vec<f32>),
}

#[derive(Clone, Debug)]
pub struct ShaderJob {
    pub shader: Option<Shader>,
    pub target: Option<JobTarget>,
    pub width: i32,
    pub height: i32,
    pub status: ShaderJobStatus,
    pub progress: f64,
    pub events: Vec<ShaderJobEvent>,
    pub last_result: Option<Vec<u32>>,
}

impl ShaderJob {
    pub fn new(
        shader: Option<Shader>,
        target: Option<JobTarget>,
        width: i32,
        height: i32,
    ) -> Result<ShaderJob, ShaderError> {
        if width < 0 || height < 0 {
            return Err(invalid("width and height must be >= 0"));
        }
        Ok(ShaderJob {
            shader,
            target,
            width,
            height,
            status: ShaderJobStatus::Idle,
            progress: 0.0,
            events: Vec::new(),
            last_result: None,
        })
    }

    pub fn set_shader(&mut self, shader: Option<Shader>) {
        self.shader = shader;
    }

    pub fn set_target(&mut self, target: Option<JobTarget>) {
        self.target = target;
    }

    pub fn set_width(&mut self, width: i32) -> Result<(), ShaderError> {
        if width < 0 {
            return Err(invalid(format!("width must be >= 0, got {width}")));
        }
        self.width = width;
        Ok(())
    }

    pub fn set_height(&mut self, height: i32) -> Result<(), ShaderError> {
        if height < 0 {
            return Err(invalid(format!("height must be >= 0, got {height}")));
        }
        self.height = height;
        Ok(())
    }

    pub fn cancel(&mut self) {
        if self.status == ShaderJobStatus::Running {
            self.status = ShaderJobStatus::Cancelled;
            self.progress = 0.0;
            self.events.push(ShaderJobEvent::new(ShaderJobStatus::Cancelled, 0.0));
        }
    }

    /// Synchronous CPU execution. When `wait_for_completion` is
    /// false the work still runs immediately (CPU stub); the
    /// difference is only that `start_async` records an event.
    pub fn start(&mut self, wait_for_completion: bool) -> Result<(), ShaderError> {
        self.status = ShaderJobStatus::Running;
        self.progress = 0.0;
        let result = self.execute();
        match result {
            Ok(pixels) => {
                self.last_result = Some(pixels);
                self.progress = 1.0;
                self.status = ShaderJobStatus::Complete;
                if !wait_for_completion {
                    self.events.push(ShaderJobEvent::new(ShaderJobStatus::Complete, 1.0));
                }
                Ok(())
            }
            Err(error) => {
                self.status = ShaderJobStatus::Error;
                self.events.push(ShaderJobEvent {
                    status: ShaderJobStatus::Error,
                    progress: 0.0,
                    message: Some(error.to_string()),
                });
                Err(error)
            }
        }
    }

    /// Async stub: runs synchronously and records a complete
    /// event (matching `ShaderEvent.COMPLETE`).
    pub fn start_async(&mut self) -> Result<(), ShaderError> {
        self.start(false)
    }

    fn execute(&mut self) -> Result<Vec<u32>, ShaderError> {
        let Some(shader) = self.shader.as_ref() else {
            return Err(ShaderError::NullParameter("shader".to_string()));
        };
        if self.width <= 0 || self.height <= 0 {
            return Err(invalid("job width and height must be > 0"));
        }
        let Some(input) = shader.inputs().first() else {
            return Err(invalid("shader has no inputs"));
        };
        let Some(data) = &input.input else {
            return Err(ShaderError::WrongType {
                parameter: input.name.clone(),
                expected: "an input value".to_string(),
            });
        };
        let source: Vec<u32> = match data {
            InputData::ByteArray(bytes) => {
                let mut pixels = Vec::with_capacity(self.width as usize * self.height as usize);
                for chunk in bytes.chunks_exact(4) {
                    pixels.push(
                        ((chunk[3] as u32) << 24)
                            | ((chunk[2] as u32) << 16)
                            | ((chunk[1] as u32) << 8)
                            | chunk[0] as u32,
                    );
                }
                pixels
            }
            InputData::Vector(values) | InputData::Array(values) => values
                .chunks_exact(4)
                .map(|sample| {
                    let to_byte = |value: f32| ((value.clamp(0.0, 1.0) * 255.0).round() as u32) & 0xFF;
                    (to_byte(sample[3]) << 24)
                        | (to_byte(sample[2]) << 16)
                        | (to_byte(sample[1]) << 8)
                        | to_byte(sample[0])
                })
                .collect(),
        };
        if source.len() < (self.width * self.height) as usize {
            return Err(ShaderError::IndexOutOfBounds(format!(
                "input has {} pixels, job needs {}",
                source.len(),
                self.width * self.height
            )));
        }
        let name = shader.data().and_then(|data| data.name()).unwrap_or("").to_lowercase();
        let pixels = &source[..(self.width * self.height) as usize];
        let mut result: Vec<u32> = pixels.to_vec();
        if name.contains("invert") {
            for pixel in &mut result {
                *pixel = ((*pixel & 0xFF00_0000) | !( *pixel & 0x00FF_FFFF)) & 0xFF_FFFF_FF;
            }
        } else if name.contains("gray") || name.contains("grayscale") {
            for pixel in &mut result {
                let gray = (((( *pixel >> 16) & 0xFF) as u32
                    + ((*pixel >> 8) & 0xFF) as u32
                    + (*pixel & 0xFF) as u32)
                    / 3)
                    & 0xFF;
                *pixel = (*pixel & 0xFF00_0000) | (gray << 16) | (gray << 8) | gray;
            }
        } else if name.contains("threshold") {
            for pixel in &mut result {
                let luma = (((( *pixel >> 16) & 0xFF) as u32
                    + ((*pixel >> 8) & 0xFF) as u32
                    + (*pixel & 0xFF) as u32)
                    / 3)
                    & 0xFF;
                let on_off = if luma >= 128 { 0xFF } else { 0 };
                *pixel = (*pixel & 0xFF00_0000) | (on_off << 16) | (on_off << 8) | on_off;
            }
        }
        Ok(result)
    }

    /// The last computed result as ARGB pixels.
    pub fn result_bitmap_data(&self) -> Option<&[u32]> {
        self.last_result.as_deref()
    }

    /// The last computed result as BGRA bytes.
    pub fn result_byte_array(&self) -> Vec<u8> {
        self.last_result
            .as_ref()
            .map(|pixels| {
                let mut bytes = Vec::with_capacity(pixels.len() * 4);
                for pixel in pixels {
                    bytes.push((pixel & 0xFF) as u8);
                    bytes.push(((pixel >> 8) & 0xFF) as u8);
                    bytes.push(((pixel >> 16) & 0xFF) as u8);
                    bytes.push(((pixel >> 24) & 0xFF) as u8);
                }
                bytes
            })
            .unwrap_or_default()
    }

    /// The last computed result as normalized floats (RGBA).
    pub fn result_vector(&self) -> Vec<f32> {
        self.last_result
            .as_ref()
            .map(|pixels| {
                let mut values = Vec::with_capacity(pixels.len() * 4);
                for pixel in pixels {
                    values.push((pixel & 0xFF) as f32 / 255.0);
                    values.push(((pixel >> 8) & 0xFF) as f32 / 255.0);
                    values.push(((pixel >> 16) & 0xFF) as f32 / 255.0);
                    values.push(((pixel >> 24) & 0xFF) as f32 / 255.0);
                }
                values
            })
            .unwrap_or_default()
    }

    /// Build the `ShaderEvent` payload for the last result.
    pub fn complete_event(&self) -> ShaderEvent {
        ShaderEvent {
            event_type: ShaderEventType::Complete,
            bubbles: false,
            cancelable: false,
            bitmap_data: self.last_result.clone(),
            byte_array: Some(self.result_byte_array()),
            vector: Some(self.result_vector()),
        }
    }
}

// ---------------------------------------------------------------------------
// ShaderFilter
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct ShaderFilter {
    pub shader: Option<Shader>,
    pub top_extension: i32,
    pub left_extension: i32,
    pub bottom_extension: i32,
    pub right_extension: i32,
}

impl ShaderFilter {
    pub fn new(shader: Option<Shader>) -> ShaderFilter {
        ShaderFilter {
            shader,
            ..Default::default()
        }
    }

    pub fn clone_filter(&self) -> ShaderFilter {
        ShaderFilter {
            shader: self.shader.clone(),
            top_extension: self.top_extension,
            left_extension: self.left_extension,
            bottom_extension: self.bottom_extension,
            right_extension: self.right_extension,
        }
    }

    pub fn set_extension(&mut self, top: i32, left: i32, bottom: i32, right: i32) -> Result<(), ShaderError> {
        if top < 0 || left < 0 || bottom < 0 || right < 0 {
            return Err(invalid("filter extensions must be >= 0"));
        }
        self.top_extension = top;
        self.left_extension = left;
        self.bottom_extension = bottom;
        self.right_extension = right;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn meta_string(key: &str, value: &str) -> Vec<u8> {
        let mut bytes = vec![0xa0];
        bytes.extend_from_slice(&(key.len() as u16).to_be_bytes());
        bytes.extend_from_slice(key.as_bytes());
        bytes.push(0);
        bytes.push(0x41);
        bytes.extend_from_slice(value.as_bytes());
        bytes.push(0);
        bytes
    }

    fn meta_float(key: &str, value: f32) -> Vec<u8> {
        let mut bytes = vec![0xa0];
        bytes.extend_from_slice(&(key.len() as u16).to_be_bytes());
        bytes.extend_from_slice(key.as_bytes());
        bytes.push(0);
        bytes.push(0x42);
        bytes.extend_from_slice(&value.to_be_bytes());
        bytes
    }

    fn meta_int(key: &str, value: i32) -> Vec<u8> {
        let mut bytes = vec![0xa0];
        bytes.extend_from_slice(&(key.len() as u16).to_be_bytes());
        bytes.extend_from_slice(key.as_bytes());
        bytes.push(0);
        bytes.push(0x40);
        bytes.extend_from_slice(&value.to_be_bytes());
        bytes
    }

    fn pbj(mut body: Vec<u8>) -> Vec<u8> {
        let mut bytes = vec![0xa5, 0x01, 0x00, 0x00, 0x00, 0xa4];
        bytes.append(&mut body);
        bytes
    }

    fn shader_with_name(name: &str) -> Shader {
        let mut body = meta_string("name", name);
        body.extend(meta_string("namespace", "Adobe::Example"));
        body.extend(meta_string("version", "1.0"));
        body.extend(meta_string("description", "test shader"));
        Shader::new(Some(&pbj(body))).unwrap()
    }

    fn shader_with_input() -> Shader {
        let mut body = meta_string("name", "Identity");
        body.extend(vec![0xa3, 0x01, 0x04]);
        body.extend(meta_string("channels", "4"));
        Shader::new(Some(&pbj(body))).unwrap()
    }

    #[test]
    fn precision_constants_and_parse() {
        assert_eq!(shader_precision::FULL, "full");
        assert_eq!(shader_precision::FAST, "fast");
        assert_eq!(ShaderPrecision::parse("full"), Some(ShaderPrecision::Full));
        assert_eq!(ShaderPrecision::parse("fast"), Some(ShaderPrecision::Fast));
        assert_eq!(ShaderPrecision::parse("bogus"), None);
        assert_eq!(ShaderPrecision::Fast.as_str(), "fast");
    }

    #[test]
    fn parameter_type_table() {
        assert_eq!(ShaderParameterType::parse("float2"), Some(ShaderParameterType::Float2));
        assert_eq!(ShaderParameterType::parse("matrix4x4"), Some(ShaderParameterType::Matrix4x4));
        assert_eq!(ShaderParameterType::parse("string"), None);
        assert_eq!(ShaderParameterType::Float4.component_count(), 4);
        assert_eq!(ShaderParameterType::Matrix3x3.component_count(), 9);
        assert_eq!(ShaderParameterType::Int.component_count(), 1);
        assert!(ShaderParameterType::Float2.is_float());
        assert!(ShaderParameterType::Int3.is_int());
        assert!(ShaderParameterType::Bool4.is_bool());
        assert_eq!(shader_parameter_type::MATRIX2X2, "matrix2x2");
    }

    #[test]
    fn bytecode_validation() {
        assert!(Shader::new(Some(&[0xa5, 0x01, 0x00, 0x00, 0x00])).is_ok());
        assert!(Shader::new(Some(b"   <languageVersion : 1.0;>\n")).is_ok());
        assert!(Shader::new(Some(b"")).is_err());
        assert!(matches!(
            Shader::new(Some(b"not a shader")),
            Err(ShaderError::InvalidParameter(_))
        ));
        assert!(Shader::new(None).is_ok());
    }

    #[test]
    fn metadata_top_level_and_accessors() {
        let shader = shader_with_name("DoNothing");
        let data = shader.data().unwrap();
        assert_eq!(data.name(), Some("DoNothing"));
        assert_eq!(data.namespace(), Some("Adobe::Example"));
        assert_eq!(data.version(), Some("1.0"));
        assert_eq!(data.description(), Some("test shader"));
    }

    #[test]
    fn metadata_parameter_discovery() {
        let mut body = meta_string("name", "DoNothing");
        body.extend(vec![0xa2, 0x01, 0x02]);
        body.extend(meta_string("minValue", "0"));
        body.extend(meta_float("maxValue", 72.0));
        body.extend(meta_float("defaultValue", 25.0));
        let shader = Shader::new(Some(&pbj(body))).unwrap();
        assert_eq!(shader.parameters().len(), 1);
        let parameter = &shader.parameters()[0];
        assert_eq!(parameter.name, "minValue");
        assert_eq!(parameter.min_value, Some(ShaderScalar::Float(0.0)));
        assert_eq!(parameter.max_value, Some(ShaderScalar::Float(72.0)));
        assert_eq!(parameter.default_value, vec![ShaderScalar::Float(25.0)]);
        assert_eq!(parameter.value, vec![ShaderScalar::Float(25.0)]);
    }

    #[test]
    fn metadata_input_discovery() {
        let shader = shader_with_input();
        assert_eq!(shader.inputs().len(), 1);
        let input = &shader.inputs()[0];
        assert_eq!(input.channels, 4);
        assert_eq!(input.index, 0);
        assert_eq!(input.width, 0);
        assert_eq!(input.height, 0);
    }

    #[test]
    fn parameter_value_validation() {
        let mut parameter = ShaderParameter::new("gain".to_string(), 0, ShaderParameterType::Float2).unwrap();
        assert!(parameter.set_value(vec![ShaderScalar::Float(1.0), ShaderScalar::Float(2.0)]).is_ok());
        assert!(matches!(
            parameter.set_value(vec![ShaderScalar::Float(1.0)]),
            Err(ShaderError::WrongType { .. })
        ));
        assert!(matches!(
            parameter.set_value(vec![ShaderScalar::Bool(true), ShaderScalar::Bool(false)]),
            Err(ShaderError::WrongType { .. })
        ));
        parameter.set_min_value(ShaderScalar::Float(0.0));
        parameter.set_max_value(ShaderScalar::Float(1.0));
        parameter.set_value(vec![ShaderScalar::Float(5.0), ShaderScalar::Float(-1.0)]).unwrap();
        parameter.clamp_to_range();
        assert_eq!(
            parameter.value,
            vec![ShaderScalar::Float(1.0), ShaderScalar::Float(0.0)]
        );
        parameter.set_default_value(vec![ShaderScalar::Float(0.5), ShaderScalar::Float(0.5)]).unwrap();
        parameter.reset();
        assert_eq!(
            parameter.value,
            vec![ShaderScalar::Float(0.5), ShaderScalar::Float(0.5)]
        );
    }

    #[test]
    fn shader_input_binding_and_dimensions() {
        let mut input = ShaderInput::new("src".to_string(), 0, 4).unwrap();
        assert!(input.set_width(2).is_ok());
        assert!(input.set_height(1).is_ok());
        assert_eq!(input.expected_samples(), 8);
        assert!(input.set_input(Some(InputData::ByteArray(vec![0u8; 8]))).is_ok());
        assert!(matches!(
            input.set_input(Some(InputData::ByteArray(vec![0u8; 4]))),
            Err(ShaderError::WrongType { .. })
        ));
        assert!(input.set_width(-1).is_err());
        assert!(ShaderInput::new("bad".to_string(), 0, 5).is_err());
        assert!(ShaderInput::new("bad".to_string(), 0, 0).is_err());
    }

    #[test]
    fn shader_defaults_and_precision() {
        let mut shader = Shader::new(None).unwrap();
        assert_eq!(shader.precision_hint(), ShaderPrecision::Full);
        assert!(shader.inputs().is_empty());
        assert!(shader.parameters().is_empty());
        assert_eq!(shader.width(), 0);
        assert!(shader.set_precision_hint("fast").is_ok());
        assert_eq!(shader.precision_hint(), ShaderPrecision::Fast);
        assert!(shader.set_precision_hint("ultra").is_err());
    }

    #[test]
    fn job_identity_execution() {
        // Inputs live in ShaderData, so build one directly.
        let mut data = ShaderData::new(&pbj({
            let mut body = meta_string("name", "Identity");
            body.extend(vec![0xa3, 0x01, 0x04]);
            body.extend(meta_string("channels", "4"));
            body
        }))
        .unwrap();
        {
            let input = &mut data.inputs[0];
            input.set_width(2).unwrap();
            input.set_height(1).unwrap();
            input.set_input(Some(InputData::ByteArray(vec![0, 0, 255, 255, 0, 255, 0, 255]))).unwrap();
        }
        let mut job = ShaderJob::new(Some(Shader::new(None).unwrap()), None, 2, 1).unwrap();
        job.set_shader(Some(Shader {
            data: Some(data),
            ..Default::default()
        }));
        job.start(true).unwrap();
        assert_eq!(job.status, ShaderJobStatus::Complete);
        assert_eq!(job.progress, 1.0);
        assert_eq!(job.result_bitmap_data().unwrap(), &[0xFFFF_0000, 0xFF00_FF00]);
        assert_eq!(job.result_byte_array(), vec![0, 0, 255, 255, 0, 255, 0, 255]);
        assert_eq!(job.result_vector().len(), 8);
        assert!((job.result_vector()[2] - 1.0).abs() < 1e-6);
    }

    #[test]
    fn job_invert_and_grayscale_builtins() {
        let make_job = |name: &str| -> ShaderJob {
            let mut data = ShaderData::new(&pbj({
                let mut body = meta_string("name", name);
                body.extend(vec![0xa3, 0x01, 0x04]);
                body.extend(meta_string("channels", "4"));
                body
            }))
            .unwrap();
            {
                let input = &mut data.inputs[0];
                input.set_width(1).unwrap();
                input.set_height(1).unwrap();
                input.set_input(Some(InputData::ByteArray(vec![10, 20, 30, 255]))).unwrap();
            }
            ShaderJob::new(Some(Shader { data: Some(data), ..Default::default() }), None, 1, 1).unwrap()
        };
        let mut invert = make_job("Invert");
        invert.start(true).unwrap();
        // BGRA (10,20,30,255) -> ARGB 0xFF1E_140A; invert RGB
        // gives R=225, G=235, B=245.
        assert_eq!(invert.result_bitmap_data().unwrap(), &[0xFFE1_EBF5]);
        let mut gray = make_job("Grayscale");
        gray.start(true).unwrap();
        assert_eq!(gray.result_bitmap_data().unwrap(), &[0xFF14_1414]);
    }

    #[test]
    fn job_threshold_builtin() {
        let mut data = ShaderData::new(&pbj({
            let mut body = meta_string("name", "threshold");
            body.extend(vec![0xa3, 0x01, 0x04]);
            body.extend(meta_string("channels", "4"));
            body
        }))
        .unwrap();
        {
            let input = &mut data.inputs[0];
            input.set_width(2).unwrap();
            input.set_height(1).unwrap();
            input.set_input(Some(InputData::ByteArray(vec![0, 0, 0, 255, 255, 255, 255, 255]))).unwrap();
        }
        let mut job = ShaderJob::new(Some(Shader { data: Some(data), ..Default::default() }), None, 2, 1).unwrap();
        job.start(true).unwrap();
        assert_eq!(job.result_bitmap_data().unwrap(), &[0xFF00_0000, 0xFF_FFFF_FF]);
    }

    #[test]
    fn job_start_async_records_event() {
        let mut job = ShaderJob::new(None, None, 1, 1).unwrap();
        assert!(matches!(job.start_async(), Err(ShaderError::NullParameter(_))));
        assert_eq!(job.status, ShaderJobStatus::Error);
        assert_eq!(job.events.len(), 1);
        assert_eq!(job.events[0].status, ShaderJobStatus::Error);
    }

    #[test]
    fn job_dimension_and_size_validation() {
        assert!(ShaderJob::new(None, None, -1, 1).is_err());
        let mut job = ShaderJob::new(None, None, 0, 0).unwrap();
        assert!(job.set_width(-2).is_err());
        assert!(job.start(true).is_err());
        // Missing shader is a #2007.
        assert!(matches!(job.start(true), Err(ShaderError::NullParameter(_))));
    }

    #[test]
    fn job_vector_input_and_complete_event() {
        let mut data = ShaderData::new(&pbj({
            let mut body = meta_string("name", "Identity");
            body.extend(vec![0xa3, 0x01, 0x04]);
            body.extend(meta_string("channels", "4"));
            body
        }))
        .unwrap();
        {
            let input = &mut data.inputs[0];
            input.set_width(1).unwrap();
            input.set_height(1).unwrap();
            input.set_input(Some(InputData::Vector(vec![0.0, 0.0, 1.0, 1.0]))).unwrap();
        }
        let mut job = ShaderJob::new(Some(Shader { data: Some(data), ..Default::default() }), None, 1, 1).unwrap();
        job.start(true).unwrap();
        assert_eq!(job.result_bitmap_data().unwrap(), &[0xFFFF_0000]);
        let event = job.complete_event();
        assert_eq!(event.event_type, ShaderEventType::Complete);
        assert_eq!(event.event_type.as_str(), "complete");
        assert_eq!(event.bitmap_data, Some(vec![0xFFFF_0000]));
        assert_eq!(event.vector.as_ref().map(|v| v.len()), Some(4));
    }

    #[test]
    fn job_cancel_only_when_running() {
        let mut job = ShaderJob::new(None, None, 1, 1).unwrap();
        job.cancel();
        assert_eq!(job.status, ShaderJobStatus::Idle);
        assert!(job.events.is_empty());
    }

    #[test]
    fn shader_filter_extensions() {
        let filter = ShaderFilter::new(None);
        assert_eq!(filter.top_extension, 0);
        let mut filter = filter.clone_filter();
        assert!(filter.set_extension(1, 2, 3, 4).is_ok());
        assert_eq!((filter.top_extension, filter.left_extension), (1, 2));
        assert!(filter.set_extension(-1, 0, 0, 0).is_err());
    }

    #[test]
    fn metadata_scalar_types() {
        let parsed = parse_pbj_metadata(&pbj({
            let mut body = meta_int("count", 7);
            body.extend(meta_float("ratio", 0.5));
            body
        }))
        .unwrap();
        assert_eq!(parsed.top_level_get("count"), Some(&MetaValue::Int(7)));
        assert_eq!(parsed.top_level_get("ratio"), Some(&MetaValue::Float(0.5)));
        assert_eq!(parsed.top_level_get("missing"), None);
        assert_eq!(parse_pbj_metadata(&[]), Err(invalid("empty bytecode")));
    }

    #[test]
    fn shader_data_lookup_by_index() {
        let shader = shader_with_input();
        let data = shader.data().unwrap();
        assert_eq!(data.input_by_index(0).map(|input| input.channels), Some(4));
        assert_eq!(data.input_by_index(9), None);
        assert_eq!(data.parameter_by_index(0), None);
    }

    #[test]
    fn shader_input_data_helpers() {
        assert!(InputData::ByteArray(vec![]).is_empty());
        assert_eq!(InputData::Vector(vec![1.0, 2.0]).len(), 2);
        assert_eq!(ShaderScalar::Int(-3).as_f64(), -3.0);
        assert_eq!(ShaderScalar::Bool(true).as_f64(), 1.0);
    }

    #[test]
    fn error_display_numbers() {
        assert!(ShaderError::InvalidParameter(String::new()).to_string().contains("#2004"));
        assert!(ShaderError::WrongType {
            parameter: "gain".into(),
            expected: "float".into(),
        }
        .to_string()
        .contains("#2005"));
        assert!(ShaderError::IndexOutOfBounds("0".into()).to_string().contains("#2006"));
        assert!(ShaderError::NullParameter("shader".into()).to_string().contains("#2007"));
    }

    #[test]
    fn shader_set_data_roundtrip() {
        let data = ShaderData::new(&pbj(meta_string("name", "DoNothing"))).unwrap();
        let mut shader = Shader::new(None).unwrap();
        shader.set_data(Some(data));
        assert_eq!(shader.data().unwrap().name(), Some("DoNothing"));
        assert!(shader.byte_code().is_some());
    }

    #[test]
    fn output_discovery_from_dst_section() {
        let data = ShaderData::new(&pbj({
            let mut body = meta_string("name", "Identity");
            body.extend(vec![0xa1, 0x01, 0x02]);
            body.extend(meta_string("dst", ""));
            body
        }))
        .unwrap();
        assert_eq!(data.outputs.len(), 1);
        assert_eq!(data.outputs[0].name, "dst");
        assert_eq!(data.outputs[0].channels, 4);
    }

    #[test]
    fn job_insufficient_input_pixels_is_2006() {
        let mut data = ShaderData::new(&pbj({
            let mut body = meta_string("name", "Identity");
            body.extend(vec![0xa3, 0x01, 0x04]);
            body.extend(meta_string("channels", "4"));
            body
        }))
        .unwrap();
        {
            let input = &mut data.inputs[0];
            input.set_input(Some(InputData::ByteArray(vec![0, 0, 0, 255]))).unwrap();
        }
        let mut job = ShaderJob::new(Some(Shader { data: Some(data), ..Default::default() }), None, 2, 2).unwrap();
        assert!(matches!(job.start(true), Err(ShaderError::IndexOutOfBounds(_))));
        assert_eq!(job.status, ShaderJobStatus::Error);
    }

    #[test]
    fn shader_width_height_follow_first_input() {
        let data = ShaderData::new(&pbj({
            let mut body = meta_string("name", "Identity");
            body.extend(vec![0xa3, 0x01, 0x04]);
            body.extend(meta_string("channels", "4"));
            body
        }))
        .unwrap();
        let mut data = data;
        data.inputs[0].set_width(640).unwrap();
        data.inputs[0].set_height(480).unwrap();
        let shader = Shader { data: Some(data), ..Default::default() };
        assert_eq!((shader.width(), shader.height()), (640, 480));
    }

    #[test]
    fn job_target_variants() {
        let job = ShaderJob::new(None, Some(JobTarget::BitmapData(vec![0xFF00_0000])), 1, 1).unwrap();
        assert_eq!(job.target, Some(JobTarget::BitmapData(vec![0xFF00_0000])));
        let job = ShaderJob::new(None, Some(JobTarget::Vector(vec![0.0, 1.0])), 1, 1).unwrap();
        assert!(matches!(job.target, Some(JobTarget::Vector(_))));
    }
}
