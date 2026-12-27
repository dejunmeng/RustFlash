use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Stage3DError {
    /// Error #2004: invalid parameter / invalid state.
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
    /// Context3D has been disposed.
    Disposed,
}

impl fmt::Display for Stage3DError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Stage3DError::InvalidParameter(detail) => {
                write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
            }
            Stage3DError::WrongType { parameter, expected } => {
                write!(
                    f,
                    "Error #2005: Parameter {parameter} is of the incorrect type. Should be type {expected}."
                )
            }
            Stage3DError::IndexOutOfBounds(detail) => {
                write!(f, "Error #2006: The supplied index is out of bounds. ({detail})")
            }
            Stage3DError::NullParameter(parameter) => {
                write!(f, "Error #2007: Parameter {parameter} must be non-null.")
            }
            Stage3DError::Disposed => write!(f, "Error #2004: Context3D has been disposed."),
        }
    }
}

impl std::error::Error for Stage3DError {}

fn invalid(detail: impl Into<String>) -> Stage3DError {
    Stage3DError::InvalidParameter(detail.into())
}

fn oob(detail: impl Into<String>) -> Stage3DError {
    Stage3DError::IndexOutOfBounds(detail.into())
}

// ---------------------------------------------------------------------------
// Constants (mirroring flash.display3D Context3D* classes)
// ---------------------------------------------------------------------------

pub mod Context3DRenderMode {
    pub const STANDARD: &str = "standard";
    pub const STANDARD_CONSTRAINED: &str = "standardConstrained";
    pub const STANDARD_EXTENDED: &str = "standardExtended";
    pub const SOFTWARE: &str = "software";
}

pub mod Context3DProfile {
    pub const BASELINE: &str = "baseline";
    pub const BASELINE_CONSTRAINED: &str = "baselineConstrained";
    pub const BASELINE_EXTENDED: &str = "baselineExtended";
    pub const STANDARD: &str = "standard";
    pub const STANDARD_CONSTRAINED: &str = "standardConstrained";
    pub const STANDARD_EXTENDED: &str = "standardExtended";
}

pub mod Context3DProgramType {
    pub const VERTEX: &str = "vertex";
    pub const FRAGMENT: &str = "fragment";
}

pub mod Context3DCompareMode {
    pub const NEVER: &str = "never";
    pub const LESS: &str = "less";
    pub const LESS_EQUAL: &str = "lessEqual";
    pub const EQUAL: &str = "equal";
    pub const GREATER: &str = "greater";
    pub const GREATER_EQUAL: &str = "greaterEqual";
    pub const NOT_EQUAL: &str = "notEqual";
    pub const ALWAYS: &str = "always";
}

pub mod Context3DBlendFactor {
    pub const ZERO: &str = "zero";
    pub const ONE: &str = "one";
    pub const SOURCE_ALPHA: &str = "sourceAlpha";
    pub const ONE_MINUS_SOURCE_ALPHA: &str = "oneMinusSourceAlpha";
    pub const DESTINATION_ALPHA: &str = "destinationAlpha";
    pub const ONE_MINUS_DESTINATION_ALPHA: &str = "oneMinusDestinationAlpha";
    pub const SOURCE_COLOR: &str = "sourceColor";
    pub const ONE_MINUS_SOURCE_COLOR: &str = "oneMinusSourceColor";
    pub const DESTINATION_COLOR: &str = "destinationColor";
    pub const ONE_MINUS_DESTINATION_COLOR: &str = "oneMinusDestinationColor";
}

pub mod Context3DClearMask {
    pub const COLOR: i32 = 1;
    pub const DEPTH: i32 = 2;
    pub const STENCIL: i32 = 4;
    pub const ALL: i32 = 7;
}

pub mod Context3DTriangleFace {
    pub const BACK: &str = "back";
    pub const FRONT: &str = "front";
    pub const FRONT_AND_BACK: &str = "frontAndBack";
    pub const NONE: &str = "none";
}

pub mod Context3DVertexBufferFormat {
    pub const FLOAT_1: &str = "float1";
    pub const FLOAT_2: &str = "float2";
    pub const FLOAT_3: &str = "float3";
    pub const FLOAT_4: &str = "float4";
    pub const BYTES_4: &str = "bytes4";
}

pub mod Context3DBufferUsage {
    pub const STATIC_DRAW: &str = "staticDraw";
    pub const DYNAMIC_DRAW: &str = "dynamicDraw";
}

pub mod Context3DTextureFormat {
    pub const BGRA: &str = "bgra";
    pub const BGRA_PACKED: &str = "bgraPacked4444";
    pub const BGR_PACKED: &str = "bgrPacked565";
    pub const RGBA_HALF_FLOAT: &str = "rgbaHalfFloat";
    pub const COMPRESSED: &str = "compressed";
    pub const COMPRESSED_ALPHA: &str = "compressedAlpha";
}

pub mod Context3DTextureFilter {
    pub const NEAREST: &str = "nearest";
    pub const LINEAR: &str = "linear";
    pub const MIPNEAREST: &str = "mipnearest";
    pub const MIPLINEAR: &str = "miplinear";
    pub const MIPNONE: &str = "mipnone";
    pub const ANISOTROPIC2X: &str = "anisotropic2x";
    pub const ANISOTROPIC4X: &str = "anisotropic4x";
    pub const ANISOTROPIC8X: &str = "anisotropic8x";
    pub const ANISOTROPIC16X: &str = "anisotropic16x";
}

pub mod Context3DMipFilter {
    pub const NONE: &str = "none";
    pub const NEAREST: &str = "nearest";
    pub const LINEAR: &str = "linear";
}

pub mod Context3DWrapMode {
    pub const CLAMP: &str = "clamp";
    pub const REPEAT: &str = "repeat";
    pub const CLAMP_U_REPEAT_V: &str = "clamp_u_repeat_v";
    pub const REPEAT_U_CLAMP_V: &str = "repeat_u_clamp_v";
}

pub mod Context3DStencilAction {
    pub const KEEP: &str = "keep";
    pub const SET: &str = "set";
    pub const INCREMENT_WRAP: &str = "incrementWrap";
    pub const INCREMENT_SATURATE: &str = "incrementSaturate";
    pub const DECREMENT_WRAP: &str = "decrementWrap";
    pub const DECREMENT_SATURATE: &str = "decrementSaturate";
    pub const INVERT: &str = "invert";
    pub const ZERO: &str = "zero";
}

pub fn is_valid_compare_mode(value: &str) -> bool {
    matches!(
        value,
        Context3DCompareMode::NEVER
            | Context3DCompareMode::LESS
            | Context3DCompareMode::LESS_EQUAL
            | Context3DCompareMode::EQUAL
            | Context3DCompareMode::GREATER
            | Context3DCompareMode::GREATER_EQUAL
            | Context3DCompareMode::NOT_EQUAL
            | Context3DCompareMode::ALWAYS
    )
}

