//! Pixel Bender (.pbj) bytecode parser — clean-room port of Ruffle's
//! `render/pixel_bender/src/parser.rs` (itself based on pbjas and the
//! Haxe `format.pbj` reader) with the same validation behaviour.
//!
//! Bytecode layout: a flat stream of tagged records (opcodes 0x00-0x3E
//! are instructions, 0xA0-0xA5 are header/metadata records) — see
//! `read_op` for each record's encoding.

/// The name of the special parameter which is filled in with the
/// coordinates of the pixel being processed.
pub const OUT_COORD_NAME: &str = "_OutCoord";

#[derive(Debug, Clone, PartialEq)]
pub enum PbType {
    Float(f32),
    Float2(f32, f32),
    Float3(f32, f32, f32),
    Float4(f32, f32, f32, f32),
    Float2x2([f32; 4]),
    Float3x3([f32; 9]),
    Float4x4([f32; 16]),
    Int(i16),
    Int2(i16, i16),
    Int3(i16, i16, i16),
    Int4(i16, i16, i16, i16),
    Str(String),
    Bool(i16),
    Bool2(i16, i16),
    Bool3(i16, i16, i16),
    Bool4(i16, i16, i16, i16),
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PbTypeKind {
    Float = 0x1,
    Float2 = 0x2,
    Float3 = 0x3,
    Float4 = 0x4,
    Float2x2 = 0x5,
    Float3x3 = 0x6,
    Float4x4 = 0x7,
    Int = 0x8,
    Int2 = 0x9,
    Int3 = 0xA,
    Int4 = 0xB,
    Str = 0xC,
    Bool = 0xD,
    Bool2 = 0xE,
    Bool3 = 0xF,
    Bool4 = 0x10,
}

impl PbTypeKind {
    pub fn from_u8(v: u8) -> Option<PbTypeKind> {
        use PbTypeKind::*;
        Some(match v {
            0x1 => Float,
            0x2 => Float2,
            0x3 => Float3,
            0x4 => Float4,
            0x5 => Float2x2,
            0x6 => Float3x3,
            0x7 => Float4x4,
            0x8 => Int,
            0x9 => Int2,
            0xA => Int3,
            0xB => Int4,
            0xC => Str,
            0xD => Bool,
            0xE => Bool2,
            0xF => Bool3,
            0x10 => Bool4,
            _ => return None,
        })
    }

    /// The type name as `ShaderParameter.type` reports it.
    pub fn type_name(self) -> &'static str {
        use PbTypeKind::*;
        match self {
            Float => "float",
            Float2 => "float2",
            Float3 => "float3",
            Float4 => "float4",
            Float2x2 => "matrix2x2",
            Float3x3 => "matrix3x3",
            Float4x4 => "matrix4x4",
            Int => "int",
            Int2 => "int2",
            Int3 => "int3",
            Int4 => "int4",
            Str => "string",
            Bool => "bool",
            Bool2 => "bool2",
            Bool3 => "bool3",
            Bool4 => "bool4",
        }
    }

    /// Number of scalar components.
    pub fn arity(self) -> usize {
        use PbTypeKind::*;
        match self {
            Float | Int | Str | Bool => 1,
            Float2 | Int2 | Bool2 => 2,
            Float3 | Int3 | Bool3 => 3,
            Float4 | Int4 | Bool4 => 4,
            Float2x2 => 4,
            Float3x3 => 9,
            Float4x4 => 16,
        }
    }
}

