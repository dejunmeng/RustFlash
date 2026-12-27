use std::fmt;

pub const MAX_OPCODES: usize = 4096;
pub const MAX_NESTING: usize = 4;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShaderType {
    Vertex,
    Fragment,
}

impl ShaderType {
    pub fn as_str(&self) -> &'static str {
        match self {
            ShaderType::Vertex => "vertex",
            ShaderType::Fragment => "fragment",
        }
    }

    pub fn from_code(code: u8) -> Option<ShaderType> {
        match code {
            0 => Some(ShaderType::Vertex),
            1 => Some(ShaderType::Fragment),
            _ => None,
        }
    }
}

impl fmt::Display for ShaderType {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.as_str())
    }
}

/// Register types, with the AGAL bytecode emit codes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RegType {
    Attribute = 0,
    Constant = 1,
    Temporary = 2,
    Output = 3,
    Varying = 4,
    Sampler = 5,
    FragmentRegister = 6,
    InstanceId = 7,
}

impl RegType {
    pub fn from_code(code: u8) -> Option<RegType> {
        match code {
            0 => Some(RegType::Attribute),
            1 => Some(RegType::Constant),
            2 => Some(RegType::Temporary),
            3 => Some(RegType::Output),
            4 => Some(RegType::Varying),
            5 => Some(RegType::Sampler),
            6 => Some(RegType::FragmentRegister),
            7 => Some(RegType::InstanceId),
            _ => None,
        }
    }

    /// Primary (non-alias) register name for a shader type.
    pub fn primary_name(self, shader_type: ShaderType) -> &'static str {
        match (self, shader_type) {
            (RegType::Attribute, _) => "va",
            (RegType::Constant, ShaderType::Vertex) => "vc",
            (RegType::Constant, ShaderType::Fragment) => "fc",
            (RegType::Temporary, ShaderType::Vertex) => "vt",
            (RegType::Temporary, ShaderType::Fragment) => "ft",
            (RegType::Output, ShaderType::Vertex) => "vo",
            (RegType::Output, ShaderType::Fragment) => "fo",
            (RegType::Varying, _) => "vi",
            (RegType::Sampler, ShaderType::Vertex) => "vs",
            (RegType::Sampler, ShaderType::Fragment) => "fs",
            (RegType::FragmentRegister, _) => "fd",
            (RegType::InstanceId, _) => "iid",
        }
    }

    /// Whether the register is only allowed in vertex programs.
    pub fn vertex_only(self) -> bool {
        matches!(self, RegType::Attribute | RegType::InstanceId)
    }

    /// Whether the register is only allowed in fragment programs.
    pub fn fragment_only(self) -> bool {
        matches!(self, RegType::FragmentRegister)
    }
}

fn lookup_register(name: &str) -> Option<RegType> {
    Some(match name.to_ascii_lowercase().as_str() {
        "va" => RegType::Attribute,
        "vc" | "fc" => RegType::Constant,
        "vt" | "ft" => RegType::Temporary,
        "vo" | "op" => RegType::Output,
        "vi" | "v" | "i" | "fi" => RegType::Varying,
        "fs" | "vs" => RegType::Sampler,
        "fo" | "oc" => RegType::Output,
        "fd" | "od" => RegType::FragmentRegister,
        "iid" => RegType::InstanceId,
        _ => return None,
    })
}