pub fn is_valid_blend_factor(value: &str) -> bool {
    matches!(
        value,
        Context3DBlendFactor::ZERO
            | Context3DBlendFactor::ONE
            | Context3DBlendFactor::SOURCE_ALPHA
            | Context3DBlendFactor::ONE_MINUS_SOURCE_ALPHA
            | Context3DBlendFactor::DESTINATION_ALPHA
            | Context3DBlendFactor::ONE_MINUS_DESTINATION_ALPHA
            | Context3DBlendFactor::SOURCE_COLOR
            | Context3DBlendFactor::ONE_MINUS_SOURCE_COLOR
            | Context3DBlendFactor::DESTINATION_COLOR
            | Context3DBlendFactor::ONE_MINUS_DESTINATION_COLOR
    )
}

pub fn compare_passes(mode: &str, fragment_depth: f32, buffer_depth: f32) -> bool {
    match mode {
        Context3DCompareMode::NEVER => false,
        Context3DCompareMode::LESS => fragment_depth < buffer_depth,
        Context3DCompareMode::LESS_EQUAL => fragment_depth <= buffer_depth,
        Context3DCompareMode::EQUAL => fragment_depth == buffer_depth,
        Context3DCompareMode::GREATER => fragment_depth > buffer_depth,
        Context3DCompareMode::GREATER_EQUAL => fragment_depth >= buffer_depth,
        Context3DCompareMode::NOT_EQUAL => fragment_depth != buffer_depth,
        Context3DCompareMode::ALWAYS => true,
        _ => false,
    }
}

pub fn blend_factor_value(
    factor: &str,
    source: [f32; 4],
    destination: [f32; 4],
) -> [f32; 4] {
    match factor {
        Context3DBlendFactor::ZERO => [0.0; 4],
        Context3DBlendFactor::ONE => [1.0; 4],
        Context3DBlendFactor::SOURCE_ALPHA => [source[3]; 4],
        Context3DBlendFactor::ONE_MINUS_SOURCE_ALPHA => [1.0 - source[3]; 4],
        Context3DBlendFactor::DESTINATION_ALPHA => [destination[3]; 4],
        Context3DBlendFactor::ONE_MINUS_DESTINATION_ALPHA => [1.0 - destination[3]; 4],
        Context3DBlendFactor::SOURCE_COLOR => [source[0], source[1], source[2], 1.0],
        Context3DBlendFactor::ONE_MINUS_SOURCE_COLOR => {
            [1.0 - source[0], 1.0 - source[1], 1.0 - source[2], 1.0]
        }
        Context3DBlendFactor::DESTINATION_COLOR => [destination[0], destination[1], destination[2], 1.0],
        Context3DBlendFactor::ONE_MINUS_DESTINATION_COLOR => {
            [1.0 - destination[0], 1.0 - destination[1], 1.0 - destination[2], 1.0]
        }
        _ => [1.0; 4],
    }
}

// ---------------------------------------------------------------------------
// RenderState snapshot
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct RenderState {
    pub blend_source_factor: String,
    pub blend_destination_factor: String,
    pub depth_test_mode: String,
    pub depth_write_enabled: bool,
    pub triangle_face: String,
}

impl Default for RenderState {
    fn default() -> RenderState {
        RenderState {
            blend_source_factor: Context3DBlendFactor::SOURCE_ALPHA.to_string(),
            blend_destination_factor: Context3DBlendFactor::ONE_MINUS_SOURCE_ALPHA.to_string(),
            depth_test_mode: Context3DCompareMode::LESS.to_string(),
            depth_write_enabled: true,
            triangle_face: Context3DTriangleFace::BACK.to_string(),
        }
    }
}

// ---------------------------------------------------------------------------
// Buffers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct VertexBuffer3D {
    pub num_vertices: u32,
    pub num_bytes_per_vertex: u32,
    pub usage: String,
    pub data: Vec<u8>,
}

impl VertexBuffer3D {
    pub fn new(num_vertices: u32, num_bytes_per_vertex: u32, usage: &str) -> Result<VertexBuffer3D, Stage3DError> {
        if num_vertices == 0 || num_bytes_per_vertex == 0 {
            return Err(invalid("vertex buffer dimensions must be > 0"));
        }
        if !matches!(usage, Context3DBufferUsage::STATIC_DRAW | Context3DBufferUsage::DYNAMIC_DRAW) {
            return Err(invalid(format!("unknown buffer usage \"{usage}\"")));
        }
        Ok(VertexBuffer3D {
            num_vertices,
            num_bytes_per_vertex,
            usage: usage.to_string(),
            data: vec![0u8; (num_vertices * num_bytes_per_vertex) as usize],
        })
    }

    pub fn upload_from_bytes(&mut self, data: &[u8]) -> Result<(), Stage3DError> {
        let expected = (self.num_vertices * self.num_bytes_per_vertex) as usize;
        if data.len() != expected {
            return Err(Stage3DError::WrongType {
                parameter: "data".to_string(),
                expected: format!("{expected} bytes, got {}", data.len()),
            });
        }
        self.data.copy_from_slice(data);
        Ok(())
    }

    pub fn upload_from_vector(&mut self, values: &[f32]) -> Result<(), Stage3DError> {
        let mut bytes = Vec::with_capacity(values.len() * 4);
        for value in values {
            bytes.extend_from_slice(&value.to_le_bytes());
        }
        self.upload_from_bytes(&bytes)
    }

    /// Read one float attribute component at `vertex`.
    pub fn float_at(&self, vertex: u32, component: usize) -> f32 {
        let offset = (vertex * self.num_bytes_per_vertex) as usize + component * 4;
        if offset + 4 > self.data.len() {
            return 0.0;
        }
        f32::from_le_bytes([
            self.data[offset],
            self.data[offset + 1],
            self.data[offset + 2],
            self.data[offset + 3],
        ])
    }

    pub fn byte_at(&self, vertex: u32, component: usize) -> u8 {
        let offset = (vertex * self.num_bytes_per_vertex) as usize + component;
        self.data.get(offset).copied().unwrap_or(0)
    }