#[derive(Debug, PartialEq, Eq, Copy, Clone, PartialOrd, Ord)]
pub enum Channel {
    R = 0,
    G = 1,
    B = 2,
    A = 3,
    M2x2 = 4,
    M3x3 = 5,
    M4x4 = 6,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum RegKind {
    Float,
    Int,
}

#[derive(Debug, PartialEq, Clone)]
pub struct Reg {
    pub index: u32,
    pub channels: Vec<Channel>,
    pub kind: RegKind,
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum Qualifier {
    Input = 1,
    Output = 2,
}

impl Qualifier {
    pub fn from_u8(v: u8) -> Qualifier {
        if v == 2 {
            Qualifier::Output
        } else {
            Qualifier::Input
        }
    }
}

#[derive(Debug, PartialEq, Eq, Clone, Copy)]
#[repr(u8)]
pub enum Opcode {
    Nop = 0x0,
    Add = 0x1,
    Sub = 0x2,
    Mul = 0x3,
    Rcp = 0x4,
    Div = 0x5,
    Atan2 = 0x6,
    Pow = 0x7,
    Mod = 0x8,
    Min = 0x9,
    Max = 0xA,
    Step = 0xB,
    Sin = 0xC,
    Cos = 0xD,
    Tan = 0xE,
    Asin = 0xF,
    Acos = 0x10,
    Atan = 0x11,
    Exp = 0x12,
    Exp2 = 0x13,
    Log = 0x14,
    Log2 = 0x15,
    Sqrt = 0x16,
    RSqrt = 0x17,
    Abs = 0x18,
    Sign = 0x19,
    Floor = 0x1A,
    Ceil = 0x1B,
    Fract = 0x1C,
    Mov = 0x1D,
    FloatToInt = 0x1E,
    IntToFloat = 0x1F,
    MatMatMul = 0x20,
    VecMatMul = 0x21,
    MatVecMul = 0x22,
    Normalize = 0x23,
    Length = 0x24,
    Distance = 0x25,
    DotProduct = 0x26,
    CrossProduct = 0x27,
    Equal = 0x28,
    NotEqual = 0x29,
    LessThan = 0x2A,
    LessThanEqual = 0x2B,
    LogicalNot = 0x2C,
    LogicalAnd = 0x2D,
    LogicalOr = 0x2E,
    LogicalXor = 0x2F,
    SampleNearest = 0x30,
    SampleLinear = 0x31,
    LoadIntOrFloat = 0x32,
    Select = 0x33,
    If = 0x34,
    Else = 0x35,
    EndIf = 0x36,
    FloatToBool = 0x37,
    BoolToFloat = 0x38,
    IntToBool = 0x39,
    BoolToInt = 0x3A,
    VectorEqual = 0x3B,
    VectorNotEqual = 0x3C,
    BoolAny = 0x3D,
    BoolAll = 0x3E,
    PBJMeta1 = 0xA0,
    PBJParam = 0xA1,
    PBJMeta2 = 0xA2,
    PBJParamTexture = 0xA3,
    Name = 0xA4,
    Version = 0xA5,
}

impl Opcode {
    pub fn from_u8(v: u8) -> Option<Opcode> {
        use Opcode::*;
        Some(match v {
            0x00 => Nop,
            0x01 => Add,
            0x02 => Sub,
            0x03 => Mul,
            0x04 => Rcp,
            0x05 => Div,
            0x06 => Atan2,
            0x07 => Pow,
            0x08 => Mod,
            0x09 => Min,
            0x0A => Max,
            0x0B => Step,
            0x0C => Sin,
            0x0D => Cos,
            0x0E => Tan,
            0x0F => Asin,
            0x10 => Acos,
            0x11 => Atan,
            0x12 => Exp,
            0x13 => Exp2,
            0x14 => Log,
            0x15 => Log2,
            0x16 => Sqrt,
            0x17 => RSqrt,
            0x18 => Abs,
            0x19 => Sign,
            0x1A => Floor,
            0x1B => Ceil,
            0x1C => Fract,
            0x1D => Mov,
            0x1E => FloatToInt,
            0x1F => IntToFloat,
            0x20 => MatMatMul,
            0x21 => VecMatMul,
            0x22 => MatVecMul,
            0x23 => Normalize,
            0x24 => Length,
            0x25 => Distance,
            0x26 => DotProduct,
            0x27 => CrossProduct,
            0x28 => Equal,
            0x29 => NotEqual,
            0x2A => LessThan,
            0x2B => LessThanEqual,
            0x2C => LogicalNot,
            0x2D => LogicalAnd,
            0x2E => LogicalOr,
            0x2F => LogicalXor,
            0x30 => SampleNearest,
            0x31 => SampleLinear,
            0x32 => LoadIntOrFloat,
            0x33 => Select,
            0x34 => If,
            0x35 => Else,
            0x36 => EndIf,
            0x37 => FloatToBool,
            0x38 => BoolToFloat,
            0x39 => IntToBool,
            0x3A => BoolToInt,
            0x3B => VectorEqual,
            0x3C => VectorNotEqual,
            0x3D => BoolAny,
            0x3E => BoolAll,
            0xA0 => PBJMeta1,
            0xA1 => PBJParam,
            0xA2 => PBJMeta2,
            0xA3 => PBJParamTexture,
            0xA4 => Name,
            0xA5 => Version,
            _ => return None,
        })
    }
}

#[derive(Debug, PartialEq, Clone)]
pub enum Operation {
    Nop,
    Normal {
        opcode: Opcode,
        dst: Reg,
        src: Reg,
    },
    LoadInt {
        dst: Reg,
        val: i32,
    },
    LoadFloat {
        dst: Reg,
        val: f32,
    },
    If {
        src: Reg,
    },
    Else,
    EndIf,
    SampleNearest {
        dst: Reg,
        src: Reg,
        tf: u8,
    },
    SampleLinear {
        dst: Reg,
        src: Reg,
        tf: u8,
    },
    Select {
        condition: Reg,
        src1: Reg,
        src2: Reg,
        dst: Reg,
    },
}

#[derive(Debug, PartialEq, Clone)]
pub enum Param {
    Normal {
        qualifier: Qualifier,
        param_type: PbTypeKind,
        reg: Reg,
        name: String,
        metadata: Vec<Metadata>,
    },
    Texture {
        index: u8,
        channels: u8,
        name: String,
    },
}

#[derive(Debug, Clone, PartialEq)]
pub struct Metadata {
    pub key: String,
    pub value: PbType,
    pub is_meta2: bool,
}

#[derive(Debug, PartialEq, Clone)]
pub struct PbShader {
    pub name: String,
    pub version: i32,
    pub params: Vec<Param>,
    pub metadata: Vec<Metadata>,
    pub operations: Vec<Operation>,
}

impl PbShader {
    /// The register + type of the last declared output parameter.
    pub fn output_reg(&self) -> Option<(&Reg, PbTypeKind)> {
        for param in self.params.iter().rev() {
            if let Param::Normal {
                qualifier: Qualifier::Output,
                reg,
                param_type,
                ..
            } = param
            {
                return Some((reg, *param_type));
            }
        }
        None
    }