/// Maximum register index (inclusive) for `reg`, per
/// `AGALMiniAssembler.initregmap`. `None` means no index is valid
/// (the fragment-depth register in version 1).
pub fn register_limit(reg: RegType, shader_type: ShaderType, version: u32) -> Option<u16> {
    let limit = match (reg, shader_type, version) {
        (RegType::Attribute, _, 1 | 2) => Some(7),
        (RegType::Attribute, _, _) => Some(15),
        (RegType::Constant, ShaderType::Vertex, 1) => Some(127),
        (RegType::Constant, ShaderType::Vertex, _) => Some(249),
        (RegType::Constant, ShaderType::Fragment, 1) => Some(27),
        (RegType::Constant, ShaderType::Fragment, 2) => Some(63),
        (RegType::Constant, ShaderType::Fragment, _) => Some(199),
        (RegType::Temporary, _, 1) => Some(7),
        (RegType::Temporary, _, _) => Some(25),
        (RegType::Output, ShaderType::Vertex, _) => Some(0),
        (RegType::Output, ShaderType::Fragment, 1) => Some(0),
        (RegType::Output, ShaderType::Fragment, _) => Some(3),
        (RegType::Varying, _, 1) => Some(7),
        (RegType::Varying, _, _) => Some(9),
        (RegType::Sampler, ShaderType::Vertex, _) => Some(3),
        (RegType::Sampler, ShaderType::Fragment, _) => Some(15),
        (RegType::FragmentRegister, _, 1) => None,
        (RegType::FragmentRegister, _, _) => Some(0),
        (RegType::InstanceId, _, _) => Some(0),
    };
    limit
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Op {
    Mov,
    Add,
    Sub,
    Mul,
    Div,
    Rcp,
    Min,
    Max,
    Frc,
    Sqt,
    Rsq,
    Pow,
    Log,
    Exp,
    Nrm,
    Sin,
    Cos,
    Crs,
    Dp3,
    Dp4,
    Abs,
    Neg,
    Sat,
    M33,
    M44,
    M34,
    Ddx,
    Ddy,
    Ife,
    Ine,
    Ifg,
    Ifl,
    Els,
    Eif,
    Kil,
    Tex,
    Sge,
    Slt,
    Sgn,
    Seq,
    Sne,
    Tld,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct OpInfo {
    pub op: Op,
    pub emit_code: u8,
    pub num_operands: usize,
    pub no_dest: bool,
    pub version_2: bool,
    pub vertex_only: bool,
    pub fragment_only: bool,
    pub special_tex: bool,
    pub inc_nest: bool,
    pub dec_nest: bool,
}

impl Op {
    pub fn name(self) -> &'static str {
        match self {
            Op::Mov => "mov",
            Op::Add => "add",
            Op::Sub => "sub",
            Op::Mul => "mul",
            Op::Div => "div",
            Op::Rcp => "rcp",
            Op::Min => "min",
            Op::Max => "max",
            Op::Frc => "frc",
            Op::Sqt => "sqt",
            Op::Rsq => "rsq",
            Op::Pow => "pow",
            Op::Log => "log",
            Op::Exp => "exp",
            Op::Nrm => "nrm",
            Op::Sin => "sin",
            Op::Cos => "cos",
            Op::Crs => "crs",
            Op::Dp3 => "dp3",
            Op::Dp4 => "dp4",
            Op::Abs => "abs",
            Op::Neg => "neg",
            Op::Sat => "sat",
            Op::M33 => "m33",
            Op::M44 => "m44",
            Op::M34 => "m34",
            Op::Ddx => "ddx",
            Op::Ddy => "ddy",
            Op::Ife => "ife",
            Op::Ine => "ine",
            Op::Ifg => "ifg",
            Op::Ifl => "ifl",
            Op::Els => "els",
            Op::Eif => "eif",
            Op::Kil => "kil",
            Op::Tex => "tex",
            Op::Sge => "sge",
            Op::Slt => "slt",
            Op::Sgn => "sgn",
            Op::Seq => "seq",
            Op::Sne => "sne",
            Op::Tld => "tld",
        }
    }

    pub fn info(self) -> OpInfo {
        let (emit_code, num_operands, flags) = match self {
            Op::Mov => (0x00, 2, 0),
            Op::Add => (0x01, 3, 0),
            Op::Sub => (0x02, 3, 0),
            Op::Mul => (0x03, 3, 0),
            Op::Div => (0x04, 3, 0),
            Op::Rcp => (0x05, 2, 0),
            Op::Min => (0x06, 3, 0),
            Op::Max => (0x07, 3, 0),
            Op::Frc => (0x08, 2, 0),
            Op::Sqt => (0x09, 2, 0),
            Op::Rsq => (0x0a, 2, 0),
            Op::Pow => (0x0b, 3, 0),
            Op::Log => (0x0c, 2, 0),
            Op::Exp => (0x0d, 2, 0),
            Op::Nrm => (0x0e, 2, 0),
            Op::Sin => (0x0f, 2, 0),
            Op::Cos => (0x10, 2, 0),
            Op::Crs => (0x11, 3, 0),
            Op::Dp3 => (0x12, 3, 0),
            Op::Dp4 => (0x13, 3, 0),
            Op::Abs => (0x14, 2, 0),
            Op::Neg => (0x15, 2, 0),
            Op::Sat => (0x16, 2, 0),
            Op::M33 => (0x17, 3, 0),
            Op::M44 => (0x18, 3, 0),
            Op::M34 => (0x19, 3, 0),
            Op::Ddx => (0x1a, 2, V2 | FRAG),
            Op::Ddy => (0x1b, 2, V2 | FRAG),
            Op::Ife => (0x1c, 2, NO_DEST | V2 | INCNEST),
            Op::Ine => (0x1d, 2, NO_DEST | V2 | INCNEST),
            Op::Ifg => (0x1e, 2, NO_DEST | V2 | INCNEST),
            Op::Ifl => (0x1f, 2, NO_DEST | V2 | INCNEST),
            Op::Els => (0x20, 0, NO_DEST | V2 | INCNEST | DECNEST),
            Op::Eif => (0x21, 0, NO_DEST | V2 | DECNEST),
            Op::Kil => (0x27, 1, NO_DEST | FRAG),
            Op::Tex => (0x28, 3, FRAG | TEX),
            Op::Sge => (0x29, 3, 0),
            Op::Slt => (0x2a, 3, 0),
            Op::Sgn => (0x2b, 2, 0),
            Op::Seq => (0x2c, 3, 0),
            Op::Sne => (0x2d, 3, 0),
            Op::Tld => (0x2e, 3, VERT | TEX),
        };
        const NO_DEST: u32 = 0x80;
        const TEX: u32 = 0x8;
        const FRAG: u32 = 0x20;
        const VERT: u32 = 0x40;
        const V2: u32 = 0x100;
        const INCNEST: u32 = 0x200;
        const DECNEST: u32 = 0x400;
        OpInfo {
            op: self,
            emit_code,
            num_operands,
            no_dest: flags & NO_DEST != 0,
            version_2: flags & V2 != 0,
            vertex_only: flags & VERT != 0,
            fragment_only: flags & FRAG != 0,
            special_tex: flags & TEX != 0,
            inc_nest: flags & INCNEST != 0,
            dec_nest: flags & DECNEST != 0,
        }
    }

    pub fn from_code(code: u8) -> Option<Op> {
        Some(match code {
            0x00 => Op::Mov,
            0x01 => Op::Add,
            0x02 => Op::Sub,
            0x03 => Op::Mul,
            0x04 => Op::Div,
            0x05 => Op::Rcp,
            0x06 => Op::Min,
            0x07 => Op::Max,
            0x08 => Op::Frc,
            0x09 => Op::Sqt,
            0x0a => Op::Rsq,
            0x0b => Op::Pow,
            0x0c => Op::Log,
            0x0d => Op::Exp,
            0x0e => Op::Nrm,
            0x0f => Op::Sin,
            0x10 => Op::Cos,
            0x11 => Op::Crs,
            0x12 => Op::Dp3,
            0x13 => Op::Dp4,
            0x14 => Op::Abs,
            0x15 => Op::Neg,
            0x16 => Op::Sat,
            0x17 => Op::M33,
            0x18 => Op::M44,
            0x19 => Op::M34,
            0x1a => Op::Ddx,
            0x1b => Op::Ddy,
            0x1c => Op::Ife,
            0x1d => Op::Ine,
            0x1e => Op::Ifg,
            0x1f => Op::Ifl,
            0x20 => Op::Els,
            0x21 => Op::Eif,
            0x27 => Op::Kil,
            0x28 => Op::Tex,
            0x29 => Op::Sge,
            0x2a => Op::Slt,
            0x2b => Op::Sgn,
            0x2c => Op::Seq,
            0x2d => Op::Sne,
            0x2e => Op::Tld,
            _ => return None,
        })
    }

    pub fn from_name(name: &str) -> Option<Op> {
        match name.to_ascii_lowercase().as_str() {
            "mov" => Some(Op::Mov),
            "add" => Some(Op::Add),
            "sub" => Some(Op::Sub),
            "mul" => Some(Op::Mul),
            "div" => Some(Op::Div),
            "rcp" => Some(Op::Rcp),
            "min" => Some(Op::Min),
            "max" => Some(Op::Max),
            "frc" => Some(Op::Frc),
            "sqt" => Some(Op::Sqt),
            "rsq" => Some(Op::Rsq),
            "pow" => Some(Op::Pow),
            "log" => Some(Op::Log),
            "exp" => Some(Op::Exp),
            "nrm" => Some(Op::Nrm),
            "sin" => Some(Op::Sin),
            "cos" => Some(Op::Cos),
            "crs" => Some(Op::Crs),
            "dp3" => Some(Op::Dp3),
            "dp4" => Some(Op::Dp4),
            "abs" => Some(Op::Abs),
            "neg" => Some(Op::Neg),
            "sat" => Some(Op::Sat),
            "m33" => Some(Op::M33),
            "m44" => Some(Op::M44),
            "m34" => Some(Op::M34),
            "ddx" => Some(Op::Ddx),
            "ddy" => Some(Op::Ddy),
            "ife" => Some(Op::Ife),
            "ine" => Some(Op::Ine),
            "ifg" => Some(Op::Ifg),
            "ifl" => Some(Op::Ifl),
            "els" => Some(Op::Els),
            "eif" => Some(Op::Eif),
            "kil" => Some(Op::Kil),
            "tex" => Some(Op::Tex),
            "sge" => Some(Op::Sge),
            "slt" => Some(Op::Slt),
            "sgn" => Some(Op::Sgn),
            "seq" => Some(Op::Seq),
            "sne" => Some(Op::Sne),
            "tld" => Some(Op::Tld),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SourceModifier {
    None,
    Neg,
    Abs,
    Sat,
}

impl SourceModifier {
    pub fn code(self) -> u8 {
        match self {
            SourceModifier::None => 0,
            SourceModifier::Neg => 1,
            SourceModifier::Abs => 2,
            SourceModifier::Sat => 3,
        }
    }

    pub fn from_code(code: u8) -> SourceModifier {
        match code {
            1 => SourceModifier::Neg,
            2 => SourceModifier::Abs,
            3 => SourceModifier::Sat,
            _ => SourceModifier::None,
        }
    }
}

/// Relative (indirect) addressing: `reg[index_reg.select + offset]`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Indirect {
    pub reg: RegType,
    pub select: u8,
    pub offset: u8,
}

/// A source operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Source {
    pub reg: RegType,
    pub index: u16,
    /// 4 components, each 0=x, 1=y, 2=z, 3=w.
    pub swizzle: [u8; 4],
    pub modifier: SourceModifier,
    pub indirect: Option<Indirect>,
}

impl Source {
    pub fn plain(reg: RegType, index: u16) -> Source {
        Source {
            reg,
            index,
            swizzle: [0, 1, 2, 3],
            modifier: SourceModifier::None,
            indirect: None,
        }
    }

    /// Encoded swizzle byte (2 bits per component).
    pub fn swizzle_byte(&self) -> u8 {
        self.swizzle[0] | (self.swizzle[1] << 2) | (self.swizzle[2] << 4) | (self.swizzle[3] << 6)
    }

    pub fn from_swizzle_byte(byte: u8) -> [u8; 4] {
        [
            byte & 3,
            (byte >> 2) & 3,
            (byte >> 4) & 3,
            (byte >> 6) & 3,
        ]
    }
}

/// A destination operand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Dest {
    pub reg: RegType,
    pub index: u16,
    /// Write-mask bits: x=1, y=2, z=4, w=8.
    pub write_mask: u8,
}

impl Dest {
    pub fn new(reg: RegType, index: u16) -> Dest {
        Dest {
            reg,
            index,
            write_mask: 0xf,
        }
    }
}

/// Sampler configuration for `tex` / `tld` third operands.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SamplerConfig {
    pub reg: RegType,
    pub index: u16,
    pub bias: f32,
    pub bits: u32,
}