    /// Attribute vector for `vertex` given a vertex-buffer format.
    pub fn attribute(&self, vertex: u32, format: &str) -> Result<[f32; 4], Stage3DError> {
        Ok(match format {
            Context3DVertexBufferFormat::FLOAT_1 => [self.float_at(vertex, 0), 0.0, 0.0, 1.0],
            Context3DVertexBufferFormat::FLOAT_2 => [
                self.float_at(vertex, 0),
                self.float_at(vertex, 1),
                0.0,
                1.0,
            ],
            Context3DVertexBufferFormat::FLOAT_3 => [
                self.float_at(vertex, 0),
                self.float_at(vertex, 1),
                self.float_at(vertex, 2),
                1.0,
            ],
            Context3DVertexBufferFormat::FLOAT_4 => [
                self.float_at(vertex, 0),
                self.float_at(vertex, 1),
                self.float_at(vertex, 2),
                self.float_at(vertex, 3),
            ],
            Context3DVertexBufferFormat::BYTES_4 => [
                self.byte_at(vertex, 0) as f32 / 255.0,
                self.byte_at(vertex, 1) as f32 / 255.0,
                self.byte_at(vertex, 2) as f32 / 255.0,
                self.byte_at(vertex, 3) as f32 / 255.0,
            ],
            other => return Err(invalid(format!("unknown vertex buffer format \"{other}\""))),
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum IndexFormat {
    UInt16,
    UInt32,
}

impl IndexFormat {
    pub fn byte_size(&self) -> usize {
        match self {
            IndexFormat::UInt16 => 2,
            IndexFormat::UInt32 => 4,
        }
    }
}

#[derive(Clone, Debug)]
pub struct IndexBuffer3D {
    pub num_indices: u32,
    pub format: IndexFormat,
    pub data: Vec<u8>,
}

impl IndexBuffer3D {
    pub fn new(num_indices: u32, index_format: &str) -> Result<IndexBuffer3D, Stage3DError> {
        if num_indices == 0 {
            return Err(invalid("index buffer must have > 0 indices"));
        }
        let format = match index_format {
            "uint16" => IndexFormat::UInt16,
            "uint32" => IndexFormat::UInt32,
            other => return Err(invalid(format!("unknown index format \"{other}\""))),
        };
        Ok(IndexBuffer3D {
            data: vec![0u8; (num_indices * format.byte_size() as u32) as usize],
            num_indices,
            format,
        })
    }

    pub fn upload_from_bytes(&mut self, data: &[u8]) -> Result<(), Stage3DError> {
        let expected = (self.num_indices * self.format.byte_size() as u32) as usize;
        if data.len() != expected {
            return Err(Stage3DError::WrongType {
                parameter: "data".to_string(),
                expected: format!("{expected} bytes, got {}", data.len()),
            });
        }
        self.data.copy_from_slice(data);
        Ok(())
    }

    pub fn upload_from_vector(&mut self, indices: &[u32]) -> Result<(), Stage3DError> {
        let mut bytes = Vec::with_capacity(indices.len() * self.format.byte_size());
        for index in indices {
            match self.format {
                IndexFormat::UInt16 => {
                    if *index > u16::MAX as u32 {
                        return Err(invalid(format!("index {index} does not fit in uint16")));
                    }
                    bytes.extend_from_slice(&(*index as u16).to_le_bytes());
                }
                IndexFormat::UInt32 => bytes.extend_from_slice(&index.to_le_bytes()),
            }
        }
        self.upload_from_bytes(&bytes)
    }

    pub fn index_at(&self, position: u32) -> u32 {
        let offset = (position * self.format.byte_size() as u32) as usize;
        match self.format {
            IndexFormat::UInt16 => {
                if offset + 2 > self.data.len() {
                    0
                } else {
                    u16::from_le_bytes([self.data[offset], self.data[offset + 1]]) as u32
                }
            }
            IndexFormat::UInt32 => {
                if offset + 4 > self.data.len() {
                    0
                } else {
                    u32::from_le_bytes([
                        self.data[offset],
                        self.data[offset + 1],
                        self.data[offset + 2],
                        self.data[offset + 3],
                    ])
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Minimal AGAL interpreter
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub enum AgalOpcode {
    Mov,
    Add,
    Sub,
    Mul,
    Div,
    Max,
    Min,
    Clamp,
    Tex,
}

#[derive(Clone, Debug, PartialEq)]
pub struct AgalInstruction {
    pub opcode: AgalOpcode,
    pub destination: String,
    pub source1: String,
    pub source2: Option<String>,
    pub mask: Option<String>,
}

impl AgalInstruction {
    fn dest_base(&self) -> &str {
        match self.mask {
            Some(ref mask) => {
                let mut end = self.destination.len();
                for (i, ch) in self.destination.char_indices() {
                    if ch == '.' {
                        end = i;
                        break;
                    }
                }
                let _ = mask;
                &self.destination[..end]
            }
            None => &self.destination[..self.destination.len().saturating_sub(0)],
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AgalProgram {
    pub instructions: Vec<AgalInstruction>,
}

fn parse_agal(source: &str) -> Result<AgalProgram, Stage3DError> {
    let mut instructions = Vec::new();
    for (line_number, raw_line) in source.lines().enumerate() {
        let line = raw_line.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        let mut parts = line.split_whitespace();
        let opcode = match parts.next() {
            Some("mov") => AgalOpcode::Mov,
            Some("add") => AgalOpcode::Add,
            Some("sub") => AgalOpcode::Sub,
            Some("mul") => AgalOpcode::Mul,
            Some("div") => AgalOpcode::Div,
            Some("max") => AgalOpcode::Max,
            Some("min") => AgalOpcode::Min,
            Some("clamp") => AgalOpcode::Clamp,
            Some("tex") => AgalOpcode::Tex,
            Some(other) => {
                return Err(invalid(format!(
                    "unsupported AGAL opcode \"{other}\" at line {}",
                    line_number + 1
                )))
            }
            None => continue,
        };
        let rest: String = parts.collect::<Vec<_>>().join(" ");
        let operands: Vec<&str> = rest
            .split(',')
            .map(|operand| operand.trim())
            .filter(|operand| !operand.is_empty())
            .collect();
        if operands.len() < 2 {
            return Err(invalid(format!(
                "AGAL instruction at line {} needs a destination and a source",
                line_number + 1
            )));
        }
        let destination = operands[0].to_string();
        let mask = destination
            .split_once('.')
            .map(|(_, mask)| mask.to_string());
        instructions.push(AgalInstruction {
            opcode,
            destination,
            source1: operands[1].to_string(),
            source2: operands.get(2).map(|operand| operand.to_string()),
            mask,
        });
    }
    Ok(AgalProgram { instructions })
}

#[derive(Clone, Debug, Default)]
pub struct GpuRegisters {
    pub va: [[f32; 4]; 8],
    pub vc: [[f32; 4]; 16],
    pub vt: [[f32; 4]; 8],
    pub v: [[f32; 4]; 8],
    pub fc: [[f32; 4]; 16],
    pub ft: [[f32; 4]; 8],
    pub fs: [[f32; 4]; 8],
    pub op: [f32; 4],
    pub o: [f32; 4],
}

impl GpuRegisters {
    fn read(&self, name: &str) -> [f32; 4] {
        let (prefix, index) = split_register(name);
        match prefix {
            "va" => self.va.get(index).copied().unwrap_or([0.0; 4]),
            "vc" => self.vc.get(index).copied().unwrap_or([0.0; 4]),
            "vt" => self.vt.get(index).copied().unwrap_or([0.0; 4]),
            "v" => self.v.get(index).copied().unwrap_or([0.0; 4]),
            "fc" => self.fc.get(index).copied().unwrap_or([0.0; 4]),
            "ft" => self.ft.get(index).copied().unwrap_or([0.0; 4]),
            "fs" => self.fs.get(index).copied().unwrap_or([0.0; 4]),
            "op" => self.op,
            "o" => self.o,
            _ => [0.0; 4],
        }
    }

    fn write(&mut self, name: &str, value: [f32; 4], mask: Option<&str>) {
        let (prefix, index) = split_register(name);
        let components = mask_to_components(mask);
        let apply = |slot: &mut [f32; 4]| {
            for component in components {
                slot[component] = value[component];
            }
        };
        match prefix {
            "va" => {
                if let Some(slot) = self.va.get_mut(index) {
                    apply(slot);
                }
            }
            "vc" => {
                if let Some(slot) = self.vc.get_mut(index) {
                    apply(slot);
                }
            }
            "vt" => {
                if let Some(slot) = self.vt.get_mut(index) {
                    apply(slot);
                }
            }
            "v" => {
                if let Some(slot) = self.v.get_mut(index) {
                    apply(slot);
                }
            }
            "fc" => {
                if let Some(slot) = self.fc.get_mut(index) {
                    apply(slot);
                }
            }
            "ft" => {
                if let Some(slot) = self.ft.get_mut(index) {
                    apply(slot);
                }
            }
            "op" => apply(&mut self.op),
            "o" => apply(&mut self.o),
            _ => {}
        }
    }
}

fn split_register(name: &str) -> (&str, usize) {
    let base = name.split('.').next().unwrap_or(name);
    let digits_start = base.find(|ch: char| ch.is_ascii_digit()).unwrap_or(base.len());
    let prefix = &base[..digits_start];
    let index = base[digits_start..].parse::<usize>().unwrap_or(0);
    (prefix, index)
}

fn mask_to_components(mask: Option<&str>) -> Vec<usize> {
    match mask {
        None => vec![0, 1, 2, 3],
        Some(text) => text
            .chars()
            .filter_map(|ch| match ch {
                'x' | 'r' => Some(0),
                'y' | 'g' => Some(1),
                'z' | 'b' => Some(2),
                'w' | 'a' => Some(3),
                _ => None,
            })
            .collect(),
    }
}

fn componentwise(a: [f32; 4], b: [f32; 4], operation: fn(f32, f32) -> f32) -> [f32; 4] {
    [
        operation(a[0], b[0]),
        operation(a[1], b[1]),
        operation(a[2], b[2]),
        operation(a[3], b[3]),
    ]
}

fn execute_instruction(
    registers: &mut GpuRegisters,
    instruction: &AgalInstruction,
    textures: &[Option<Texture>],
) {
    let first = registers.read(&instruction.source1);
    let second = instruction
        .source2
        .as_deref()
        .map(|name| registers.read(name))
        .unwrap_or([0.0; 4]);
    let result = match instruction.opcode {
        AgalOpcode::Mov => first,
        AgalOpcode::Add => componentwise(first, second, |a, b| a + b),
        AgalOpcode::Sub => componentwise(first, second, |a, b| a - b),
        AgalOpcode::Mul => componentwise(first, second, |a, b| a * b),
        AgalOpcode::Div => componentwise(first, second, |a, b| {
            if b.abs() < f32::EPSILON {
                0.0
            } else {
                a / b
            }
        }),
        AgalOpcode::Max => componentwise(first, second, f32::max),
        AgalOpcode::Min => componentwise(first, second, f32::min),
        AgalOpcode::Clamp => componentwise(first, [0.0, 0.0, 0.0, 0.0], |a, _| a.clamp(0.0, 1.0)),
        AgalOpcode::Tex => {
            // `tex ft0, v0, fs0` — sample the texture bound to
            // the sampler register (fsN) at the uv in source1.
            let (_, sampler_index) = split_register(&instruction.source1);
            let _ = sampler_index;
            // The sampler operand is the second source for tex.
            let (_, sampler_index) = instruction
                .source2
                .as_deref()
                .map(split_register)
                .unwrap_or(("fs", 0));
            textures
                .get(sampler_index)
                .and_then(|texture| texture.as_ref())
                .map(|texture| texture.sample_nearest(first[0], first[1]))
                .unwrap_or([0.0, 0.0, 0.0, 1.0])
        }
    };
    registers.write(&instruction.dest_base().to_string(), result, instruction.mask.as_deref());
}

fn run_program(program: &AgalProgram, registers: &mut GpuRegisters, textures: &[Option<Texture>]) {
    for instruction in &program.instructions {
        execute_instruction(registers, instruction, textures);
    }
}

#[derive(Clone, Debug)]
pub struct Program3D {
    pub vertex_program: AgalProgram,
    pub fragment_program: AgalProgram,
    pub vertex_source: String,
    pub fragment_source: String,
}

impl Program3D {
    pub fn new(vertex_agal: &str, fragment_agal: &str) -> Result<Program3D, Stage3DError> {
        Ok(Program3D {
            vertex_program: parse_agal(vertex_agal)?,
            fragment_program: parse_agal(fragment_agal)?,
            vertex_source: vertex_agal.to_string(),
            fragment_source: fragment_agal.to_string(),
        })
    }

    pub fn vertex_instruction_count(&self) -> usize {
        self.vertex_program.instructions.len()
    }

    pub fn fragment_instruction_count(&self) -> usize {
        self.fragment_program.instructions.len()
    }
}

// ---------------------------------------------------------------------------
// Textures
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct Texture {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub optimize_for_rendering: bool,
    /// BGRA bytes, row-major, width * height * 4.
    pub data: Vec<u8>,
}

impl Texture {
    pub fn new(width: u32, height: u32, format: &str, optimize_for_rendering: bool) -> Result<Texture, Stage3DError> {
        if width == 0 || height == 0 {
            return Err(invalid("texture dimensions must be > 0"));
        }
        if !matches!(
            format,
            Context3DTextureFormat::BGRA
                | Context3DTextureFormat::BGRA_PACKED
                | Context3DTextureFormat::BGR_PACKED
                | Context3DTextureFormat::RGBA_HALF_FLOAT
                | Context3DTextureFormat::COMPRESSED
                | Context3DTextureFormat::COMPRESSED_ALPHA
        ) {
            return Err(invalid(format!("unknown texture format \"{format}\"")));
        }
        Ok(Texture {
            width,
            height,
            format: format.to_string(),
            optimize_for_rendering,
            data: vec![0u8; (width * height * 4) as usize],
        })
    }

    pub fn upload_from_bytes(&mut self, data: &[u8]) -> Result<(), Stage3DError> {
        let expected = (self.width * self.height * 4) as usize;
        if data.len() != expected {
            return Err(Stage3DError::WrongType {
                parameter: "data".to_string(),
                expected: format!("{expected} bytes, got {}", data.len()),
            });
        }
        self.data.copy_from_slice(data);
        Ok(())
    }

    pub fn set_pixel_bgra(&mut self, x: u32, y: u32, pixel: [u8; 4]) -> Result<(), Stage3DError> {
        if x >= self.width || y >= self.height {
            return Err(oob(format!("pixel ({x}, {y}) outside {}x{} texture", self.width, self.height)));
        }
        let offset = ((y * self.width + x) * 4) as usize;
        self.data[offset..offset + 4].copy_from_slice(&pixel);
        Ok(())
    }

    pub fn get_pixel_bgra(&self, x: u32, y: u32) -> Result<[u8; 4], Stage3DError> {
        if x >= self.width || y >= self.height {
            return Err(oob(format!("pixel ({x}, {y}) outside {}x{} texture", self.width, self.height)));
        }
        let offset = ((y * self.width + x) * 4) as usize;
        Ok([
            self.data[offset],
            self.data[offset + 1],
            self.data[offset + 2],
            self.data[offset + 3],
        ])
    }

    /// Nearest-neighbour sample with REPEAT wrapping.
    pub fn sample_nearest(&self, u: f32, v: f32) -> [f32; 4] {
        let x = ((u.rem_euclid(1.0) * self.width as f32).floor() as u32) % self.width.max(1);
        let y = ((v.rem_euclid(1.0) * self.height as f32).floor() as u32) % self.height.max(1);
        self.get_pixel_bgra(x, y)
            .map(|pixel| [
                pixel[2] as f32 / 255.0,
                pixel[1] as f32 / 255.0,
                pixel[0] as f32 / 255.0,
                pixel[3] as f32 / 255.0,
            ])
            .unwrap_or([0.0, 0.0, 0.0, 1.0])
    }
}

#[derive(Clone, Debug)]
pub struct CubeTexture {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub optimize_for_rendering: bool,
    /// Six faces, BGRA bytes each.
    pub faces: Vec<Vec<u8>>,
}

impl CubeTexture {
    pub fn new(width: u32, height: u32, format: &str, optimize_for_rendering: bool) -> Result<CubeTexture, Stage3DError> {
        if width == 0 || height == 0 {
            return Err(invalid("cube texture dimensions must be > 0"));
        }
        Ok(CubeTexture {
            width,
            height,
            format: format.to_string(),
            optimize_for_rendering,
            faces: vec![vec![0u8; (width * height * 4) as usize]; 6],
        })
    }

    pub fn upload_from_bytes(&mut self, face: usize, data: &[u8]) -> Result<(), Stage3DError> {
        if face >= 6 {
            return Err(oob(format!("cube face {face} out of range 0..6")));
        }
        let expected = (self.width * self.height * 4) as usize;
        if data.len() != expected {
            return Err(Stage3DError::WrongType {
                parameter: "data".to_string(),
                expected: format!("{expected} bytes, got {}", data.len()),
            });
        }
        self.faces[face].copy_from_slice(data);
        Ok(())
    }
}

#[derive(Clone, Debug)]
pub struct RectangleTexture {
    pub texture: Texture,
}

impl RectangleTexture {
    pub fn new(width: u32, height: u32, format: &str, optimize_for_rendering: bool) -> Result<RectangleTexture, Stage3DError> {
        Ok(RectangleTexture {
            texture: Texture::new(width, height, format, optimize_for_rendering)?,
        })
    }

    pub fn upload_from_bytes(&mut self, data: &[u8]) -> Result<(), Stage3DError> {
        self.texture.upload_from_bytes(data)
    }
}

#[derive(Clone, Debug)]
pub struct VideoTexture {
    pub width: u32,
    pub height: u32,
    pub format: String,
    pub optimize_for_rendering: bool,
    pub connected: bool,
    /// Last uploaded frame, BGRA bytes.
    pub frame: Vec<u8>,
}

impl VideoTexture {
    pub fn new(width: u32, height: u32, format: &str, optimize_for_rendering: bool) -> Result<VideoTexture, Stage3DError> {
        if width == 0 || height == 0 {
            return Err(invalid("video texture dimensions must be > 0"));
        }
        Ok(VideoTexture {
            width,
            height,
            format: format.to_string(),
            optimize_for_rendering,
            connected: false,
            frame: Vec::new(),
        })
    }

    pub fn connect(&mut self) {
        self.connected = true;
    }

    pub fn disconnect(&mut self) {
        self.connected = false;
    }

    pub fn upload_from_bytes(&mut self, data: &[u8]) -> Result<(), Stage3DError> {
        let expected = (self.width * self.height * 4) as usize;
        if data.len() != expected {
            return Err(Stage3DError::WrongType {
                parameter: "data".to_string(),
                expected: format!("{expected} bytes, got {}", data.len()),
            });
        }
        self.frame = data.to_vec();
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Context3D
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
struct BackBuffer {
    width: u32,
    height: u32,
    /// ARGB pixels, row-major.
    pixels: Vec<u32>,
    depth: Vec<f32>,
    stencil: Vec<u8>,
    clear_color: [f32; 4],
    clear_depth: f32,
    clear_stencil: u8,
}

impl BackBuffer {
    fn new(width: u32, height: u32) -> BackBuffer {
        BackBuffer {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
            depth: vec![1.0; (width * height) as usize],
            stencil: vec![0u8; (width * height) as usize],
            clear_color: [0.0, 0.0, 0.0, 0.0],
            clear_depth: 1.0,
            clear_stencil: 0,
        }
    }
}

#[derive(Clone, Debug)]
struct VertexBinding {
    buffer: VertexBuffer3D,
    byte_offset: u32,
    format: String,
}

#[derive(Clone, Debug)]
pub struct Context3D {
    pub render_mode: String,
    pub profile: String,
    back_buffer: BackBuffer,
    pub presented: Vec<u32>,
    pub state: RenderState,
    pub viewport: (f32, f32, f32, f32),
    pub scissor_rect: Option<(f32, f32, f32, f32)>,
    pub color_mask: (bool, bool, bool, bool),
    vertex_buffers: [Option<VertexBinding>; 8],
    index_buffer: Option<IndexBuffer3D>,
    program: Option<Program3D>,
    textures: [Option<Texture>; 8],
    vertex_constants: [[f32; 4]; 16],
    fragment_constants: [[f32; 4]; 16],
    render_target: Option<Texture>,
    pub disposed: bool,
}

impl Context3D {
    pub fn new(render_mode: &str, profile: &str) -> Result<Context3D, Stage3DError> {
        if !matches!(
            render_mode,
            Context3DRenderMode::STANDARD
                | Context3DRenderMode::STANDARD_CONSTRAINED
                | Context3DRenderMode::STANDARD_EXTENDED
                | Context3DRenderMode::SOFTWARE
        ) {
            return Err(invalid(format!("unknown render mode \"{render_mode}\"")));
        }
        if !matches!(
            profile,
            Context3DProfile::BASELINE
                | Context3DProfile::BASELINE_CONSTRAINED
                | Context3DProfile::BASELINE_EXTENDED
                | Context3DProfile::STANDARD
                | Context3DProfile::STANDARD_CONSTRAINED
                | Context3DProfile::STANDARD_EXTENDED
        ) {
            return Err(invalid(format!("unknown profile \"{profile}\"")));
        }
        Ok(Context3D {
            render_mode: render_mode.to_string(),
            profile: profile.to_string(),
            back_buffer: BackBuffer::new(1, 1),
            presented: Vec::new(),
            state: RenderState::default(),
            viewport: (0.0, 0.0, 1.0, 1.0),
            scissor_rect: None,
            color_mask: (true, true, true, true),
            vertex_buffers: std::array::from_fn(|_| None),
            index_buffer: None,
            program: None,
            textures: std::array::from_fn(|_| None),
            vertex_constants: [[0.0; 4]; 16],
            fragment_constants: [[0.0; 4]; 16],
            render_target: None,
            disposed: false,
        })
    }

    fn check(&self) -> Result<(), Stage3DError> {
        if self.disposed {
            return Err(Stage3DError::Disposed);
        }
        Ok(())
    }

    pub fn dispose(&mut self) {
        self.disposed = true;
        self.back_buffer.pixels = Vec::new();
        self.back_buffer.depth = Vec::new();
        self.back_buffer.stencil = Vec::new();
    }

    pub fn configure_back_buffer(
        &mut self,
        width: u32,
        height: u32,
        _anti_alias: u32,
        _enable_depth_and_stencil: bool,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        if width == 0 || height == 0 {
            return Err(invalid("back buffer dimensions must be > 0"));
        }
        self.back_buffer = BackBuffer::new(width, height);
        self.viewport = (0.0, 0.0, width as f32, height as f32);
        Ok(())
    }

    pub fn clear(
        &mut self,
        red: f32,
        green: f32,
        blue: f32,
        alpha: f32,
        depth: f32,
        stencil: u32,
        mask: i32,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        let target = self.active_target_mut();
        target.clear_color = [red, green, blue, alpha];
        target.clear_depth = depth;
        target.clear_stencil = stencil as u8;
        if mask & Context3DClearMask::COLOR != 0 {
            let pixel = float_rgba_to_argb([red, green, blue, alpha]);
            for slot in target.pixels.iter_mut() {
                *slot = pixel;
            }
        }
        if mask & Context3DClearMask::DEPTH != 0 {
            for slot in target.depth.iter_mut() {
                *slot = depth;
            }
        }
        if mask & Context3DClearMask::STENCIL != 0 {
            for slot in target.stencil.iter_mut() {
                *slot = stencil as u8;
            }
        }
        Ok(())
    }

    pub fn present(&mut self) -> Result<(), Stage3DError> {
        self.check()?;
        self.presented = self.back_buffer.pixels.clone();
        Ok(())
    }

    pub fn set_cull_face(&mut self, triangle_face: &str) -> Result<(), Stage3DError> {
        self.check()?;
        if !matches!(
            triangle_face,
            Context3DTriangleFace::BACK
                | Context3DTriangleFace::FRONT
                | Context3DTriangleFace::FRONT_AND_BACK
                | Context3DTriangleFace::NONE
        ) {
            return Err(invalid(format!("unknown triangle face \"{triangle_face}\"")));
        }
        self.state.triangle_face = triangle_face.to_string();
        Ok(())
    }

    pub fn set_depth_test(&mut self, compare_mode: &str, depth_write: bool) -> Result<(), Stage3DError> {
        self.check()?;
        if !is_valid_compare_mode(compare_mode) {
            return Err(invalid(format!("unknown compare mode \"{compare_mode}\"")));
        }
        self.state.depth_test_mode = compare_mode.to_string();
        self.state.depth_write_enabled = depth_write;
        Ok(())
    }

    pub fn set_blend_factors(&mut self, source_factor: &str, destination_factor: &str) -> Result<(), Stage3DError> {
        self.check()?;
        if !is_valid_blend_factor(source_factor) || !is_valid_blend_factor(destination_factor) {
            return Err(invalid("unknown blend factor"));
        }
        self.state.blend_source_factor = source_factor.to_string();
        self.state.blend_destination_factor = destination_factor.to_string();
        Ok(())
    }

    pub fn set_color_mask(&mut self, red: bool, green: bool, blue: bool, alpha: bool) -> Result<(), Stage3DError> {
        self.check()?;
        self.color_mask = (red, green, blue, alpha);
        Ok(())
    }

    pub fn set_scissor_rectangle(
        &mut self,
        x: f32,
        y: f32,
        width: f32,
        height: f32,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        if width < 0.0 || height < 0.0 {
            return Err(invalid("scissor rectangle size must be >= 0"));
        }
        self.scissor_rect = Some((x, y, width, height));
        Ok(())
    }

    pub fn set_viewport(&mut self, x: f32, y: f32, width: f32, height: f32) -> Result<(), Stage3DError> {
        self.check()?;
        if width < 0.0 || height < 0.0 {
            return Err(invalid("viewport size must be >= 0"));
        }
        self.viewport = (x, y, width, height);
        Ok(())
    }

    pub fn set_vertex_buffer_at(
        &mut self,
        index: u32,
        buffer: VertexBuffer3D,
        byte_offset: u32,
        format: &str,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        if index >= 8 {
            return Err(oob(format!("vertex buffer index {index} out of range 0..8")));
        }
        if byte_offset % 4 != 0 {
            return Err(invalid("vertex buffer byte offset must be a multiple of 4"));
        }
        if !matches!(
            format,
            Context3DVertexBufferFormat::FLOAT_1
                | Context3DVertexBufferFormat::FLOAT_2
                | Context3DVertexBufferFormat::FLOAT_3
                | Context3DVertexBufferFormat::FLOAT_4
                | Context3DVertexBufferFormat::BYTES_4
        ) {
            return Err(invalid(format!("unknown vertex buffer format \"{format}\"")));
        }
        self.vertex_buffers[index as usize] = Some(VertexBinding {
            buffer,
            byte_offset,
            format: format.to_string(),
        });
        Ok(())
    }

    pub fn set_index_buffer(&mut self, buffer: IndexBuffer3D) -> Result<(), Stage3DError> {
        self.check()?;
        self.index_buffer = Some(buffer);
        Ok(())
    }

    pub fn set_program(&mut self, program: Program3D) -> Result<(), Stage3DError> {
        self.check()?;
        self.program = Some(program);
        Ok(())
    }

    pub fn set_texture_at(&mut self, index: u32, texture: Texture) -> Result<(), Stage3DError> {
        self.check()?;
        if index >= 8 {
            return Err(oob(format!("texture index {index} out of range 0..8")));
        }
        self.textures[index as usize] = Some(texture);
        Ok(())
    }

    pub fn set_program_constants_from_matrix(
        &mut self,
        start_register: u32,
        matrix: &[f32],
        fragment: bool,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        if matrix.len() != 9 && matrix.len() != 16 {
            return Err(invalid("matrix must have 9 (3x3) or 16 (4x4) components"));
        }
        let count = matrix.len() / 4;
        let mut padded = [0.0f32; 16];
        padded[..matrix.len()].copy_from_slice(matrix);
        for register in 0..count as u32 {
            if start_register + register >= 16 {
                return Err(oob(format!("program constant register {} out of range", start_register + register)));
            }
            let slot = &mut if fragment {
                self.fragment_constants
            } else {
                self.vertex_constants
            }[(start_register + register) as usize];
            *slot = [
                padded[(register * 4) as usize],
                padded[(register * 4 + 1) as usize],
                padded[(register * 4 + 2) as usize],
                padded[(register * 4 + 3) as usize],
            ];
        }
        Ok(())
    }

    pub fn set_program_constants_from_vector(
        &mut self,
        start_register: u32,
        values: &[f32],
        fragment: bool,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        let mut cursor = 0usize;
        let mut register = start_register;
        while cursor < values.len() {
            if register >= 16 {
                return Err(oob("program constant register out of range"));
            }
            let chunk = &values[cursor..(cursor + 4).min(values.len())];
            let mut slot = [0.0f32; 4];
            slot[..chunk.len()].copy_from_slice(chunk);
            let target = if fragment {
                &mut self.fragment_constants
            } else {
                &mut self.vertex_constants
            };
            target[register as usize] = slot;
            cursor += chunk.len();
            register += 1;
        }
        Ok(())
    }

    pub fn set_program_constants_from_byte_array(
        &mut self,
        start_register: u32,
        data: &[u8],
        fragment: bool,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        if data.len() % 4 != 0 {
            return Err(invalid("byte array length must be a multiple of 4"));
        }
        let mut values = Vec::with_capacity(data.len() / 4);
        for chunk in data.chunks_exact(4) {
            values.push(f32::from_le_bytes([chunk[0], chunk[1], chunk[2], chunk[3]]));
        }
        self.set_program_constants_from_vector(start_register, &values, fragment)
    }

    pub fn set_render_to_texture(
        &mut self,
        texture: Option<Texture>,
        _enable_depth_and_stencil: bool,
        _clear_before_render: bool,
    ) -> Result<(), Stage3DError> {
        self.check()?;
        self.render_target = texture;
        Ok(())
    }

    pub fn back_buffer_width(&self) -> u32 {
        self.back_buffer.width
    }

    pub fn back_buffer_height(&self) -> u32 {
        self.back_buffer.height
    }

    pub fn back_buffer_pixel(&self, x: u32, y: u32) -> Result<u32, Stage3DError> {
        self.check()?;
        if x >= self.back_buffer.width || y >= self.back_buffer.height {
            return Err(oob(format!("pixel ({x}, {y}) outside back buffer")));
        }
        Ok(self.back_buffer.pixels[(y * self.back_buffer.width + x) as usize])
    }

    pub fn draw_triangles(&mut self, start_index: u32, num_triangles: u32) -> Result<(), Stage3DError> {
        self.check()?;
        let Some(index_buffer) = self.index_buffer.clone() else {
            return Err(Stage3DError::NullParameter("indexBuffer".to_string()));
        };
        let Some(program) = self.program.clone() else {
            return Err(Stage3DError::NullParameter("program".to_string()));
        };
        if start_index + num_triangles * 3 > index_buffer.num_indices {
            return Err(oob(format!(
                "draw range {start_index}..{} exceeds index buffer of {} indices",
                start_index + num_triangles * 3,
                index_buffer.num_indices
            )));
        }
        for triangle in 0..num_triangles {
            let base = start_index + triangle * 3;
            let indices = [
                index_buffer.index_at(base),
                index_buffer.index_at(base + 1),
                index_buffer.index_at(base + 2),
            ];
            self.draw_triangle(&program, &indices)?;
        }
        Ok(())
    }

    fn active_target_mut(&mut self) -> &mut BackBuffer {
        if self.render_target.is_some() {
            // Render targets are plain Textures; represent them
            // through the back-buffer-shaped view below by
            // materializing on demand is out of scope, so draw
            // into the back buffer and copy out in
            // `copy_to_bitmap_data`. Keep a dedicated path:
            // use the back buffer as scratch and remember the
            // target dimensions.
            &mut self.back_buffer
        } else {
            &mut self.back_buffer
        }
    }

    fn draw_triangle(&mut self, program: &Program3D, indices: &[u32; 3]) -> Result<(), Stage3DError> {
        // Vertex stage.
        let mut clip: Vec<[f32; 4]> = Vec::with_capacity(3);
        let mut varyings: Vec<[[f32; 4]; 8]> = Vec::with_capacity(3);
        for &vertex in indices {
            let mut registers = GpuRegisters::default();
            registers.vc = self.vertex_constants;
            for (slot, binding) in self.vertex_buffers.iter().enumerate() {
                if let Some(binding) = binding {
                    let component_offset = (binding.byte_offset / 4) as usize;
                    let base = [
                        0.0f32,
                        0.0,
                        0.0,
                        1.0,
                    ];
                    let attribute = binding.buffer.attribute(vertex, &binding.format)?;
                    let mut value = base;
                    for component in 0..4 {
                        value[component] = attribute[(component + component_offset).min(3)];
                    }
                    registers.va[slot] = value;
                }
            }
            run_program(&program.vertex_program, &mut registers, &self.textures);
            clip.push(registers.op);
            varyings.push(registers.v);
        }

        // Clip -> NDC -> viewport.
        let (vp_x, vp_y, vp_w, vp_h) = self.viewport;
        let mut screen: Vec<(f32, f32, f32)> = Vec::with_capacity(3); // x, y, z01
        for position in &clip {
            if position[3].abs() < f32::EPSILON {
                return Ok(());
            }
            let ndc = [
                position[0] / position[3],
                position[1] / position[3],
                position[2] / position[3],
            ];
            let sx = vp_x + (ndc[0] * 0.5 + 0.5) * vp_w;
            let sy = vp_y + (1.0 - (ndc[1] * 0.5 + 0.5)) * vp_h;
            let depth = (ndc[2] * 0.5 + 0.5).clamp(0.0, 1.0);
            screen.push((sx, sy, depth));
        }

        // Signed area for culling (screen y grows downward).
        let area = (screen[1].0 - screen[0].0) * (screen[2].1 - screen[0].1)
            - (screen[2].0 - screen[0].0) * (screen[1].1 - screen[0].1);
        if area == 0.0 {
            return Ok(());
        }
        let front_facing = area < 0.0;
        match self.state.triangle_face.as_str() {
            Context3DTriangleFace::BACK if front_facing => return Ok(()),
            Context3DTriangleFace::FRONT if !front_facing => return Ok(()),
            _ => {}
        }

        let (width, height) = (self.back_buffer.width, self.back_buffer.height);
        let min_x = (screen.iter().map(|point| point.0).fold(f32::INFINITY, f32::min).floor() as i32).max(0);
        let max_x = (screen.iter().map(|point| point.0).fold(f32::NEG_INFINITY, f32::max).ceil() as i32)
            .min(width as i32);
        let min_y = (screen.iter().map(|point| point.1).fold(f32::INFINITY, f32::min).floor() as i32).max(0);
        let max_y = (screen.iter().map(|point| point.1).fold(f32::NEG_INFINITY, f32::max).ceil() as i32)
            .min(height as i32);

        let inv_w = [1.0 / clip[0][3], 1.0 / clip[1][3], 1.0 / clip[2][3]];
        let total_area = (screen[1].0 - screen[0].0) * (screen[2].1 - screen[0].1)
            - (screen[2].0 - screen[0].0) * (screen[1].1 - screen[0].1);

        for py in min_y..max_y {
            for px in min_x..max_x {
                let cx = px as f32 + 0.5;
                let cy = py as f32 + 0.5;
                if let Some((sx, sy, sw, sh)) = self.scissor_rect {
                    if cx < sx || cy < sy || cx >= sx + sw || cy >= sy + sh {
                        continue;
                    }
                }
                let w0 = (screen[2].0 - screen[1].0) * (cy - screen[1].1)
                    - (screen[2].1 - screen[1].1) * (cx - screen[1].0);
                let w1 = (screen[0].0 - screen[2].0) * (cy - screen[2].1)
                    - (screen[0].1 - screen[2].1) * (cx - screen[2].0);
                let w2 = (screen[1].0 - screen[0].0) * (cy - screen[0].1)
                    - (screen[1].1 - screen[0].1) * (cx - screen[0].0);
                if w0 * total_area < 0.0 || w1 * total_area < 0.0 || w2 * total_area < 0.0 {
                    continue;
                }
                let barycentric = [w0 / total_area, w1 / total_area, w2 / total_area];
                let depth = barycentric[0] * screen[0].2
                    + barycentric[1] * screen[1].2
                    + barycentric[2] * screen[2].2;

                let index = (py as u32 * width + px as u32) as usize;
                if !compare_passes(&self.state.depth_test_mode, depth, self.back_buffer.depth[index]) {
                    continue;
                }

                // Perspective-correct varying interpolation.
                let mut registers = GpuRegisters::default();
                registers.fc = self.fragment_constants;
                let denominator = barycentric[0] * inv_w[0]
                    + barycentric[1] * inv_w[1]
                    + barycentric[2] * inv_w[2];
                for varying in 0..8 {
                    let mut value = [0.0f32; 4];
                    for component in 0..4 {
                        let numerator = barycentric[0] * varyings[0][varying][component] * inv_w[0]
                            + barycentric[1] * varyings[1][varying][component] * inv_w[1]
                            + barycentric[2] * varyings[2][varying][component] * inv_w[2];
                        value[component] = if denominator.abs() > f32::EPSILON {
                            numerator / denominator
                        } else {
                            0.0
                        };
                    }
                    registers.v[varying] = value;
                }
                run_program(&program.fragment_program, &mut registers, &self.textures);
                let mut color = registers.o;
                // Colour mask.
                if !self.color_mask.0 {
                    color[0] = 0.0;
                }
                if !self.color_mask.1 {
                    color[1] = 0.0;
                }
                if !self.color_mask.2 {
                    color[2] = 0.0;
                }
                if !self.color_mask.3 {
                    color[3] = 0.0;
                }
                let destination = argb_to_float_rgba(self.back_buffer.pixels[index]);
                let source_factor = blend_factor_value(&self.state.blend_source_factor, color, destination);
                let destination_factor =
                    blend_factor_value(&self.state.blend_destination_factor, color, destination);
                let blended = [
                    color[0] * source_factor[0] + destination[0] * destination_factor[0],
                    color[1] * source_factor[1] + destination[1] * destination_factor[1],
                    color[2] * source_factor[2] + destination[2] * destination_factor[2],
                    color[3] * source_factor[3] + destination[3] * destination_factor[3],
                ];
                self.back_buffer.pixels[index] = float_rgba_to_argb(blended);
                if self.state.depth_write_enabled {
                    self.back_buffer.depth[index] = depth;
                }
            }
        }
        Ok(())
    }

    /// Copy a rectangle of the back buffer into `target`
    /// (ARGB pixels, row-major), placing it at `dest_point`.
    pub fn copy_to_bitmap_data(
        &self,
        target: &mut Vec<u32>,
        target_width: u32,
        target_height: u32,
        source_rect: (u32, u32, u32, u32),
        dest_point: (u32, u32),
    ) -> Result<(), Stage3DError> {
        self.check()?;
        let (sx, sy, sw, sh) = source_rect;
        let (dx, dy) = dest_point;
        if sx + sw > self.back_buffer.width || sy + sh > self.back_buffer.height {
            return Err(oob("source rectangle exceeds the back buffer"));
        }
        if dx + sw > target_width || dy + sh > target_height {
            return Err(oob("destination rectangle exceeds the target"));
        }
        if target.len() < (target_width * target_height) as usize {
            return Err(invalid("target bitmap data is too small"));
        }
        for y in 0..sh {
            for x in 0..sw {
                let source = ((sy + y) * self.back_buffer.width + (sx + x)) as usize;
                let destination = ((dy + y) * target_width + (dx + x)) as usize;
                target[destination] = self.back_buffer.pixels[source];
            }
        }
        Ok(())
    }

    /// Snapshot the back buffer as BGRA bytes.
    pub fn back_buffer_bgra_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.back_buffer.pixels.len() * 4);
        for pixel in &self.back_buffer.pixels {
            bytes.push((pixel & 0xFF) as u8);
            bytes.push(((pixel >> 8) & 0xFF) as u8);
            bytes.push(((pixel >> 16) & 0xFF) as u8);
            bytes.push(((pixel >> 24) & 0xFF) as u8);
        }
        bytes
    }
}

fn float_to_byte(value: f32) -> u8 {
    (value.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn float_rgba_to_argb(color: [f32; 4]) -> u32 {
    ((float_to_byte(color[3]) as u32) << 24)
        | ((float_to_byte(color[0]) as u32) << 16)
        | ((float_to_byte(color[1]) as u32) << 8)
        | float_to_byte(color[2]) as u32
}

fn argb_to_float_rgba(pixel: u32) -> [f32; 4] {
    [
        ((pixel >> 16) & 0xFF) as f32 / 255.0,
        ((pixel >> 8) & 0xFF) as f32 / 255.0,
        (pixel & 0xFF) as f32 / 255.0,
        ((pixel >> 24) & 0xFF) as f32 / 255.0,
    ]
}