    pub fn output_channels(&self) -> Option<usize> {
        self.output_reg().map(|(reg, _)| reg.channels.len())
    }
}

#[derive(Debug, PartialEq)]
pub enum PbParseError {
    /// A truncated record (Ruffle's `IoError`).
    Truncated,
    InvalidConditionalKind,
    IncompatibleRegisterKinds,
    UnsupportedRegisterKinds,
    MissingOutputParameter,
    InvalidData,
}

pub type Result<T> = std::result::Result<T, PbParseError>;

struct Reader<'a> {
    data: &'a [u8],
    pos: usize,
}

impl<'a> Reader<'a> {
    fn u8(&mut self) -> Result<u8> {
        let v = *self.data.get(self.pos).ok_or(PbParseError::Truncated)?;
        self.pos += 1;
        Ok(v)
    }

    fn u16(&mut self) -> Result<u16> {
        let b0 = self.u8()? as u16;
        let b1 = self.u8()? as u16;
        Ok(b0 | (b1 << 8))
    }

    fn u24(&mut self) -> Result<u32> {
        let b0 = self.u8()? as u32;
        let b1 = self.u8()? as u32;
        let b2 = self.u8()? as u32;
        Ok(b0 | (b1 << 8) | (b2 << 16))
    }

    fn u32le(&mut self) -> Result<u32> {
        let b0 = self.u8()? as u32;
        let b1 = self.u8()? as u32;
        let b2 = self.u8()? as u32;
        let b3 = self.u8()? as u32;
        Ok(b0 | (b1 << 8) | (b2 << 16) | (b3 << 24))
    }

    fn i32le(&mut self) -> Result<i32> {
        Ok(self.u32le()? as i32)
    }

    fn f32be(&mut self) -> Result<f32> {
        let b0 = self.u8()? as u32;
        let b1 = self.u8()? as u32;
        let b2 = self.u8()? as u32;
        let b3 = self.u8()? as u32;
        Ok(f32::from_bits((b0 << 24) | (b1 << 16) | (b2 << 8) | b3))
    }