impl SamplerConfig {
    pub fn new(reg: RegType, index: u16) -> SamplerConfig {
        SamplerConfig {
            reg,
            index,
            bias: 0.0,
            bits: 5,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct Instruction {
    pub op: Op,
    pub dest: Option<Dest>,
    /// Source operands, excluding the sampler operand (which is
    /// stored in `sampler` when the opcode is a texture opcode).
    pub sources: Vec<Source>,
    pub sampler: Option<SamplerConfig>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Program {
    pub shader_type: ShaderType,
    pub version: u32,
    pub instructions: Vec<Instruction>,
    pub ignore_limits: bool,
}

impl Program {
    pub fn encode(&self) -> Vec<u8> {
        let mut out = Vec::new();
        out.push(0xa0);
        out.extend_from_slice(&self.version.to_le_bytes());
        out.push(0xa1);
        out.push(match self.shader_type {
            ShaderType::Vertex => 0,
            ShaderType::Fragment => 1,
        });
        for instruction in &self.instructions {
            encode_instruction(instruction, &mut out);
        }
        out
    }
}

fn encode_instruction(instruction: &Instruction, out: &mut Vec<u8>) {
    let info = instruction.op.info();
    let start = out.len();
    out.extend_from_slice(&(info.emit_code as u32).to_le_bytes());
    let mut pad: usize = 160;
    if let Some(dest) = instruction.dest {
        out.extend_from_slice(&dest.index.to_le_bytes());
        out.push(dest.write_mask);
        out.push(dest.reg as u8);
        pad -= 32;
    }
    for (j, source) in instruction.sources.iter().enumerate() {
        if j == 0 && info.no_dest {
            out.extend_from_slice(&0u32.to_le_bytes());
            pad -= 32;
        }
        let (rel_offset, rel_type, rel_word) = match source.indirect {
            Some(indirect) => (
                indirect.offset,
                indirect.reg as u8,
                (indirect.select as u16) | ((source.modifier.code() as u16) << 2) | (1 << 15),
            ),
            None => (0, 0, (source.modifier.code() as u16) << 2),
        };
        out.extend_from_slice(&source.index.to_le_bytes());
        out.push(rel_offset);
        out.push(source.swizzle_byte());
        out.push(source.reg as u8);
        out.push(rel_type);
        out.extend_from_slice(&rel_word.to_le_bytes());
        pad -= 64;
    }
    if let Some(sampler) = instruction.sampler {
        out.extend_from_slice(&sampler.index.to_le_bytes());
        out.push((sampler.bias * 8.0) as i8 as u8);
        out.push(0);
        out.extend_from_slice(&sampler.bits.to_le_bytes());
        pad -= 64;
    }
    let used = out.len() - start;
    debug_assert!(used <= 24);
    for _ in 0..pad / 8 {
        out.push(0);
    }
    debug_assert_eq!(out.len() - start, 24);
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AgalError {
    /// Assembly failure with the MiniAssembler message, line
    /// number (0-based, as in the original), and source line.
    Assemble {
        message: String,
        line: usize,
        source: String,
    },
    EmptyProgram,
    InvalidHeader,
    InvalidVersion,
    InvalidShaderType,
    MinimumLength(ShaderType),
    InvalidOpcode {
        value: u32,
        token: usize,
        shader_type: ShaderType,
    },
    ReadOutputRegister {
        operand: usize,
        token: usize,
        shader_type: ShaderType,
    },
    SamplerAsSource {
        operand: usize,
        token: usize,
        shader_type: ShaderType,
    },
    WriteAttributeRegister {
        token: usize,
        shader_type: ShaderType,
    },
    WriteConstantRegister {
        token: usize,
        shader_type: ShaderType,
    },
    WriteSamplerRegister {
        token: usize,
        shader_type: ShaderType,
    },
    WriteFragmentRegister {
        operand: String,
        token: usize,
        shader_type: ShaderType,
    },
    IndirectNotAllowed {
        operand: usize,
        token: usize,
        shader_type: ShaderType,
    },
    IndirectOnlyIntoConstants {
        operand: usize,
        token: usize,
        shader_type: ShaderType,
    },
    SamplerConfigMismatch {
        token: usize,
        shader_type: ShaderType,
    },
    Truncated {
        expected: usize,
        got: usize,
    },
}

impl AgalError {
    fn assemble(message: impl Into<String>, line: usize, source: &str) -> AgalError {
        AgalError::Assemble {
            message: message.into(),
            line,
            source: source.to_string(),
        }
    }
}

impl fmt::Display for AgalError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            AgalError::Assemble {
                message,
                line,
                source,
            } => write!(f, "{message}\n  at line {line} {source}"),
            AgalError::EmptyProgram => write!(
                f,
                "AGAL validation failed: Program size below minimum length for  program."
            ),
            AgalError::MinimumLength(shader_type) => write!(
                f,
                "AGAL validation failed: Program size below minimum length for {shader_type} program."
            ),
            AgalError::InvalidHeader => write!(f, "Programs must be in little endian format."),
            AgalError::InvalidVersion => write!(
                f,
                "AGAL validation failed: Bad AGAL version for fragment program."
            ),
            AgalError::InvalidShaderType => write!(
                f,
                "AGAL validation failed: Bad AGAL program type identifier for fragment program."
            ),
            AgalError::InvalidOpcode {
                value,
                token,
                shader_type,
            } => write!(
                f,
                "AGAL validation failed: Invalid opcode, value out of range: {value} at token {token} of {shader_type} program."
            ),
            AgalError::ReadOutputRegister {
                operand,
                token,
                shader_type,
            } => write!(
                f,
                "AGAL validation failed: Can not read from output register for source operand {operand} at token {token} of {shader_type} program."
            ),
            AgalError::SamplerAsSource {
                operand,
                token,
                shader_type,
            } => write!(
                f,
                "AGAL validation failed: Sampler register only allowed as second operand in texture instructions for source operand {operand} at token {token} of {shader_type} program."
            ),
            AgalError::WriteAttributeRegister { token, shader_type } => write!(
                f,
                "AGAL validation failed: Attribute registers can not be written to for destination operand at token {token} of {shader_type} program."
            ),
            AgalError::WriteConstantRegister { token, shader_type } => write!(
                f,
                "AGAL validation failed: Constant registers can not be written to for destination operand at token {token} of {shader_type} program."
            ),
            AgalError::WriteSamplerRegister { token, shader_type } => write!(
                f,
                "AGAL validation failed: Sampler registers can not be written to for destination operand at token {token} of {shader_type} program."
            ),
            AgalError::WriteFragmentRegister {
                operand,
                token,
                shader_type,
            } => write!(
                f,
                "AGAL validation failed: Depth output register index out of bounds for {operand} at token {token} of {shader_type} program."
            ),
            AgalError::IndirectNotAllowed {
                operand,
                token,
                shader_type,
            } => write!(
                f,
                "AGAL validation failed: Indirect addressing only allowed in vertex programs for source operand {operand} at token {token} of {shader_type} program."
            ),
            AgalError::IndirectOnlyIntoConstants {
                operand,
                token,
                shader_type,
            } => write!(
                f,
                "AGAL validation failed: Indirect addressing only allowed into constant registers for source operand {operand} at token {token} of {shader_type} program."
            ),
            AgalError::SamplerConfigMismatch { token, shader_type } => write!(
                f,
                "AGAL validation failed: Second use of sampler register needs to specify the exact same properties. At token {token} of {shader_type} program."
            ),
            AgalError::Truncated { expected, got } => write!(
                f,
                "Truncated AGAL program: expected at least {expected} bytes, got {got}."
            ),
        }
    }
}

impl std::error::Error for AgalError {}

// ---------------------------------------------------------------------------
// Assembly
// ---------------------------------------------------------------------------

fn component_value(ch: char) -> u8 {
    match ch {
        'x' => 0,
        'y' => 1,
        'z' => 2,
        _ => 3,
    }
}

struct OperandParser<'a> {
    text: &'a str,
    pos: usize,
}

impl<'a> OperandParser<'a> {
    fn new(text: &'a str) -> OperandParser<'a> {
        OperandParser { text, pos: 0 }
    }

    fn skip_ws(&mut self) {
        while self.pos < self.text.len() && self.text.as_bytes()[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&self) -> Option<char> {
        self.text[self.pos..].chars().next()
    }

    fn take_while(&mut self, mut pred: impl FnMut(char) -> bool) -> String {
        let mut out = String::new();
        while let Some(ch) = self.peek() {
            if !pred(ch) {
                break;
            }
            out.push(ch);
            self.pos += ch.len_utf8();
        }
        out
    }

    fn expect(&mut self, ch: char) -> bool {
        self.skip_ws();
        if self.peek() == Some(ch) {
            self.pos += ch.len_utf8();
            true
        } else {
            false
        }
    }

    fn parse_modifier(&mut self) -> Option<SourceModifier> {
        self.skip_ws();
        if self.peek() == Some('-') {
            self.pos += 1;
            return Some(SourceModifier::Neg);
        }
        let save = self.pos;
        let word = self.take_while(|c| c.is_ascii_alphabetic());
        let modifier = match word.to_ascii_lowercase().as_str() {
            "neg" => Some(SourceModifier::Neg),
            "abs" => Some(SourceModifier::Abs),
            "sat" => Some(SourceModifier::Sat),
            _ => None,
        };
        match modifier {
            Some(modifier) => {
                // Skip a wrapping `(` (e.g. `abs(vc0)`); the
                // matching `)` is left for the caller to ignore.
                self.skip_ws();
                if self.peek() == Some('(') {
                    self.pos += 1;
                    self.skip_ws();
                }
                Some(modifier)
            }
            None => {
                self.pos = save;
                None
            }
        }
    }

    /// Parse a mask: `.xyzw{1,4}`. Returns the raw mask string.
    fn parse_mask(&mut self) -> Option<String> {
        self.skip_ws();
        if self.peek() != Some('.') {
            return None;
        }
        self.pos += 1;
        let mask = self.take_while(|c| matches!(c, 'x' | 'y' | 'z' | 'w' | 'X' | 'Y' | 'Z' | 'W'));
        if mask.is_empty() || mask.len() > 4 {
            return None;
        }
        Some(mask.to_ascii_lowercase())
    }
}

/// Parse one operand (destination or source). `is_dest` selects
/// mask semantics. Returns `(reg, index, mask_string, indirect)`.
fn parse_operand(
    text: &str,
    is_dest: bool,
    line_index: usize,
    source_line: &str,
) -> Result<(RegType, u16, Option<String>, Option<Indirect>), AgalError> {
    let mut parser = OperandParser::new(text);
    let modifier = parser.parse_modifier();
    let _ = modifier; // modifiers are handled by the caller for sources
    parser.skip_ws();
    let name = parser.take_while(|c| c.is_ascii_alphabetic());
    if name.is_empty() {
        return Err(AgalError::assemble(
            format!("error: could not parse operand text \"{text}\"."),
            line_index,
            source_line,
        ));
    }
    let reg = match lookup_register(&name) {
        Some(reg) => reg,
        None => {
            return Err(AgalError::assemble(
                format!("error: could not find register name for operand \"{text}\"."),
                line_index,
                source_line,
            ));
        }
    };
    parser.skip_ws();
    if parser.peek() == Some('[') {
        if is_dest {
            return Err(AgalError::assemble(
                "error: relative can not be destination",
                line_index,
                source_line,
            ));
        }
        parser.pos += 1;
        parser.skip_ws();
        let inner_name = parser.take_while(|c| c.is_ascii_alphabetic());
        if inner_name.is_empty() {
            return Err(AgalError::assemble(
                "error: bad index register",
                line_index,
                source_line,
            ));
        }
        let inner_reg = match lookup_register(&inner_name) {
            Some(reg) => reg,
            None => {
                return Err(AgalError::assemble(
                    "error: bad index register",
                    line_index,
                    source_line,
                ));
            }
        };
        // The MiniAssembler takes the base index from the digits
        // of the *index* register, not the outer one.
        let inner_digits = parser.take_while(|c| c.is_ascii_digit());
        let index: u16 = inner_digits.parse().unwrap_or(0);
        parser.skip_ws();
        let select = match parser.parse_mask() {
            Some(mask) if mask.len() == 1 => component_value(mask.chars().next().unwrap()),
            _ => {
                return Err(AgalError::assemble(
                    "error: bad index register select",
                    line_index,
                    source_line,
                ));
            }
        };
        parser.skip_ws();
        let mut offset: u32 = 0;
        if parser.peek() == Some('+') {
            parser.pos += 1;
            parser.skip_ws();
            let digits = parser.take_while(|c| c.is_ascii_digit());
            offset = digits.parse().unwrap_or(0);
            if offset > 255 {
                return Err(AgalError::assemble(
                    format!("error: index offset {offset} out of bounds. [0..255]"),
                    line_index,
                    source_line,
                ));
            }
        }
        if !parser.expect(']') {
            return Err(AgalError::assemble(
                format!("error: could not parse operand text \"{text}\"."),
                line_index,
                source_line,
            ));
        }
        let mask = parser.parse_mask();
        return Ok((
            reg,
            index,
            mask,
            Some(Indirect {
                reg: inner_reg,
                select,
                offset: offset as u8,
            }),
        ));
    }
    let digits = parser.take_while(|c| c.is_ascii_digit());
    let index: u16 = digits.parse().unwrap_or(0);
    let mask = parser.parse_mask();
    Ok((reg, index, mask, None))
}

fn mask_to_dest(mask: &Option<String>) -> u8 {
    match mask {
        None => 0xf,
        Some(mask) => mask
            .chars()
            .fold(0u8, |acc, ch| acc | (1 << component_value(ch))),
    }
}

fn mask_to_swizzle(mask: &Option<String>) -> [u8; 4] {
    match mask {
        None => [0, 1, 2, 3],
        Some(mask) => {
            let mut components: Vec<u8> = mask.chars().map(component_value).collect();
            while components.len() < 4 {
                let last = *components.last().unwrap_or(&0);
                components.push(last);
            }
            [components[0], components[1], components[2], components[3]]
        }
    }
}

/// Apply the sampler option words to a sampler config, following
/// the MiniAssembler's `SAMPLEMAP` handling.
fn apply_sampler_options(mut config: SamplerConfig, options: &[String]) -> SamplerConfig {
    const TYPE_SHIFT: u32 = 8;
    const DIM_SHIFT: u32 = 12;
    const SPECIAL_SHIFT: u32 = 16;
    const REPEAT_SHIFT: u32 = 20;
    const MIPMAP_SHIFT: u32 = 24;
    const FILTER_SHIFT: u32 = 28;
    for option in options {
        let (shift, mask, is_special) = match option.to_ascii_lowercase().as_str() {
            "rgba" => (TYPE_SHIFT, 0, false),
            "compressed" | "dxt1" => (TYPE_SHIFT, 1, false),
            "compressedalpha" | "dxt5" => (TYPE_SHIFT, 2, false),
            "video" => (TYPE_SHIFT, 3, false),
            "2d" => (DIM_SHIFT, 0, false),
            "cube" => (DIM_SHIFT, 1, false),
            "3d" => (DIM_SHIFT, 2, false),
            "centroid" => (SPECIAL_SHIFT, 1 << 0, true),
            "single" => (SPECIAL_SHIFT, 1 << 1, true),
            "ignoresampler" => (SPECIAL_SHIFT, 1 << 2, true),
            "clamp" => (REPEAT_SHIFT, 0, false),
            "repeat" | "wrap" => (REPEAT_SHIFT, 1, false),
            "clamp_u_repeat_v" => (REPEAT_SHIFT, 2, false),
            "repeat_u_clamp_v" => (REPEAT_SHIFT, 3, false),
            "mipnone" | "nomip" => (MIPMAP_SHIFT, 0, false),
            "mipnearest" => (MIPMAP_SHIFT, 1, false),
            "miplinear" => (MIPMAP_SHIFT, 2, false),
            "nearest" => (FILTER_SHIFT, 0, false),
            "linear" => (FILTER_SHIFT, 1, false),
            "anisotropic2x" => (FILTER_SHIFT, 2, false),
            "anisotropic4x" => (FILTER_SHIFT, 3, false),
            "anisotropic8x" => (FILTER_SHIFT, 4, false),
            "anisotropic16x" => (FILTER_SHIFT, 5, false),
            _ => {
                // Unknown tokens are parsed as a LOD bias.
                config.bias = option.parse::<f32>().unwrap_or(0.0);
                continue;
            }
        };
        if !is_special {
            config.bits &= !(0xf << shift);
        }
        config.bits |= mask << shift;
    }
    config
}

/// Assemble AGAL source text into a [`Program`].
pub fn assemble(
    source: &str,
    shader_type: ShaderType,
    version: u32,
    ignore_limits: bool,
) -> Result<Program, AgalError> {
    let mut instructions = Vec::new();
    let mut nesting: usize = 0;
    for (line_index, raw_line) in source
        .replace(['\x0C', '\n', '\r', '\u{b}'], "\n")
        .split('\n')
        .enumerate()
    {
        let mut line = raw_line.trim().to_string();
        if let Some(comment_at) = line.find("//") {
            line.truncate(comment_at);
        }
        let mut options: Vec<String> = Vec::new();
        if let Some(lt) = line.find('<') {
            if let Some(gt) = line[lt..].find('>') {
                let inner = &line[lt + 1..lt + gt];
                options = inner
                    .split(',')
                    .map(|token| token.trim().to_string())
                    .filter(|token| !token.is_empty())
                    .collect();
                line.truncate(lt);
            }
        }
        let opcode_text: String = line
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric())
            .take(3)
            .collect();
        let op = match Op::from_name(&opcode_text) {
            Some(op) => op,
            None => continue, // blank / non-instruction lines are skipped
        };
        let info = op.info();
        if info.version_2 && version < 2 {
            return Err(AgalError::assemble(
                "error: opcode requires version 2.",
                line_index,
                raw_line,
            ));
        }
        if info.vertex_only && shader_type == ShaderType::Fragment {
            return Err(AgalError::assemble(
                "error: opcode is only allowed in vertex programs.",
                line_index,
                raw_line,
            ));
        }
        if info.fragment_only && shader_type == ShaderType::Vertex {
            return Err(AgalError::assemble(
                "error: opcode is only allowed in fragment programs.",
                line_index,
                raw_line,
            ));
        }
        let rest = line[opcode_text.len()..].trim();
        let operands: Vec<&str> = if rest.is_empty() {
            Vec::new()
        } else {
            rest.split(',').map(|part| part.trim()).collect()
        };
        if operands.len() != info.num_operands {
            return Err(AgalError::assemble(
                format!(
                    "error: wrong number of operands. found {} but expected {}.",
                    operands.len(),
                    info.num_operands
                ),
                line_index,
                raw_line,
            ));
        }
        let mut instruction = Instruction {
            op,
            dest: None,
            sources: Vec::new(),
            sampler: None,
        };
        for (j, operand_text) in operands.iter().enumerate() {
            let is_dest = j == 0 && !info.no_dest;
            let is_sampler = j == 2 && info.special_tex;
            // Parse the modifier separately (sources only) so the
            // register parser can focus on the register itself.
            let (modifier, register_text) = if is_dest || is_sampler {
                (SourceModifier::None, *operand_text)
            } else {
                let mut parser = OperandParser::new(operand_text);
                let modifier = parser.parse_modifier().unwrap_or(SourceModifier::None);
                (modifier, &operand_text[parser.pos..])
            };
            let (reg, index, mask, indirect) = match parse_operand(
                register_text,
                is_dest,
                line_index,
                raw_line,
            ) {
                Ok(parsed) => parsed,
                Err(mut error) => {
                    // Re-key the operand-specific messages with the
                    // MiniAssembler's `operand {j} ({text})` wording.
                    if let AgalError::Assemble { message, .. } = &mut error {
                        if let Some(rest) = message.strip_prefix("error: could not parse operand text \"") {
                            *message = format!(
                                "error: could not parse operand {j} ({}).",
                                rest.trim_end_matches("\".")
                            );
                        }
                    }
                    return Err(error);
                }
            };
            if reg.vertex_only() && shader_type == ShaderType::Fragment {
                return Err(AgalError::assemble(
                    format!("error: register operand {j} ({operand_text}) only allowed in vertex programs."),
                    line_index,
                    raw_line,
                ));
            }
            if reg.fragment_only() && shader_type == ShaderType::Vertex {
                return Err(AgalError::assemble(
                    format!("error: register operand {j} ({operand_text}) only allowed in fragment programs."),
                    line_index,
                    raw_line,
                ));
            }
            // The MiniAssembler keeps vc/fc, vt/ft and vs/fs as
            // distinct registers, each restricted to one program
            // type, even though they share a bytecode type.
            let base_name: String = register_text
                .trim_start()
                .chars()
                .take_while(|c| c.is_ascii_alphabetic())
                .collect::<String>()
                .to_ascii_lowercase();
            match base_name.as_str() {
                "vc" | "vt" | "vs" if shader_type == ShaderType::Fragment => {
                    return Err(AgalError::assemble(
                        format!("error: register operand {j} ({operand_text}) only allowed in vertex programs."),
                        line_index,
                        raw_line,
                    ));
                }
                "fc" | "ft" | "fs" if shader_type == ShaderType::Vertex => {
                    return Err(AgalError::assemble(
                        format!("error: register operand {j} ({operand_text}) only allowed in fragment programs."),
                        line_index,
                        raw_line,
                    ));
                }
                _ => {}
            }
            if indirect.is_some() && shader_type == ShaderType::Fragment {
                return Err(AgalError::assemble(
                    format!("error: register operand {j} ({operand_text}) relative adressing not allowed in fragment programs."),
                    line_index,
                    raw_line,
                ));
            }
            if !ignore_limits {
                match register_limit(reg, shader_type, version) {
                    None => {
                        return Err(AgalError::assemble(
                            format!("error: register operand {j} ({operand_text}) index exceeds limit of 0."),
                            line_index,
                            raw_line,
                        ));
                    }
                    Some(limit) if index > limit => {
                        return Err(AgalError::assemble(
                            format!(
                                "error: register operand {j} ({operand_text}) index exceeds limit of {}.",
                                limit + 1
                            ),
                            line_index,
                            raw_line,
                        ));
                    }
                    _ => {}
                }
            }
            if is_sampler {
                instruction.sampler = Some(apply_sampler_options(
                    SamplerConfig::new(reg, index),
                    &options,
                ));
            } else if is_dest {
                instruction.dest = Some(Dest {
                    reg,
                    index,
                    write_mask: mask_to_dest(&mask),
                });
            } else {
                instruction.sources.push(Source {
                    reg,
                    index,
                    swizzle: mask_to_swizzle(&mask),
                    modifier,
                    indirect,
                });
            }
        }
        if info.inc_nest {
            nesting += 1;
            if nesting > MAX_NESTING {
                return Err(AgalError::assemble(
                    format!("error: too much nesting. maximum is {MAX_NESTING}."),
                    line_index,
                    raw_line,
                ));
            }
        }
        if info.dec_nest {
            if nesting == 0 {
                return Err(AgalError::assemble(
                    "error: eif without opening if condition.",
                    line_index,
                    raw_line,
                ));
            }
            nesting -= 1;
        }
        instructions.push(instruction);
        if instructions.len() > MAX_OPCODES {
            return Err(AgalError::assemble(
                format!("error: too many opcodes. maximum is {MAX_OPCODES}."),
                line_index,
                raw_line,
            ));
        }
    }
    if nesting != 0 {
        return Err(AgalError::assemble(
            "error: open conditional block at end of program.",
            source.lines().count(),
            "",
        ));
    }
    Ok(Program {
        shader_type,
        version,
        instructions,
        ignore_limits,
    })
}

/// Assemble and encode in one step.
pub fn assemble_bytes(
    source: &str,
    shader_type: ShaderType,
    version: u32,
    ignore_limits: bool,
) -> Result<Vec<u8>, AgalError> {
    Ok(assemble(source, shader_type, version, ignore_limits)?.encode())
}

// ---------------------------------------------------------------------------
// Disassembly
// ---------------------------------------------------------------------------

fn read_u16(bytes: &[u8], at: usize) -> u16 {
    u16::from_le_bytes([bytes[at], bytes[at + 1]])
}

fn read_u32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn format_dest(dest: &Dest, shader_type: ShaderType) -> String {
    let mut text = format!("{}{}", dest.reg.primary_name(shader_type), dest.index);
    if dest.write_mask != 0xf {
        let chars: Vec<char> = ['x', 'y', 'z', 'w']
            .iter()
            .enumerate()
            .filter(|(i, _)| dest.write_mask & (1 << i) != 0)
            .map(|(_, c)| *c)
            .collect();
        text.push('.');
        text.extend(chars);
    }
    text
}

fn format_swizzle(swizzle: &[u8; 4]) -> String {
    if *swizzle == [0, 1, 2, 3] {
        return String::new();
    }
    let names = ['x', 'y', 'z', 'w'];
    let mut components: Vec<u8> = swizzle.to_vec();
    while components.len() > 1 && components.last() == components.get(components.len() - 2) {
        components.pop();
    }
    let mut text = String::from(".");
    for component in components {
        text.push(names[component as usize]);
    }
    text
}

fn format_source(source: &Source, shader_type: ShaderType) -> String {
    let mut text = match source.modifier {
        SourceModifier::None => String::new(),
        SourceModifier::Neg => "-".to_string(),
        SourceModifier::Abs => "abs(".to_string(),
        SourceModifier::Sat => "sat(".to_string(),
    };
    text.push_str(source.reg.primary_name(shader_type));
    if let Some(indirect) = source.indirect {
        text.push('[');
        text.push_str(indirect.reg.primary_name(shader_type));
        text.push_str(&indirect.select.to_string());
        text.push('.');
        text.push(['x', 'y', 'z', 'w'][indirect.select as usize]);
        if indirect.offset != 0 {
            text.push_str(&format!(" + {}", indirect.offset));
        }
        text.push(']');
    } else {
        text.push_str(&source.index.to_string());
    }
    text.push_str(&format_swizzle(&source.swizzle));
    if matches!(source.modifier, SourceModifier::Abs | SourceModifier::Sat) {
        text.push(')');
    }
    text
}

fn decode_sampler_options(bits: u32, bias: u8) -> Vec<String> {
    let mut out = Vec::new();
    let dim = (bits >> 12) & 0xf;
    out.push(match dim {
        1 => "cube",
        2 => "3d",
        _ => "2d",
    }
    .to_string());
    let repeat = (bits >> 20) & 0xf;
    out.push(
        match repeat {
            0 => "clamp",
            2 => "clamp_u_repeat_v",
            3 => "repeat_u_clamp_v",
            _ => "repeat",
        }
        .to_string(),
    );
    let filter = (bits >> 28) & 0xf;
    out.push(
        match filter {
            0 => "nearest",
            2 => "anisotropic2x",
            3 => "anisotropic4x",
            4 => "anisotropic8x",
            5 => "anisotropic16x",
            _ => "linear",
        }
        .to_string(),
    );
    let mipmap = (bits >> 24) & 0xf;
    out.push(
        match mipmap {
            1 => "mipnearest",
            2 => "miplinear",
            _ => "mipnone",
        }
        .to_string(),
    );
    let special = (bits >> 16) & 0xf;
    if special & 1 != 0 {
        out.push("centroid".to_string());
    }
    if special & 2 != 0 {
        out.push("single".to_string());
    }
    if special & 4 != 0 {
        out.push("ignoresampler".to_string());
    }
    let kind = (bits >> 8) & 0xf;
    match kind {
        1 => out.push("dxt1".to_string()),
        2 => out.push("dxt5".to_string()),
        3 => out.push("video".to_string()),
        _ => {}
    }
    if bias != 0 {
        out.push(format!("{}", bias as f32 / 8.0));
    }
    out
}

/// Disassemble AGAL bytecode into canonical assembly text, one
/// instruction per line.
pub fn disassemble(bytes: &[u8]) -> Result<String, AgalError> {
    if bytes.is_empty() {
        return Err(AgalError::EmptyProgram);
    }
    if bytes.len() < 7 {
        return Err(AgalError::Truncated {
            expected: 7,
            got: bytes.len(),
        });
    }
    if bytes[0] != 0xa0 || bytes[5] != 0xa1 {
        return Err(AgalError::InvalidHeader);
    }
    let version = read_u32(bytes, 1);
    let shader_type = match ShaderType::from_code(bytes[6]) {
        Some(shader_type) => shader_type,
        None => return Err(AgalError::InvalidShaderType),
    };
    let body = &bytes[7..];
    if body.len() % 24 != 0 {
        return Err(AgalError::Truncated {
            expected: 7 + ((body.len() / 24) + 1) * 24,
            got: bytes.len(),
        });
    }
    let mut lines = Vec::new();
    for (token_index, chunk) in body.chunks_exact(24).enumerate() {
        let token = token_index + 1;
        let op = match Op::from_code(chunk[0]) {
            Some(op) => op,
            None => {
                return Err(AgalError::InvalidOpcode {
                    value: read_u32(chunk, 0),
                    token,
                    shader_type,
                })
            }
        };
        let info = op.info();
        let mut at = 4usize;
        let mut parts: Vec<String> = Vec::new();
        if !info.no_dest {
            let dest = Dest {
                reg: RegType::from_code(chunk[at + 3]).ok_or(AgalError::InvalidHeader)?,
                index: read_u16(chunk, at),
                write_mask: chunk[at + 2],
            };
            at += 4;
            parts.push(format_dest(&dest, shader_type));
        }
        let mut source_number = 0usize;
        for source_index in 0..info.num_operands.saturating_sub(if info.no_dest { 0 } else { 1 }) {
            if info.no_dest && source_index == 0 {
                at += 4; // zero word before the first source
            }
            let is_sampler = source_index == 1 && info.special_tex && !info.no_dest
                || source_index == 2 && info.special_tex;
            let _ = source_number;
            source_number += 1;
            if is_sampler {
                let index = read_u16(chunk, at);
                let bias = chunk[at + 2] as i8 as u8;
                let bits = read_u32(chunk, at + 4);
                at += 8;
                let mut text = format!(
                    "{}{}",
                    RegType::Sampler.primary_name(shader_type),
                    index
                );
                text.push_str(&format!(" <{}>", decode_sampler_options(bits, bias).join(",")));
                parts.push(text);
            } else {
                let reg = RegType::from_code(chunk[at + 4]).ok_or(AgalError::InvalidHeader)?;
                let index = read_u16(chunk, at);
                let reloffset = chunk[at + 2];
                let swizzle = Source::from_swizzle_byte(chunk[at + 3]);
                let rel_type = chunk[at + 5];
                let rel_word = read_u16(chunk, at + 6);
                at += 8;
                let modifier = SourceModifier::from_code(((rel_word >> 2) & 3) as u8);
                let source = if rel_word & (1 << 15) != 0 {
                    Source {
                        reg,
                        index,
                        swizzle,
                        modifier,
                        indirect: Some(Indirect {
                            reg: RegType::from_code(rel_type).unwrap_or(RegType::Attribute),
                            select: (rel_word & 3) as u8,
                            offset: reloffset,
                        }),
                    }
                } else {
                    Source {
                        reg,
                        index,
                        swizzle,
                        modifier,
                        indirect: None,
                    }
                };
                parts.push(format_source(&source, shader_type));
            }
        }
        let _ = version;
        lines.push(format!("{} {}", op.name(), parts.join(", ")));
    }
    Ok(lines.join("\n"))
}

// ---------------------------------------------------------------------------
// Upload validation
// ---------------------------------------------------------------------------

/// Validate AGAL bytecode the way `Program3D.upload` does: header
/// checks, then per-instruction opcode/register/indirect/sampler
/// rules, reporting the `Error #36xx` messages from the corpus.
/// Validate an AGAL bytecode blob the way Ruffle's
/// `naga-agal::parse_bytecode` + `extract_sampler_configs` do (corpus
/// stage3d_agal_upload_errors).
pub fn validate_program(bytes: &[u8]) -> Result<(), AgalError> {
    validate_program_tokens(bytes)?;
    validate_sampler_configs(bytes)
}

/// Token-level validation (Ruffle `parse_bytecode` order): size, header,
/// version, shader type, then per-token opcode/operand rules.
pub fn validate_program_tokens(bytes: &[u8]) -> Result<(), AgalError> {
    if bytes.is_empty() {
        return Err(AgalError::EmptyProgram);
    }
    if bytes.len() < 7 {
        // Not enough bytes for the header — same end of the wire as
        // Ruffle's failing `read_exact`.
        return Err(AgalError::Truncated {
            expected: 7,
            got: bytes.len(),
        });
    }
    if bytes[0] != 0xa0 || bytes[5] != 0xa1 {
        return Err(AgalError::InvalidHeader);
    }
    if bytes.len() < 31 {
        // Flash reuses the #3615 text for programs without a single whole
        // instruction; the program type comes from the header when known.
        let shader_type = ShaderType::from_code(bytes.get(6).copied().unwrap_or(1))
            .unwrap_or(ShaderType::Fragment);
        return Err(AgalError::MinimumLength(shader_type));
    }
    let version = read_u32(bytes, 1);
    if version != 1 && version != 2 {
        return Err(AgalError::InvalidVersion);
    }
    let shader_type = match ShaderType::from_code(bytes[6]) {
        Some(shader_type) => shader_type,
        None => return Err(AgalError::InvalidShaderType),
    };
    for (token_index, chunk) in bytes[7..].chunks_exact(24).enumerate() {
        let token = token_index + 1;
        let op = match Op::from_code(chunk[0]) {
            Some(op) => op,
            None => {
                return Err(AgalError::InvalidOpcode {
                    value: read_u32(chunk, 0),
                    token,
                    shader_type,
                })
            }
        };
        let info = op.info();
        if info.version_2 && version < 2 {
            return Err(AgalError::InvalidOpcode {
                value: chunk[0] as u32,
                token,
                shader_type,
            });
        }
        let mut at = 4usize;
        if !info.no_dest {
            let dest_reg = RegType::from_code(chunk[at + 3]);
            let dest_index = read_u16(chunk, at);
            at += 4;
            match dest_reg {
                Some(RegType::Attribute) => {
                    return Err(AgalError::WriteAttributeRegister { token, shader_type })
                }
                Some(RegType::Constant) => {
                    return Err(AgalError::WriteConstantRegister { token, shader_type })
                }
                Some(RegType::Sampler) => {
                    return Err(AgalError::WriteSamplerRegister { token, shader_type })
                }
                Some(RegType::FragmentRegister) => {
                    let within = register_limit(RegType::FragmentRegister, shader_type, version)
                        .map_or(false, |limit| dest_index <= limit);
                    if !within {
                        return Err(AgalError::WriteFragmentRegister {
                            operand: "destination operand".to_string(),
                            token,
                            shader_type,
                        });
                    }
                }
                Some(_) => {}
                None => return Err(AgalError::InvalidHeader),
            }
        }
        let source_count = info.num_operands - if info.no_dest { 0 } else { 1 };
        for source_index in 0..source_count {
            if info.no_dest && source_index == 0 {
                at += 4;
            }
            let is_sampler = info.special_tex && source_index == source_count - 1;
            let operand_number = if info.no_dest {
                source_index + 1
            } else {
                source_index + 1
            };
            if is_sampler {
                // Sampler consistency is checked in a separate pass (Ruffle
                // `extract_sampler_configs` runs after parsing).
                at += 8;
            } else {
                let reg = RegType::from_code(chunk[at + 4]);
                let index = read_u16(chunk, at);
                let rel_word = read_u16(chunk, at + 6);
                at += 8;
                let Some(reg) = reg else {
                    return Err(AgalError::InvalidHeader);
                };
                if reg == RegType::Output {
                    return Err(AgalError::ReadOutputRegister {
                        operand: operand_number,
                        token,
                        shader_type,
                    });
                }
                if reg == RegType::Sampler {
                    return Err(AgalError::SamplerAsSource {
                        operand: operand_number,
                        token,
                        shader_type,
                    });
                }
                if reg == RegType::FragmentRegister {
                    let within = register_limit(RegType::FragmentRegister, shader_type, version)
                        .map_or(false, |limit| index <= limit);
                    if !within {
                        return Err(AgalError::WriteFragmentRegister {
                            operand: format!("source operand {operand_number}"),
                            token,
                            shader_type,
                        });
                    }
                }
                if rel_word & (1 << 15) != 0 {
                    if shader_type == ShaderType::Fragment {
                        return Err(AgalError::IndirectNotAllowed {
                            operand: operand_number,
                            token,
                            shader_type,
                        });
                    }
                    // Ruffle checks the *source* register type (the array
                    // being indexed, e.g. `vc` in `vc[va0.x+0]`), not the
                    // index register type.
                    if reg != RegType::Constant {
                        return Err(AgalError::IndirectOnlyIntoConstants {
                            operand: operand_number,
                            token,
                            shader_type,
                        });
                    }
                }
            }
        }
    }
    if (bytes.len() - 7) % 24 != 0 {
        // A trailing partial instruction: Ruffle's `read_exact` fails after
        // validating the whole tokens before it.
        return Err(AgalError::Truncated {
            expected: 7 + ((bytes.len() - 7) / 24 + 1) * 24,
            got: bytes.len(),
        });
    }
    Ok(())
}

/// Sampler-consistency pass (Ruffle `extract_sampler_configs`): a second
/// use of a sampler register must repeat the same wrapping/filter/mipmap
/// config. Sampler fields carrying the ignore-sampler bit are skipped.
pub fn validate_sampler_configs(bytes: &[u8]) -> Result<(), AgalError> {
    let shader_type = ShaderType::from_code(bytes.get(6).copied().unwrap_or(1))
        .unwrap_or(ShaderType::Fragment);
    let mut configs: Vec<(u16, (u32, u32, u32))> = Vec::new();
    for (token_index, chunk) in bytes.get(7..).unwrap_or(&[]).chunks_exact(24).enumerate() {
        let token = token_index + 1;
        let Some(op) = Op::from_code(chunk[0]) else {
            continue;
        };
        if !op.info().special_tex {
            continue;
        }
        // Texture opcodes keep the sampler in the source-2 slot.
        let index = read_u16(chunk, 16);
        let bits = read_u32(chunk, 20);
        if (bits >> 16) & 0x4 != 0 {
            // `ignoresampler`: the previous sampler value is kept, so this
            // use neither sets nor checks the config.
            continue;
        }
        let config = ((bits >> 20) & 0xf, (bits >> 24) & 0xf, (bits >> 28) & 0xf);
        match configs.iter().find(|(i, _)| *i == index) {
            Some((_, previous)) if *previous != config => {
                return Err(AgalError::SamplerConfigMismatch { token, shader_type });
            }
            Some(_) => {}
            None => configs.push((index, config)),
        }
    }
    Ok(())
}

impl AgalError {
    /// Flash's error class, code and message for an upload failure (Ruffle
    /// `make_agal_upload_error` + `error_messages.rs`).
    pub fn flash_error(&self) -> (&'static str, u32, String) {
        let full = |code: u32, message: String| format!("Error #{code}: {message}");
        match self {
            AgalError::EmptyProgram => (
                "ArgumentError",
                3615,
                full(
                    3615,
                    "AGAL validation failed: Program size below minimum length for  program."
                        .to_string(),
                ),
            ),
            AgalError::InvalidHeader | AgalError::Truncated { .. } => (
                "ArgumentError",
                3612,
                full(3612, "Programs must be in little endian format.".to_string()),
            ),
            AgalError::InvalidVersion | AgalError::InvalidShaderType => (
                "Error",
                3615,
                full(
                    3615,
                    "AGAL validation failed: Program size below minimum length for fragment program."
                        .to_string(),
                ),
            ),
            AgalError::MinimumLength(shader_type) => (
                "Error",
                3615,
                full(
                    3615,
                    format!(
                        "AGAL validation failed: Program size below minimum length for {shader_type} program."
                    ),
                ),
            ),
            AgalError::InvalidOpcode { .. } => {
                ("Error", 3620, full(3620, self.to_string()))
            }
            AgalError::SamplerAsSource { .. } => {
                ("Error", 3638, full(3638, self.to_string()))
            }
            AgalError::IndirectNotAllowed { .. } => {
                ("Error", 3639, full(3639, self.to_string()))
            }
            AgalError::IndirectOnlyIntoConstants { .. } => {
                ("Error", 3640, full(3640, self.to_string()))
            }
            AgalError::ReadOutputRegister { .. } => {
                ("Error", 3646, full(3646, self.to_string()))
            }
            AgalError::WriteSamplerRegister { .. } => {
                ("Error", 3649, full(3649, self.to_string()))
            }
            AgalError::WriteAttributeRegister { .. } => {
                ("Error", 3651, full(3651, self.to_string()))
            }
            AgalError::WriteConstantRegister { .. } => {
                ("Error", 3652, full(3652, self.to_string()))
            }
            AgalError::SamplerConfigMismatch { .. } => {
                ("Error", 3696, full(3696, self.to_string()))
            }
            AgalError::WriteFragmentRegister { .. } => {
                ("Error", 3749, full(3749, self.to_string()))
            }
            AgalError::Assemble { .. } => ("Error", 2006, full(2006, self.to_string())),
        }
    }
}