    fn skip(&mut self, n: usize) -> Result<()> {
        if self.pos + n > self.data.len() {
            self.pos = self.data.len();
            return Err(PbParseError::Truncated);
        }
        self.pos += n;
        Ok(())
    }

    /// NUL-terminated Latin-1 string.
    fn string(&mut self) -> Result<String> {
        let mut s = String::new();
        loop {
            let b = self.u8()?;
            if b == 0 {
                return Ok(s);
            }
            s.push(b as char);
        }
    }
}

const CHANNELS: [Channel; 7] = [
    Channel::R,
    Channel::G,
    Channel::B,
    Channel::A,
    Channel::M2x2,
    Channel::M3x3,
    Channel::M4x4,
];

fn read_src_reg(val: u32, size: u8) -> Reg {
    let swizzle = val >> 16;
    let mut channels = Vec::new();
    for i in 0..size {
        channels.push(CHANNELS[((swizzle >> (6 - i * 2)) & 3) as usize]);
    }
    let kind = if val & 0x8000 != 0 {
        RegKind::Int
    } else {
        RegKind::Float
    };
    Reg {
        index: val & 0x7FFF,
        channels,
        kind,
    }
}

fn read_reg(val: u16, channels: Vec<Channel>) -> Reg {
    let kind = if val & 0x8000 != 0 {
        RegKind::Int
    } else {
        RegKind::Float
    };
    Reg {
        index: (val & 0x7FFF) as u32,
        channels,
        kind,
    }
}

fn read_matrix_reg(val: u16, mask: u8) -> Reg {
    read_reg(val, vec![CHANNELS[(mask + 3) as usize]])
}

fn read_dst_reg(val: u16, mask: u8) -> Reg {
    let mut channels = Vec::new();
    if mask & 0x8 != 0 {
        channels.push(Channel::R);
    }
    if mask & 0x4 != 0 {
        channels.push(Channel::G);
    }
    if mask & 0x2 != 0 {
        channels.push(Channel::B);
    }
    if mask & 0x1 != 0 {
        channels.push(Channel::A);
    }
    read_reg(val, channels)
}

/// Parses Pixel Bender bytecode. `validate` enables the semantic checks
/// Flash performs when the bytecode is installed into a `ShaderData`.
pub fn parse_shader(data: &[u8], validate: bool) -> Result<PbShader> {
    let mut shader = PbShader {
        name: String::new(),
        version: 0,
        params: Vec::new(),
        metadata: Vec::new(),
        operations: Vec::new(),
    };
    let mut reader = Reader { data, pos: 0 };
    let mut metadata: Vec<Metadata> = Vec::new();
    while reader.pos < data.len() {
        read_op(&mut reader, validate, &mut shader, &mut metadata)?;
    }
    apply_metadata(&mut shader, &mut metadata);
    if validate && shader.output_channels().is_none() {
        return Err(PbParseError::MissingOutputParameter);
    }
    Ok(shader)
}

fn apply_metadata(shader: &mut PbShader, metadata: &mut Vec<Metadata>) {
    if let Some(param) = shader.params.last_mut() {
        if let Param::Normal {
            metadata: param_meta,
            ..
        } = param
        {
            param_meta.append(metadata);
            return;
        }
    }
    shader.metadata.append(metadata);
}

fn read_value(r: &mut Reader, kind: PbTypeKind) -> Result<PbType> {
    use PbTypeKind::*;
    Ok(match kind {
        Float => PbType::Float(r.f32be()?),
        Float2 => PbType::Float2(r.f32be()?, r.f32be()?),
        Float3 => PbType::Float3(r.f32be()?, r.f32be()?, r.f32be()?),
        Float4 => PbType::Float4(r.f32be()?, r.f32be()?, r.f32be()?, r.f32be()?),
        Float2x2 => {
            let mut a = [0.0f32; 4];
            for slot in a.iter_mut() {
                *slot = r.f32be()?;
            }
            PbType::Float2x2(a)
        }
        Float3x3 => {
            let mut a = [0.0f32; 9];
            for slot in a.iter_mut() {
                *slot = r.f32be()?;
            }
            PbType::Float3x3(a)
        }
        Float4x4 => {
            let mut a = [0.0f32; 16];
            for slot in a.iter_mut() {
                *slot = r.f32be()?;
            }
            PbType::Float4x4(a)
        }
        Int => PbType::Int(r.u16()? as i16),
        Int2 => PbType::Int2(r.u16()? as i16, r.u16()? as i16),
        Int3 => PbType::Int3(r.u16()? as i16, r.u16()? as i16, r.u16()? as i16),
        Int4 => PbType::Int4(
            r.u16()? as i16,
            r.u16()? as i16,
            r.u16()? as i16,
            r.u16()? as i16,
        ),
        Str => PbType::Str(r.string()?),
        Bool => PbType::Bool(r.u16()? as i16),
        Bool2 => PbType::Bool2(r.u16()? as i16, r.u16()? as i16),
        Bool3 => PbType::Bool3(r.u16()? as i16, r.u16()? as i16, r.u16()? as i16),
        Bool4 => PbType::Bool4(
            r.u16()? as i16,
            r.u16()? as i16,
            r.u16()? as i16,
            r.u16()? as i16,
        ),
    })
}

fn read_op(
    r: &mut Reader,
    validate: bool,
    shader: &mut PbShader,
    metadata: &mut Vec<Metadata>,
) -> Result<()> {
    let raw = r.u8()?;
    let opcode = Opcode::from_u8(raw).ok_or(PbParseError::InvalidData)?;
    match opcode {
        Opcode::Nop => {
            if r.u32le()? != 0 || r.u16()? != 0 {
                return Err(PbParseError::InvalidData);
            }
            shader.operations.push(Operation::Nop);
        }
        Opcode::PBJMeta1 | Opcode::PBJMeta2 => {
            let meta_type = r.u8()?;
            let meta_key = r.string()?;
            let kind = PbTypeKind::from_u8(meta_type).ok_or(PbParseError::InvalidData)?;
            let value = read_value(r, kind)?;
            metadata.push(Metadata {
                key: meta_key,
                value,
                is_meta2: matches!(opcode, Opcode::PBJMeta2),
            });
        }
        Opcode::PBJParam => {
            let qualifier = r.u8()?;
            let param_type = r.u8()?;
            let reg = r.u16()?;
            let mask = r.u8()?;
            let name = r.string()?;
            let param_type =
                PbTypeKind::from_u8(param_type).ok_or(PbParseError::InvalidData)?;
            let dst_reg = match param_type {
                PbTypeKind::Float2x2 => {
                    if mask != 2 {
                        return Err(PbParseError::InvalidData);
                    }
                    Reg {
                        index: reg as u32,
                        channels: vec![Channel::M2x2],
                        kind: RegKind::Float,
                    }
                }
                PbTypeKind::Float3x3 => {
                    if mask != 3 {
                        return Err(PbParseError::InvalidData);
                    }
                    Reg {
                        index: reg as u32,
                        channels: vec![Channel::M3x3],
                        kind: RegKind::Float,
                    }
                }
                PbTypeKind::Float4x4 => {
                    if mask != 4 {
                        return Err(PbParseError::InvalidData);
                    }
                    Reg {
                        index: reg as u32,
                        channels: vec![Channel::M4x4],
                        kind: RegKind::Float,
                    }
                }
                _ => {
                    if mask >> 4 != 0 {
                        return Err(PbParseError::InvalidData);
                    }
                    read_dst_reg(reg, mask)
                }
            };
            let qualifier = Qualifier::from_u8(qualifier);
            apply_metadata(shader, metadata);
            shader.params.push(Param::Normal {
                qualifier,
                param_type,
                reg: dst_reg,
                name,
                metadata: Vec::new(),
            });
        }
        Opcode::PBJParamTexture => {
            let index = r.u8()?;
            let channels = r.u8()?;
            let name = r.string()?;
            apply_metadata(shader, metadata);
            shader.params.push(Param::Texture {
                index,
                channels,
                name,
            });
        }
        Opcode::Name => {
            let len = r.u16()? as usize;
            let mut bytes = Vec::new();
            for _ in 0..len {
                bytes.push(r.u8()?);
            }
            shader.name = bytes.iter().map(|&b| b as char).collect();
        }
        Opcode::Version => {
            shader.version = r.i32le()?;
        }
        Opcode::If => {
            r.skip(3)?;
            let src = r.u24()?;
            r.skip(1)?;
            let src_reg = read_src_reg(src, 1);
            if validate && src_reg.kind == RegKind::Float {
                return Err(PbParseError::InvalidConditionalKind);
            }
            shader.operations.push(Operation::If { src: src_reg });
        }
        Opcode::Else => {
            r.skip(7)?;
            shader.operations.push(Operation::Else);
        }
        Opcode::EndIf => {
            r.skip(7)?;
            shader.operations.push(Operation::EndIf);
        }
        Opcode::LoadIntOrFloat => {
            let dst = r.u16()?;
            let mask = r.u8()?;
            if mask & 0xF != 0 {
                return Err(PbParseError::InvalidData);
            }
            let dst_reg = read_dst_reg(dst, mask >> 4);
            match dst_reg.kind {
                RegKind::Float => {
                    let val = r.f32be()?;
                    shader.operations.push(Operation::LoadFloat {
                        dst: dst_reg,
                        val,
                    });
                }
                RegKind::Int => {
                    let val = r.i32le()?;
                    shader.operations.push(Operation::LoadInt { dst: dst_reg, val });
                }
            }
        }
        Opcode::SampleNearest | Opcode::SampleLinear => {
            let dst = r.u16()?;
            let mask = r.u8()?;
            let src = r.u24()?;
            let tf = r.u8()?;
            let dst_reg = read_dst_reg(dst, mask >> 4);
            let src_reg = read_src_reg(src, 2);
            shader.operations.push(match opcode {
                Opcode::SampleNearest => Operation::SampleNearest {
                    dst: dst_reg,
                    src: src_reg,
                    tf,
                },
                _ => Operation::SampleLinear {
                    dst: dst_reg,
                    src: src_reg,
                    tf,
                },
            });
        }
        Opcode::Select => {
            let dst = r.u16()?;
            let mask = r.u8()?;
            if mask & 0xF != 0 {
                return Err(PbParseError::InvalidData);
            }
            let dst_reg = read_dst_reg(dst, mask >> 4);
            let condition = r.u24()?;
            r.skip(1)?;
            let condition_reg = read_src_reg(condition, 1);
            let src1 = r.u24()?;
            r.skip(1)?;
            let src_reg1 = read_src_reg(src1, 1);
            let src2 = r.u24()?;
            r.skip(1)?;
            let src_reg2 = read_src_reg(src2, 1);
            if validate {
                if condition_reg.kind == RegKind::Float {
                    return Err(PbParseError::InvalidConditionalKind);
                }
                if dst_reg.kind != src_reg1.kind || src_reg1.kind != src_reg2.kind {
                    return Err(PbParseError::IncompatibleRegisterKinds);
                }
            }
            shader.operations.push(Operation::Select {
                condition: condition_reg,
                src1: src_reg1,
                src2: src_reg2,
                dst: dst_reg,
            });
        }
        _ => {
            let dst = r.u16()?;
            let mut mask = r.u8()?;
            let size = (mask & 0x3) + 1;
            let matrix = (mask >> 2) & 3;
            let src = r.u24()?;
            r.skip(1)?;
            mask >>= 4;
            let op = if matrix != 0 {
                if src >> 16 != 0 || size != 1 {
                    return Err(PbParseError::InvalidData);
                }
                let dst = if mask == 0 {
                    read_matrix_reg(dst, matrix)
                } else {
                    read_dst_reg(dst, mask)
                };
                Operation::Normal {
                    opcode,
                    dst,
                    src: read_matrix_reg(src as u16, matrix),
                }
            } else {
                let dst = read_dst_reg(dst, mask);
                let src = read_src_reg(src, size);
                Operation::Normal { opcode, dst, src }
            };
            if validate {
                if let Operation::Normal {
                    opcode: Opcode::Ceil | Opcode::Sign,
                    dst,
                    src,
                } = &op
                {
                    if dst.kind != RegKind::Float || src.kind != RegKind::Float {
                        return Err(PbParseError::UnsupportedRegisterKinds);
                    }
                }
            }
            shader.operations.push(op);
        }
    }
    Ok(())
}
