//! Clean-room AVM2 / ABC bytecode container parser.
//!
//! Parses the ABC payloads carried by SWF `DoAbc`/`DoAbc2` tags: a u16
//! minor/major version pair, a typed constant pool (ints, uints, doubles,
//! UTF-8 strings, namespaces, namespace sets, multinames), method infos,
//! metadata, instance/class/script infos, method bodies (code bytes,
//! exception table, traits) — all indices and counts are variable-length
//! u30 values (LEB128-style: 7 bits per byte, high bit = continuation,
//! at most 5 bytes).
//!
//! The parser is fully bounds-checked: malformed input yields
//! [`AbcError`] values, never panics, and hostile counts cannot trigger
//! pathological allocations (vector capacities are capped by the bytes
//! actually remaining).
//!
//! Opcode decoding is available via [`decode_code`] / [`Cursor::read_op`];
//! the container parser itself keeps method-body code as raw bytes.

use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Errors produced while parsing an ABC container. All carry the byte offset
/// (from the start of the input) at which the problem was detected.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum AbcError {
    /// Input ended in the middle of a value.
    Eof { offset: usize },
    /// A count field is impossibly large for the remaining input.
    CountTooLarge { what: &'static str, count: u64, offset: usize },
    /// A namespace constant carried an unknown kind byte.
    InvalidNamespaceKind { kind: u8, offset: usize },
    /// A multiname constant carried an unknown kind byte.
    InvalidMultinameKind { kind: u8, offset: usize },
    /// A default/optional value carried an unknown kind byte.
    InvalidDefaultValueKind { kind: u8, offset: usize },
    /// A trait carried an unknown kind (low nibble of the flags byte).
    InvalidTraitKind { kind: u8, offset: usize },
    /// A string constant was not valid UTF-8.
    InvalidUtf8 { offset: usize },
    /// An AVM2 opcode byte is not a known instruction.
    InvalidOpcode { byte: u8, offset: usize },
    /// A method declared more optional parameters than parameters.
    TooManyOptionalParams { param_count: u32, optional_count: u32, offset: usize },
    /// A method body referenced a method info index out of range.
    MethodIndexOutOfBounds { method_index: u32, method_count: usize, offset: usize },
    /// Two method bodies referenced the same method info.
    DuplicateMethodBody { method_index: u32, offset: usize },
}

impl fmt::Display for AbcError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Eof { offset } => write!(f, "unexpected end of input at offset {offset}"),
            Self::CountTooLarge { what, count, offset } => {
                write!(f, "{what} count {count} too large for remaining input at offset {offset}")
            }
            Self::InvalidNamespaceKind { kind, offset } => {
                write!(f, "invalid namespace kind 0x{kind:02x} at offset {offset}")
            }
            Self::InvalidMultinameKind { kind, offset } => {
                write!(f, "invalid multiname kind 0x{kind:02x} at offset {offset}")
            }
            Self::InvalidDefaultValueKind { kind, offset } => {
                write!(f, "invalid default-value kind 0x{kind:02x} at offset {offset}")
            }
            Self::InvalidTraitKind { kind, offset } => {
                write!(f, "invalid trait kind {kind} at offset {offset}")
            }
            Self::InvalidUtf8 { offset } => write!(f, "invalid UTF-8 string at offset {offset}"),
            Self::InvalidOpcode { byte, offset } => {
                write!(f, "invalid opcode 0x{byte:02x} at offset {offset}")
            }
            Self::TooManyOptionalParams { param_count, optional_count, offset } => {
                write!(
                    f,
                    "method has {optional_count} optional params but only {param_count} params \
                     at offset {offset}"
                )
            }
            Self::MethodIndexOutOfBounds { method_index, method_count, offset } => {
                write!(f, "method body references method index {method_index} (of {method_count}) at offset {offset}")
            }
            Self::DuplicateMethodBody { method_index, offset } => {
                write!(f, "duplicate method body for method index {method_index} at offset {offset}")
            }
        }
    }
}

impl std::error::Error for AbcError {}

pub type AbcResult<T> = Result<T, AbcError>;

// ---------------------------------------------------------------------------
// Bounds-checked cursor
// ---------------------------------------------------------------------------

/// A bounds-checked, little-endian read cursor over an ABC byte slice.
#[derive(Debug, Clone)]
pub struct Cursor<'a> {
    data: &'a [u8],
    pos: usize,
    lossy_utf8: bool,
}

impl<'a> Cursor<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            lossy_utf8: false,
        }
    }

    fn new_lossy(data: &'a [u8]) -> Self {
        Self {
            data,
            pos: 0,
            lossy_utf8: true,
        }
    }

    pub fn offset(&self) -> usize {
        self.pos
    }

    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }

    fn eof(&self) -> AbcError {
        AbcError::Eof { offset: self.pos }
    }

    pub fn read_u8(&mut self) -> AbcResult<u8> {
        let b = self.data.get(self.pos).copied().ok_or_else(|| self.eof())?;
        self.pos += 1;
        Ok(b)
    }

    pub fn read_u16(&mut self) -> AbcResult<u16> {
        let b = self.data.get(self.pos..self.pos + 2).ok_or_else(|| self.eof())?;
        self.pos += 2;
        Ok(u16::from_le_bytes([b[0], b[1]]))
    }

    /// Variable-length unsigned integer: 7 bits per byte, little-endian group
    /// order, high bit signals continuation. At most 5 bytes are consumed;
    /// overflow bits beyond 32 are discarded (matching on-wire encodings of
    /// negative i32 constants, which use the full 5 bytes).
    pub fn read_u30(&mut self) -> AbcResult<u32> {
        let mut val: u64 = 0;
        for shift in (0..35usize).step_by(7) {
            let byte = self.read_u8()?;
            val |= (u64::from(byte) & 0x7f) << shift;
            if byte & 0x80 == 0 {
                return Ok(val as u32);
            }
        }
        Ok(val as u32)
    }

    /// Signed i32 stored as a u30 stream; the value is *not* sign-extended,
    /// negative constants occupy the full 5-byte encoding.
    pub fn read_i32(&mut self) -> AbcResult<i32> {
        Ok(self.read_u30()? as i32)
    }

    /// 24-bit little-endian signed offset (branch targets).
    pub fn read_i24(&mut self) -> AbcResult<i32> {
        let b0 = self.read_u8()? as i32;
        let b1 = self.read_u8()? as i32;
        let b2 = self.read_u8()? as i8 as i32;
        Ok(b0 | (b1 << 8) | (b2 << 16))
    }

    pub fn read_f64(&mut self) -> AbcResult<f64> {
        let b = self.data.get(self.pos..self.pos + 8).ok_or_else(|| self.eof())?;
        self.pos += 8;
        let mut a = [0u8; 8];
        a.copy_from_slice(b);
        Ok(f64::from_bits(u64::from_le_bytes(a)))
    }

    pub fn read_bytes(&mut self, len: usize) -> AbcResult<&'a [u8]> {
        let end = self.pos.checked_add(len).ok_or_else(|| self.eof())?;
        let b = self.data.get(self.pos..end).ok_or_else(|| self.eof())?;
        self.pos = end;
        Ok(b)
    }

    /// u30-prefixed UTF-8 string.
    pub fn read_string(&mut self) -> AbcResult<String> {
        let len = self.read_u30()? as usize;
        let bytes = self.read_bytes(len)?;
        if self.lossy_utf8 {
            Ok(String::from_utf8_lossy(bytes).into_owned())
        } else {
            let s = std::str::from_utf8(bytes)
                .map_err(|_| AbcError::InvalidUtf8 { offset: self.pos - len })?;
            Ok(s.to_owned())
        }
    }

    /// Read `len` elements via `f`. Capacity is capped by the remaining
    /// input (every element consumes at least one byte), so a hostile count
    /// can never force a huge allocation; it simply runs out of bytes.
    fn read_vec<T>(
        &mut self,
        len: u32,
        mut f: impl FnMut(&mut Self) -> AbcResult<T>,
    ) -> AbcResult<Vec<T>> {
        let mut out: Vec<T> = Vec::new();
        let cap = (len as usize).min(self.remaining());
        if cap > 0 {
            out.try_reserve(cap).map_err(|_| AbcError::Eof { offset: self.pos })?;
        }
        for _ in 0..len {
            out.push(f(self)?);
        }
        Ok(out)
    }

    /// u30-prefixed vector of u30 indices.
    fn read_index_vec(&mut self) -> AbcResult<Vec<u32>> {
        let len = self.read_u30()?;
        self.read_vec(len, Self::read_u30)
    }

    /// u30-prefixed vector of traits.
    fn read_trait_vec(&mut self) -> AbcResult<Vec<Trait>> {
        let len = self.read_u30()?;
        self.read_vec(len, Self::read_trait)
    }
}

// ---------------------------------------------------------------------------
// Constant pool
// ---------------------------------------------------------------------------

/// A namespace constant: a kind byte plus an index into the string pool.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Namespace {
    pub kind: u8,
    /// Index into [`ConstantPool::strings`].
    pub name: u32,
}

impl Namespace {
    pub fn kind_name(&self) -> &'static str {
        match self.kind {
            0x05 => "private",
            0x08 => "namespace",
            0x16 => "package",
            0x17 => "package_internal",
            0x18 => "protected",
            0x19 => "explicit",
            0x1a => "static_protected",
            _ => "unknown",
        }
    }

    fn is_known_kind(kind: u8) -> bool {
        matches!(kind, 0x05 | 0x08 | 0x16..=0x1a)
    }
}

/// A multiname constant. Index fields refer to the pool vectors named after
/// their Rust types (`name` -> strings, `namespace` -> namespaces,
/// `namespace_set` -> namespace_sets, etc.).
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Multiname {
    QName { namespace: u32, name: u32 },
    QNameA { namespace: u32, name: u32 },
    RTQName { name: u32 },
    RTQNameA { name: u32 },
    RTQNameL,
    RTQNameLA,
    Multiname { name: u32, namespace_set: u32 },
    MultinameA { name: u32, namespace_set: u32 },
    MultinameL { namespace_set: u32 },
    MultinameLA { namespace_set: u32 },
    TypeName { base_type: u32, parameters: Vec<u32> },
}

/// Default (optional-parameter / trait initial-value) constants. The u32
/// payloads index the corresponding typed pool vector.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DefaultValue {
    Undefined,
    Int(u32),
    Uint(u32),
    Double(u32),
    String(u32),
    True,
    False,
    Null,
    Private(u32),
    Namespace(u32),
    Package(u32),
    PackageInternal(u32),
    Protected(u32),
    Explicit(u32),
    StaticProtected(u32),
}

/// The seven typed constant-pool vectors. Every index used elsewhere in the
/// file is an index into exactly one of these vectors.
#[derive(Debug, Clone, Default)]
pub struct ConstantPool {
    pub ints: Vec<i32>,
    pub uints: Vec<u32>,
    pub doubles: Vec<f64>,
    pub strings: Vec<String>,
    pub namespaces: Vec<Namespace>,
    pub namespace_sets: Vec<Vec<u32>>,
    pub multinames: Vec<Multiname>,
}

impl ConstantPool {
    pub fn string(&self, i: u32) -> Option<&str> {
        self.strings.get(i as usize).map(String::as_str)
    }
    pub fn int(&self, i: u32) -> Option<i32> {
        self.ints.get(i as usize).copied()
    }
    pub fn uint(&self, i: u32) -> Option<u32> {
        self.uints.get(i as usize).copied()
    }
    pub fn double(&self, i: u32) -> Option<f64> {
        self.doubles.get(i as usize).copied()
    }
    pub fn namespace(&self, i: u32) -> Option<&Namespace> {
        self.namespaces.get(i as usize)
    }
    pub fn multiname(&self, i: u32) -> Option<&Multiname> {
        self.multinames.get(i as usize)
    }
    /// Resolve a namespace index to its name string.
    pub fn namespace_name(&self, i: u32) -> Option<&str> {
        self.namespaces.get(i as usize).and_then(|ns| self.string(ns.name))
    }
}

// ---------------------------------------------------------------------------
// Container structures
// ---------------------------------------------------------------------------

/// Method flags (byte 4 of a method info).
pub mod method_flags {
    pub const NEED_ARGUMENTS: u8 = 1 << 0;
    pub const NEED_ACTIVATION: u8 = 1 << 1;
    pub const NEED_REST: u8 = 1 << 2;
    pub const HAS_OPTIONAL: u8 = 1 << 3;
    pub const IGNORE_REST: u8 = 1 << 4;
    pub const NATIVE: u8 = 1 << 5;
    pub const SET_DXNS: u8 = 1 << 6;
    pub const HAS_PARAM_NAMES: u8 = 1 << 7;
}

#[derive(Debug, Clone)]
pub struct MethodInfo {
    pub param_count: u32,
    /// Multiname index of the return type.
    pub return_type: u32,
    /// Multiname indices, one per parameter.
    pub params: Vec<u32>,
    /// String index of the method name.
    pub name: u32,
    pub flags: u8,
    /// When [`method_flags::HAS_OPTIONAL`] is set: default values for the
    /// *last* `optional_defaults.len()` parameters, in order.
    pub optional_defaults: Vec<DefaultValue>,
    /// Present when [`method_flags::HAS_PARAM_NAMES`] is set; string indices.
    pub param_names: Option<Vec<u32>>,
}

impl MethodInfo {
    pub fn has_optional(&self) -> bool {
        self.flags & method_flags::HAS_OPTIONAL != 0
    }
    pub fn has_param_names(&self) -> bool {
        self.flags & method_flags::HAS_PARAM_NAMES != 0
    }
    pub fn need_arguments(&self) -> bool {
        self.flags & method_flags::NEED_ARGUMENTS != 0
    }
    pub fn need_activation(&self) -> bool {
        self.flags & method_flags::NEED_ACTIVATION != 0
    }
    pub fn native(&self) -> bool {
        self.flags & method_flags::NATIVE != 0
    }
}

#[derive(Debug, Clone)]
pub struct Metadata {
    /// String index of the metadata name.
    pub name: u32,
    /// (key, value) pairs; both are string indices.
    pub items: Vec<(u32, u32)>,
}

/// Instance flags (byte 3 of an instance info).
pub mod instance_flags {
    pub const SEALED: u8 = 0x01;
    pub const FINAL: u8 = 0x02;
    pub const INTERFACE: u8 = 0x04;
    pub const HAS_PROTECTED_NAMESPACE: u8 = 0x08;
}

#[derive(Debug, Clone)]
pub struct InstanceInfo {
    /// String index of the class name.
    pub name: u32,
    /// String index of the super-class name.
    pub super_name: u32,
    pub flags: u8,
    /// Namespace index, present when `HAS_PROTECTED_NAMESPACE` is set.
    pub protected_namespace: Option<u32>,
    /// Namespace indices.
    pub interfaces: Vec<u32>,
    /// Method index of the instance initializer.
    pub init_method: u32,
    pub traits: Vec<Trait>,
}

impl InstanceInfo {
    pub fn is_sealed(&self) -> bool {
        self.flags & instance_flags::SEALED != 0
    }
    pub fn is_final(&self) -> bool {
        self.flags & instance_flags::FINAL != 0
    }
    pub fn is_interface(&self) -> bool {
        self.flags & instance_flags::INTERFACE != 0
    }
    pub fn has_protected_namespace(&self) -> bool {
        self.flags & instance_flags::HAS_PROTECTED_NAMESPACE != 0
    }
}

#[derive(Debug, Clone)]
pub struct ClassInfo {
    /// Method index of the class initializer.
    pub init_method: u32,
    pub traits: Vec<Trait>,
}

#[derive(Debug, Clone)]
pub struct ScriptInfo {
    /// Method index of the script initializer.
    pub init_method: u32,
    pub traits: Vec<Trait>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Exception {
    pub from_offset: u32,
    pub to_offset: u32,
    pub target_offset: u32,
    /// Multiname index of the exception type.
    pub type_name: u32,
    /// Multiname index of the caught variable name.
    pub variable_name: u32,
}

#[derive(Debug, Clone)]
pub struct MethodBody {
    /// Index into [`AbcFile::methods`].
    pub method: u32,
    pub max_stack: u32,
    pub num_locals: u32,
    pub init_scope_depth: u32,
    pub max_scope_depth: u32,
    pub code: Vec<u8>,
    pub exceptions: Vec<Exception>,
    pub traits: Vec<Trait>,
}

/// Trait flags byte: kind is the low nibble; bit 6 marks metadata presence,
/// bit 4 `final`, bit 5 `override`.
pub mod trait_flags {
    pub const HAS_METADATA: u8 = 0x40;
    pub const FINAL: u8 = 0x10;
    pub const OVERRIDE: u8 = 0x20;
}

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum TraitKind {
    Slot { slot_id: u32, type_name: u32, value: Option<DefaultValue> },
    Method { disp_id: u32, method: u32 },
    Getter { disp_id: u32, method: u32 },
    Setter { disp_id: u32, method: u32 },
    Class { slot_id: u32, class: u32 },
    Function { slot_id: u32, function: u32 },
    Const { slot_id: u32, type_name: u32, value: Option<DefaultValue> },
}

#[derive(Debug, Clone)]
pub struct Trait {
    /// String index of the trait name.
    pub name: u32,
    pub kind: TraitKind,
    /// Indices into [`AbcFile::metadata`]; empty unless the flags byte has
    /// [`trait_flags::HAS_METADATA`] set.
    pub metadata: Vec<u32>,
    pub flags: u8,
}

impl Trait {
    pub fn is_final(&self) -> bool {
        self.flags & trait_flags::FINAL != 0
    }
    pub fn is_override(&self) -> bool {
        self.flags & trait_flags::OVERRIDE != 0
    }
}

// ---------------------------------------------------------------------------
// The parsed file
// ---------------------------------------------------------------------------

#[derive(Debug, Clone)]
pub struct AbcFile {
    pub minor_version: u16,
    pub major_version: u16,
    pub constant_pool: ConstantPool,
    pub methods: Vec<MethodInfo>,
    pub metadata: Vec<Metadata>,
    pub instances: Vec<InstanceInfo>,
    pub classes: Vec<ClassInfo>,
    pub scripts: Vec<ScriptInfo>,
    pub method_bodies: Vec<MethodBody>,
    /// Method bodies dropped during parsing because their linkage is broken
    /// (out-of-range or duplicate method index). Flash surfaces these as
    /// VerifyErrors (#1027/#1121) when the owning class is defined.
    pub body_issues: Vec<BodyIssue>,
}

/// A broken method-body linkage record (see [`AbcFile::body_issues`]).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct BodyIssue {
    /// The (possibly invalid) method info index the body referenced.
    pub method: u32,
    /// 0 = method index out of range (#1027), 1 = duplicate body (#1121).
    pub kind: u8,
    /// Method count at parse time (for the #1027 message).
    pub count: u32,
}

/// Resolved qualified name (namespace may be absent for runtime qnames).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct QNameRef<'a> {
    pub namespace: Option<&'a str>,
    pub name: &'a str,
}

/// Counts for quick diagnostics.
#[derive(Debug, Clone, Copy, Default)]
pub struct AbcSummary {
    pub minor_version: u16,
    pub major_version: u16,
    pub ints: usize,
    pub uints: usize,
    pub doubles: usize,
    pub strings: usize,
    pub namespaces: usize,
    pub namespace_sets: usize,
    pub multinames: usize,
    pub methods: usize,
    pub metadata: usize,
    pub instances: usize,
    pub classes: usize,
    pub scripts: usize,
    pub method_bodies: usize,
    pub traits: usize,
}

impl fmt::Display for AbcSummary {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "ABC v{}:{} pool[int={} uint={} dbl={} str={} ns={} nss={} mn={}] \
             methods={} metadata={} instances={} classes={} scripts={} bodies={} traits={}",
            self.minor_version, self.major_version,
            self.ints, self.uints, self.doubles, self.strings,
            self.namespaces, self.namespace_sets, self.multinames,
            self.methods, self.metadata, self.instances, self.classes,
            self.scripts, self.method_bodies, self.traits,
        )
    }
}

impl AbcFile {
    /// Parse a complete ABC container. Never panics on malformed input.
    pub fn parse(data: &[u8]) -> AbcResult<Self> {
        Self::parse_internal(data, false)
    }

    /// Parse ABC with Flash's replacement-character handling for malformed
    /// constant-pool strings. Structural errors are still rejected.
    pub fn parse_lossy(data: &[u8]) -> AbcResult<Self> {
        Self::parse_internal(data, true)
    }

    fn parse_internal(data: &[u8], lossy_utf8: bool) -> AbcResult<Self> {
        let mut cur = if lossy_utf8 {
            Cursor::new_lossy(data)
        } else {
            Cursor::new(data)
        };
        let minor_version = cur.read_u16()?;
        let major_version = cur.read_u16()?;

        // Constant pool: seven typed vectors, each stored as (count + 1).
        let mut pool = ConstantPool::default();
        // Constant-pool entries are 1-based in ABC: index 0 is an implicit
        // sentinel (empty string, zero, etc.). Read the stored entries and
        // prepend that sentinel so raw indices from the bytecode can index
        // the vectors directly.
        pool.ints = cur.read_u30_vec_sub1(Cursor::read_i32)?;
        pool.ints.insert(0, 0);
        pool.uints = cur.read_u30_vec_sub1(Cursor::read_u30)?;
        pool.uints.insert(0, 0);
        pool.doubles = cur.read_u30_vec_sub1(Cursor::read_f64)?;
        pool.doubles.insert(0, 0.0);
        pool.strings = cur.read_u30_vec_sub1(Cursor::read_string)?;
        pool.strings.insert(0, String::new());
        pool.namespaces = cur.read_u30_vec_sub1(Cursor::read_namespace)?;
        pool.namespaces.insert(0, Namespace { kind: 0, name: 0 });
        pool.namespace_sets = cur.read_u30_vec_sub1(Cursor::read_index_vec)?;
        pool.namespace_sets.insert(0, Vec::new());
        pool.multinames = cur.read_u30_vec_sub1(Cursor::read_multiname)?;
        pool.multinames.insert(0, Multiname::QName { namespace: 0, name: 0 });

        let methods = cur.read_index_vec_counted(Cursor::read_method)?;
        let metadata = cur.read_index_vec_counted(Cursor::read_metadata)?;
        let instances = cur.read_index_vec_counted(Cursor::read_instance)?;

        // The class list has no length prefix: it holds exactly one entry
        // per instance.
        let class_count = instances.len();
        if class_count > u32::MAX as usize {
            return Err(AbcError::CountTooLarge {
                what: "class",
                count: class_count as u64,
                offset: cur.offset(),
            });
        }
        let classes = cur.read_vec_u32(class_count as u32, Cursor::read_class)?;
        let scripts = cur.read_index_vec_counted(Cursor::read_script)?;
        let method_bodies = cur.read_index_vec_counted(Cursor::read_method_body)?;

        // Cross-check method body <-> method info linkage. Out-of-range and
        // duplicate bodies are dropped and recorded (Flash raises VerifyError
        // #1027/#1121 when the owning class is defined instead of rejecting
        // the whole ABC).
        let mut seen = vec![false; methods.len()];
        let mut body_issues: Vec<BodyIssue> = Vec::new();
        let mut kept: Vec<MethodBody> = Vec::with_capacity(method_bodies.len());
        for body in method_bodies {
            let idx = body.method as usize;
            if idx >= methods.len() {
                body_issues.push(BodyIssue {
                    method: body.method,
                    kind: 0,
                    count: methods.len() as u32,
                });
                kept.push(body);
                continue;
            }
            if seen[idx] {
                body_issues.push(BodyIssue {
                    method: body.method,
                    kind: 1,
                    count: 0,
                });
                kept.push(body);
                continue;
            }
            seen[idx] = true;
            kept.push(body);
        }

        Ok(Self {
            minor_version,
            major_version,
            constant_pool: pool,
            methods,
            metadata,
            instances,
            classes,
            scripts,
            method_bodies: kept,
            body_issues,
        })
    }

    pub fn string(&self, i: u32) -> Option<&str> {
        self.constant_pool.string(i)
    }
    pub fn multiname(&self, i: u32) -> Option<&Multiname> {
        self.constant_pool.multiname(i)
    }
    pub fn namespace(&self, i: u32) -> Option<&Namespace> {
        self.constant_pool.namespace(i)
    }
    pub fn namespace_name(&self, i: u32) -> Option<&str> {
        self.constant_pool.namespace_name(i)
    }
    pub fn method_name(&self, i: u32) -> Option<&str> {
        self.methods.get(i as usize).and_then(|m| self.string(m.name))
    }

    /// Resolve a multiname index to a qualified name when the multiname is
    /// of a QName family (QName, QNameA, RTQName, RTQNameA).
    pub fn qname(&self, i: u32) -> Option<QNameRef<'_>> {
        match self.multiname(i)? {
            Multiname::QName { namespace, name } | Multiname::QNameA { namespace, name } => {
                Some(QNameRef {
                    namespace: self.namespace_name(*namespace),
                    name: self.string(*name)?,
                })
            }
            Multiname::RTQName { name } | Multiname::RTQNameA { name } => {
                Some(QNameRef { namespace: None, name: self.string(*name)? })
            }
            _ => None,
        }
    }

    /// Total trait count across instances, classes, scripts and bodies.
    pub fn trait_count(&self) -> usize {
        self.instances.iter().map(|i| i.traits.len()).sum::<usize>()
            + self.classes.iter().map(|c| c.traits.len()).sum::<usize>()
            + self.scripts.iter().map(|s| s.traits.len()).sum::<usize>()
            + self.method_bodies.iter().map(|b| b.traits.len()).sum::<usize>()
    }

    pub fn summary(&self) -> AbcSummary {
        let p = &self.constant_pool;
        AbcSummary {
            minor_version: self.minor_version,
            major_version: self.major_version,
            ints: p.ints.len().saturating_sub(1),
            uints: p.uints.len().saturating_sub(1),
            doubles: p.doubles.len().saturating_sub(1),
            strings: p.strings.len().saturating_sub(1),
            namespaces: p.namespaces.len().saturating_sub(1),
            namespace_sets: p.namespace_sets.len().saturating_sub(1),
            multinames: p.multinames.len().saturating_sub(1),
            methods: self.methods.len(),
            metadata: self.metadata.len(),
            instances: self.instances.len(),
            classes: self.classes.len(),
            scripts: self.scripts.len(),
            method_bodies: self.method_bodies.len(),
            traits: self.trait_count(),
        }
    }
}

// ---------------------------------------------------------------------------
// Element readers (private)
// ---------------------------------------------------------------------------

impl<'a> Cursor<'a> {
    /// Pool vector stored as (count + 1); 0 or 1 both mean "empty".
    fn read_u30_vec_sub1<T>(&mut self, mut f: impl FnMut(&mut Self) -> AbcResult<T>) -> AbcResult<Vec<T>> {
        let stored = self.read_u30()?;
        let len = stored.saturating_sub(1);
        self.read_vec(len, &mut f)
    }

    /// u30-prefixed vector of `T`.
    fn read_index_vec_counted<T>(&mut self, mut f: impl FnMut(&mut Self) -> AbcResult<T>) -> AbcResult<Vec<T>> {
        let len = self.read_u30()?;
        self.read_vec(len, &mut f)
    }

    fn read_vec_u32<T>(&mut self, len: u32, mut f: impl FnMut(&mut Self) -> AbcResult<T>) -> AbcResult<Vec<T>> {
        self.read_vec(len, &mut f)
    }

    fn read_namespace(&mut self) -> AbcResult<Namespace> {
        let offset = self.offset();
        let kind = self.read_u8()?;
        if !Namespace::is_known_kind(kind) {
            return Err(AbcError::InvalidNamespaceKind { kind, offset });
        }
        let name = self.read_u30()?;
        Ok(Namespace { kind, name })
    }

    fn read_multiname(&mut self) -> AbcResult<Multiname> {
        let offset = self.offset();
        let kind = self.read_u8()?;
        Ok(match kind {
            0x07 => Multiname::QName { namespace: self.read_u30()?, name: self.read_u30()? },
            0x0d => Multiname::QNameA { namespace: self.read_u30()?, name: self.read_u30()? },
            0x0f => Multiname::RTQName { name: self.read_u30()? },
            0x10 => Multiname::RTQNameA { name: self.read_u30()? },
            0x11 => Multiname::RTQNameL,
            0x12 => Multiname::RTQNameLA,
            0x09 => Multiname::Multiname { name: self.read_u30()?, namespace_set: self.read_u30()? },
            0x0e => Multiname::MultinameA { name: self.read_u30()?, namespace_set: self.read_u30()? },
            0x1b => Multiname::MultinameL { namespace_set: self.read_u30()? },
            0x1c => Multiname::MultinameLA { namespace_set: self.read_u30()? },
            0x1d => {
                let base_type = self.read_u30()?;
                let parameters = self.read_index_vec()?;
                Multiname::TypeName { base_type, parameters }
            }
            _ => return Err(AbcError::InvalidMultinameKind { kind, offset }),
        })
    }

    fn read_constant_value(&mut self) -> AbcResult<DefaultValue> {
        let index = self.read_u30()?;
        self.read_default_value_with_index(index)
    }

    fn read_default_value_with_index(&mut self, index: u32) -> AbcResult<DefaultValue> {
        let offset = self.offset();
        let kind = self.read_u8()?;
        Ok(match kind {
            0x00 => DefaultValue::Undefined,
            0x01 => DefaultValue::String(index),
            0x03 => DefaultValue::Int(index),
            0x04 => DefaultValue::Uint(index),
            0x05 => DefaultValue::Private(index),
            0x06 => DefaultValue::Double(index),
            0x08 => DefaultValue::Namespace(index),
            0x0a => DefaultValue::False,
            0x0b => DefaultValue::True,
            0x0c => DefaultValue::Null,
            0x16 => DefaultValue::Package(index),
            0x17 => DefaultValue::PackageInternal(index),
            0x18 => DefaultValue::Protected(index),
            0x19 => DefaultValue::Explicit(index),
            0x1a => DefaultValue::StaticProtected(index),
            _ => return Err(AbcError::InvalidDefaultValueKind { kind, offset }),
        })
    }

    /// Trait slot/const initial value: a zero index means "no value" (and no
    /// kind byte follows); otherwise a kind byte follows the index.
    fn read_optional_value(&mut self) -> AbcResult<Option<DefaultValue>> {
        let index = self.read_u30()?;
        if index == 0 {
            Ok(None)
        } else {
            Ok(Some(self.read_default_value_with_index(index)?))
        }
    }

    fn read_method(&mut self) -> AbcResult<MethodInfo> {
        let param_count = self.read_u30()?;
        let return_type = self.read_u30()?;
        let params = self.read_vec(param_count, Self::read_u30)?;
        let name = self.read_u30()?;
        let flags = self.read_u8()?;

        let mut optional_defaults = Vec::new();
        if flags & method_flags::HAS_OPTIONAL != 0 {
            let optional_count = self.read_u30()?;
            if optional_count > param_count {
                return Err(AbcError::TooManyOptionalParams {
                    param_count,
                    optional_count,
                    offset: self.offset(),
                });
            }
            optional_defaults = self.read_vec(optional_count, Self::read_constant_value)?;
        }

        let param_names = if flags & method_flags::HAS_PARAM_NAMES != 0 {
            Some(self.read_vec(param_count, Self::read_u30)?)
        } else {
            None
        };

        Ok(MethodInfo { param_count, return_type, params, name, flags, optional_defaults, param_names })
    }

    fn read_metadata(&mut self) -> AbcResult<Metadata> {
        let name = self.read_u30()?;
        let num_items = self.read_u30()?;
        // Wire layout: all keys followed by all values.
        let total = num_items.saturating_mul(2);
        if num_items > 0 && total / 2 != num_items {
            return Err(AbcError::CountTooLarge { what: "metadata", count: u64::from(num_items), offset: self.offset() });
        }
        let flat = self.read_vec(total, Self::read_u30)?;
        let n = num_items as usize;
        let items = (0..n).map(|i| (flat[i], flat[n + i])).collect();
        Ok(Metadata { name, items })
    }

    fn read_instance(&mut self) -> AbcResult<InstanceInfo> {
        let name = self.read_u30()?;
        let super_name = self.read_u30()?;
        let flags = self.read_u8()?;
        let protected_namespace = if flags & instance_flags::HAS_PROTECTED_NAMESPACE != 0 {
            Some(self.read_u30()?)
        } else {
            None
        };
        let interfaces = self.read_index_vec()?;
        let init_method = self.read_u30()?;
        let traits = self.read_trait_vec()?;
        Ok(InstanceInfo { name, super_name, flags, protected_namespace, interfaces, init_method, traits })
    }

    fn read_class(&mut self) -> AbcResult<ClassInfo> {
        let init_method = self.read_u30()?;
        let traits = self.read_trait_vec()?;
        Ok(ClassInfo { init_method, traits })
    }

    fn read_script(&mut self) -> AbcResult<ScriptInfo> {
        let init_method = self.read_u30()?;
        let traits = self.read_trait_vec()?;
        Ok(ScriptInfo { init_method, traits })
    }

    fn read_exception(&mut self) -> AbcResult<Exception> {
        Ok(Exception {
            from_offset: self.read_u30()?,
            to_offset: self.read_u30()?,
            target_offset: self.read_u30()?,
            type_name: self.read_u30()?,
            variable_name: self.read_u30()?,
        })
    }

    fn read_trait(&mut self) -> AbcResult<Trait> {
        let name = self.read_u30()?;
        let offset = self.offset();
        let flags = self.read_u8()?;
        let kind = match flags & 0x0f {
            0 => TraitKind::Slot {
                slot_id: self.read_u30()?,
                type_name: self.read_u30()?,
                value: self.read_optional_value()?,
            },
            1 => TraitKind::Method { disp_id: self.read_u30()?, method: self.read_u30()? },
            2 => TraitKind::Getter { disp_id: self.read_u30()?, method: self.read_u30()? },
            3 => TraitKind::Setter { disp_id: self.read_u30()?, method: self.read_u30()? },
            4 => TraitKind::Class { slot_id: self.read_u30()?, class: self.read_u30()? },
            5 => TraitKind::Function { slot_id: self.read_u30()?, function: self.read_u30()? },
            6 => TraitKind::Const {
                slot_id: self.read_u30()?,
                type_name: self.read_u30()?,
                value: self.read_optional_value()?,
            },
            k => return Err(AbcError::InvalidTraitKind { kind: k, offset }),
        };
        let metadata = if flags & trait_flags::HAS_METADATA != 0 {
            self.read_index_vec()?
        } else {
            Vec::new()
        };
        Ok(Trait { name, kind, metadata, flags })
    }

    fn read_method_body(&mut self) -> AbcResult<MethodBody> {
        let method = self.read_u30()?;
        let max_stack = self.read_u30()?;
        let num_locals = self.read_u30()?;
        let init_scope_depth = self.read_u30()?;
        let max_scope_depth = self.read_u30()?;
        let code_len = self.read_u30()? as usize;
        let code = self.read_bytes(code_len)?.to_vec();
        let exceptions = self.read_index_vec_counted(Self::read_exception)?;
        let traits = self.read_trait_vec()?;
        Ok(MethodBody { method, max_stack, num_locals, init_scope_depth, max_scope_depth, code, exceptions, traits })
    }
}

// ---------------------------------------------------------------------------
// Opcode decoding
// ---------------------------------------------------------------------------

/// A decoded AVM2 instruction. Operand fields mirror the operand order in
/// the instruction stream; `GetLocal0..3` / `SetLocal0..3` fold into
/// [`Op::GetLocal`] / [`Op::SetLocal`] with an explicit index.
#[derive(Debug, Clone, PartialEq)]
pub enum Op {
    // -- no operands --
    Add, AddI, AsTypeLate, BitAnd, BitNot, BitOr, BitXor, Bkpt, CheckFilter,
    CoerceA, CoerceB, CoerceD, CoerceI, CoerceO, CoerceS, CoerceU,
    ConvertB, ConvertD, ConvertI, ConvertO, ConvertS, ConvertU,
    Decrement, DecrementI, Divide, Dup, DxnsLate, Equals, EscXAttr, EscXElem,
    GetGlobalScope, GreaterEquals, GreaterThan, HasNext, In, Increment,
    IncrementI, InstanceOf, IsTypeLate, Label, LessEquals, LessThan, Lf32,
    Lf64, Li16, Li32, Li8, LShift, Modulo, Multiply, MultiplyI, Negate,
    NegateI, NewActivation, NextName, NextValue, Nop, Not, Pop, PopScope,
    PushFalse, PushNaN, PushNull, PushScope, PushTrue, PushUndefined,
    PushWith, ReturnValue, ReturnVoid, RShift, Sf32, Sf64, Si16, Si32, Si8,
    StrictEquals, Subtract, SubtractI, Swap, Sxi1, Sxi16, Sxi8, Throw,
    Timestamp, TypeOf, URShift,
    // -- with operands --
    ApplyType { num_types: u32 },
    AsType { type_name: u32 },
    BkptLine { line_num: u32 },
    Call { num_args: u32 },
    CallMethod { index: u32, num_args: u32 },
    CallProperty { index: u32, num_args: u32 },
    CallPropLex { index: u32, num_args: u32 },
    CallPropVoid { index: u32, num_args: u32 },
    CallStatic { index: u32, num_args: u32 },
    CallSuper { index: u32, num_args: u32 },
    CallSuperVoid { index: u32, num_args: u32 },
    Coerce { index: u32 },
    Construct { num_args: u32 },
    ConstructProp { index: u32, num_args: u32 },
    ConstructSuper { num_args: u32 },
    Debug { is_local_register: bool, register_name: u32, register: u8, extra: u32 },
    DebugFile { file_name: u32 },
    DebugLine { line_num: u32 },
    DecLocal { index: u32 },
    DecLocalI { index: u32 },
    DeleteProperty { index: u32 },
    Dxns { index: u32 },
    FindDef { index: u32 },
    FindProperty { index: u32 },
    FindPropStrict { index: u32 },
    GetDescendants { index: u32 },
    GetGlobalSlot { index: u32 },
    GetLex { index: u32 },
    GetLocal { index: u32 },
    GetOuterScope { index: u32 },
    GetProperty { index: u32 },
    GetScopeObject { index: u8 },
    GetSlot { index: u32 },
    GetSuper { index: u32 },
    HasNext2 { object_register: u32, index_register: u32 },
    IfEq { offset: i32 },
    IfFalse { offset: i32 },
    IfGe { offset: i32 },
    IfGt { offset: i32 },
    IfLe { offset: i32 },
    IfLt { offset: i32 },
    IfNe { offset: i32 },
    IfNge { offset: i32 },
    IfNgt { offset: i32 },
    IfNle { offset: i32 },
    IfNlt { offset: i32 },
    IfStrictEq { offset: i32 },
    IfStrictNe { offset: i32 },
    IfTrue { offset: i32 },
    IncLocal { index: u32 },
    IncLocalI { index: u32 },
    InitProperty { index: u32 },
    IsType { index: u32 },
    Jump { offset: i32 },
    Kill { index: u32 },
    LookupSwitch { default_offset: i32, case_offsets: Vec<i32> },
    NewArray { num_args: u32 },
    NewCatch { index: u32 },
    NewClass { index: u32 },
    NewFunction { index: u32 },
    NewObject { num_args: u32 },
    PushByte { value: u8 },
    PushDouble { value: u32 },
    PushInt { value: u32 },
    PushNamespace { value: u32 },
    PushShort { value: i16 },
    PushString { value: u32 },
    PushUint { value: u32 },
    SetGlobalSlot { index: u32 },
    SetLocal { index: u32 },
    SetProperty { index: u32 },
    SetSlot { index: u32 },
    SetSuper { index: u32 },
}

impl<'a> Cursor<'a> {
    /// Decode a single instruction (opcode byte + operands).
    pub fn read_op(&mut self) -> AbcResult<Op> {
        let offset = self.offset();
        let byte = self.read_u8()?;
        Ok(match byte {
            // no operands
            0xa0 => Op::Add,
            0xc5 => Op::AddI,
            0x87 => Op::AsTypeLate,
            0xa8 => Op::BitAnd,
            0x97 => Op::BitNot,
            0xa9 => Op::BitOr,
            0xaa => Op::BitXor,
            0x01 => Op::Bkpt,
            0x78 => Op::CheckFilter,
            0x82 => Op::CoerceA,
            0x81 => Op::CoerceB,
            0x84 => Op::CoerceD,
            0x83 => Op::CoerceI,
            0x89 => Op::CoerceO,
            0x85 => Op::CoerceS,
            0x88 => Op::CoerceU,
            0x76 => Op::ConvertB,
            0x75 => Op::ConvertD,
            0x73 => Op::ConvertI,
            0x77 => Op::ConvertO,
            0x70 => Op::ConvertS,
            0x74 => Op::ConvertU,
            0x93 => Op::Decrement,
            0xc1 => Op::DecrementI,
            0xa3 => Op::Divide,
            0x2a => Op::Dup,
            0x07 => Op::DxnsLate,
            0xab => Op::Equals,
            0x72 => Op::EscXAttr,
            0x71 => Op::EscXElem,
            0x64 => Op::GetGlobalScope,
            0xb0 => Op::GreaterEquals,
            0xaf => Op::GreaterThan,
            0x1f => Op::HasNext,
            0xb4 => Op::In,
            0x91 => Op::Increment,
            0xc0 => Op::IncrementI,
            0xb1 => Op::InstanceOf,
            0xb3 => Op::IsTypeLate,
            0x09 => Op::Label,
            0xae => Op::LessEquals,
            0xad => Op::LessThan,
            0x38 => Op::Lf32,
            0x39 => Op::Lf64,
            0x36 => Op::Li16,
            0x37 => Op::Li32,
            0x35 => Op::Li8,
            0xa5 => Op::LShift,
            0xa4 => Op::Modulo,
            0xa2 => Op::Multiply,
            0xc7 => Op::MultiplyI,
            0x90 => Op::Negate,
            0xc4 => Op::NegateI,
            0x57 => Op::NewActivation,
            0x1e => Op::NextName,
            0x23 => Op::NextValue,
            0x02 => Op::Nop,
            0x96 => Op::Not,
            0x29 => Op::Pop,
            0x1d => Op::PopScope,
            0x27 => Op::PushFalse,
            0x28 => Op::PushNaN,
            0x20 => Op::PushNull,
            0x30 => Op::PushScope,
            0x26 => Op::PushTrue,
            0x21 => Op::PushUndefined,
            0x1c => Op::PushWith,
            0x48 => Op::ReturnValue,
            0x47 => Op::ReturnVoid,
            0xa6 => Op::RShift,
            0x3d => Op::Sf32,
            0x3e => Op::Sf64,
            0x3b => Op::Si16,
            0x3c => Op::Si32,
            0x3a => Op::Si8,
            0xac => Op::StrictEquals,
            0xa1 => Op::Subtract,
            0xc6 => Op::SubtractI,
            0x2b => Op::Swap,
            0x50 => Op::Sxi1,
            0x52 => Op::Sxi16,
            0x51 => Op::Sxi8,
            0x03 => Op::Throw,
            0xf3 => Op::Timestamp,
            0x95 => Op::TypeOf,
            0xa7 => Op::URShift,
            // operands: u30
            0x53 => Op::ApplyType { num_types: self.read_u30()? },
            0xf2 => Op::BkptLine { line_num: self.read_u30()? },
            0x41 => Op::Call { num_args: self.read_u30()? },
            0x42 => Op::Construct { num_args: self.read_u30()? },
            0x49 => Op::ConstructSuper { num_args: self.read_u30()? },
            0xf0 => Op::DebugLine { line_num: self.read_u30()? },
            0x94 => Op::DecLocal { index: self.read_u30()? },
            0xc3 => Op::DecLocalI { index: self.read_u30()? },
            0x6e => Op::GetGlobalSlot { index: self.read_u30()? },
            0x62 => Op::GetLocal { index: self.read_u30()? },
            0x67 => Op::GetOuterScope { index: self.read_u30()? },
            0x6c => Op::GetSlot { index: self.read_u30()? },
            0x92 => Op::IncLocal { index: self.read_u30()? },
            0xc2 => Op::IncLocalI { index: self.read_u30()? },
            0x08 => Op::Kill { index: self.read_u30()? },
            0x56 => Op::NewArray { num_args: self.read_u30()? },
            0x55 => Op::NewObject { num_args: self.read_u30()? },
            0x6f => Op::SetGlobalSlot { index: self.read_u30()? },
            0x63 => Op::SetLocal { index: self.read_u30()? },
            0x6d => Op::SetSlot { index: self.read_u30()? },
            0xd0 => Op::GetLocal { index: 0 },
            0xd1 => Op::GetLocal { index: 1 },
            0xd2 => Op::GetLocal { index: 2 },
            0xd3 => Op::GetLocal { index: 3 },
            0xd4 => Op::SetLocal { index: 0 },
            0xd5 => Op::SetLocal { index: 1 },
            0xd6 => Op::SetLocal { index: 2 },
            0xd7 => Op::SetLocal { index: 3 },
            // operands: multiname/constant index (u30)
            0x86 => Op::AsType { type_name: self.read_u30()? },
            0x80 => Op::Coerce { index: self.read_u30()? },
            0x6a => Op::DeleteProperty { index: self.read_u30()? },
            0x06 => Op::Dxns { index: self.read_u30()? },
            0x5f => Op::FindDef { index: self.read_u30()? },
            0x5e => Op::FindProperty { index: self.read_u30()? },
            0x5d => Op::FindPropStrict { index: self.read_u30()? },
            0x59 => Op::GetDescendants { index: self.read_u30()? },
            0x60 => Op::GetLex { index: self.read_u30()? },
            0x66 => Op::GetProperty { index: self.read_u30()? },
            0x04 => Op::GetSuper { index: self.read_u30()? },
            0x68 => Op::InitProperty { index: self.read_u30()? },
            0xb2 => Op::IsType { index: self.read_u30()? },
            0x5a => Op::NewCatch { index: self.read_u30()? },
            0x58 => Op::NewClass { index: self.read_u30()? },
            0x40 => Op::NewFunction { index: self.read_u30()? },
            0x2f => Op::PushDouble { value: self.read_u30()? },
            0x2d => Op::PushInt { value: self.read_u30()? },
            0x31 => Op::PushNamespace { value: self.read_u30()? },
            0x2c => Op::PushString { value: self.read_u30()? },
            0x2e => Op::PushUint { value: self.read_u30()? },
            0x61 => Op::SetProperty { index: self.read_u30()? },
            0x05 => Op::SetSuper { index: self.read_u30()? },
            // operands: index + u30
            0x43 => Op::CallMethod { index: self.read_u30()?, num_args: self.read_u30()? },
            0x46 => Op::CallProperty { index: self.read_u30()?, num_args: self.read_u30()? },
            0x4c => Op::CallPropLex { index: self.read_u30()?, num_args: self.read_u30()? },
            0x4f => Op::CallPropVoid { index: self.read_u30()?, num_args: self.read_u30()? },
            0x44 => Op::CallStatic { index: self.read_u30()?, num_args: self.read_u30()? },
            0x45 => Op::CallSuper { index: self.read_u30()?, num_args: self.read_u30()? },
            0x4e => Op::CallSuperVoid { index: self.read_u30()?, num_args: self.read_u30()? },
            0x4a => Op::ConstructProp { index: self.read_u30()?, num_args: self.read_u30()? },
            // operands: u30 + u30
            0x32 => Op::HasNext2 { object_register: self.read_u30()?, index_register: self.read_u30()? },
            // operands: i24 branch offsets
            0x13 => Op::IfEq { offset: self.read_i24()? },
            0x12 => Op::IfFalse { offset: self.read_i24()? },
            0x18 => Op::IfGe { offset: self.read_i24()? },
            0x17 => Op::IfGt { offset: self.read_i24()? },
            0x16 => Op::IfLe { offset: self.read_i24()? },
            0x15 => Op::IfLt { offset: self.read_i24()? },
            0x14 => Op::IfNe { offset: self.read_i24()? },
            0x0f => Op::IfNge { offset: self.read_i24()? },
            0x0e => Op::IfNgt { offset: self.read_i24()? },
            0x0d => Op::IfNle { offset: self.read_i24()? },
            0x0c => Op::IfNlt { offset: self.read_i24()? },
            0x19 => Op::IfStrictEq { offset: self.read_i24()? },
            0x1a => Op::IfStrictNe { offset: self.read_i24()? },
            0x11 => Op::IfTrue { offset: self.read_i24()? },
            0x10 => Op::Jump { offset: self.read_i24()? },
            // special operands
            0x65 => Op::GetScopeObject { index: self.read_u8()? },
            0x24 => Op::PushByte { value: self.read_u8()? },
            0x25 => Op::PushShort { value: self.read_u30()? as i16 },
            0xef => Op::Debug {
                is_local_register: self.read_u8()? != 0,
                register_name: self.read_u30()?,
                register: self.read_u8()?,
                extra: self.read_u30()?,
            },
            0xf1 => Op::DebugFile { file_name: self.read_u30()? },
            0x1b => {
                let default_offset = self.read_i24()?;
                let cases = self.read_u30()?;
                let count = (cases as usize)
                    .checked_add(1)
                    .filter(|n| *n <= u32::MAX as usize)
                    .ok_or(AbcError::CountTooLarge { what: "lookupswitch cases", count: u64::from(cases) + 1, offset })?;
                Op::LookupSwitch {
                    default_offset,
                    case_offsets: self.read_vec(count as u32, Self::read_i24)?,
                }
            }
            _ => return Err(AbcError::InvalidOpcode { byte, offset }),
        })
    }
}

/// Decode a full method-body instruction stream.
pub fn decode_code(code: &[u8]) -> AbcResult<Vec<Op>> {
    let mut cur = Cursor::new(code);
    let mut ops = Vec::new();
    while cur.remaining() > 0 {
        ops.push(cur.read_op()?);
    }
    Ok(ops)
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    // -- tiny synthetic ABC writer -----------------------------------------

    fn w_u30(out: &mut Vec<u8>, mut v: u32) {
        loop {
            let mut b = (v & 0x7f) as u8;
            v >>= 7;
            if v != 0 {
                b |= 0x80;
            }
            out.push(b);
            if v == 0 {
                break;
            }
        }
    }

    struct W(Vec<u8>);
    impl W {
        fn new() -> Self {
            Self(Vec::new())
        }
        fn u8(&mut self, v: u8) -> &mut Self {
            self.0.push(v);
            self
        }
        fn u16(&mut self, v: u16) -> &mut Self {
            self.0.extend_from_slice(&v.to_le_bytes());
            self
        }
        fn u30(&mut self, v: u32) -> &mut Self {
            w_u30(&mut self.0, v);
            self
        }
        fn i32c(&mut self, v: i32) -> &mut Self {
            // Negatives need the full 5-byte encoding (no sign extension).
            w_u30(&mut self.0, v as u32);
            self
        }
        fn f64(&mut self, v: f64) -> &mut Self {
            self.0.extend_from_slice(&v.to_bits().to_le_bytes());
            self
        }
        fn s(&mut self, s: &str) -> &mut Self {
            self.u30(s.len() as u32);
            self.0.extend_from_slice(s.as_bytes());
            self
        }
        fn bytes(&mut self) -> Vec<u8> {
            std::mem::take(&mut self.0)
        }
    }

    /// Build a small but complete synthetic ABC exercising every section.
    fn synth_abc() -> Vec<u8> {
        let mut w = W::new();
        w.u16(16).u16(46); // minor, major

        // Pool entries below are 1-based, as in real ABC files: index 0 is
        // the implicit sentinel (0 / "" / etc.) added by the parser.
        // ints: index 1 = 42, 2 = -1  (stored count 3)
        w.u30(3).i32c(42).i32c(-1);
        // uints: index 1 = 7
        w.u30(2).u30(7);
        // doubles: 1 = -0.0, 2 = NaN, 3 = +inf
        w.u30(4).f64(-0.0).f64(f64::NAN).f64(f64::INFINITY);
        // strings: 1 Hello, 2 world, 3 P, 4 MyClass, 5 getName, 6 a, 7 b
        w.u30(8);
        for s in ["Hello", "world", "P", "MyClass", "getName", "a", "b"] {
            w.s(s);
        }
        // namespaces: 1 package "P" (str 3), 2 explicit "MyClass" (str 4)
        w.u30(3).u8(0x16).u30(3).u8(0x19).u30(4);
        // namespace sets: 1 = [ns1], 2 = [ns1, ns2] (plain counted vectors)
        w.u30(3).u30(1).u30(1).u30(2).u30(1).u30(2);
        // multinames: 1 QName{ns1,"Hello"}, 2 Multiname{"MyClass", nsset2}
        w.u30(3).u8(0x07).u30(1).u30(1).u8(0x09).u30(4).u30(2);

        // methods: 1 — fn getName(a, b = 42): MyClass
        w.u30(1);
        w.u30(2)          // param_count
            .u30(2)       // return_type (multiname 2 = MyClass)
            .u30(1).u30(2) // params (multinames)
            .u30(5)       // name "getName"
            .u8(0x88);    // HAS_OPTIONAL | HAS_PARAM_NAMES
        w.u30(1)          // optional count
            .u30(1).u8(0x03); // default: Int(ints[1] = 42)
        w.u30(6).u30(7);  // param names "a", "b"

        // metadata: 1 — {name "Hello", (key "world" -> value "P")}
        w.u30(1).u30(1).u30(1).u30(2).u30(3);

        // instances: 1 — class MyClass, 2 traits
        w.u30(1);
        w.u30(2)          // name multiname 2 ("MyClass")
            .u30(1)       // super_name multiname 1 ("Hello", arbitrary valid index)
            .u8(0x09)     // SEALED | HAS_PROTECTED_NAMESPACE
            .u30(1)       // protected ns 1 (package "P")
            .u30(1).u30(1) // interfaces: [multiname 1]
            .u30(0)       // init_method 0
            .u30(2);      // 2 traits
        w.u30(5).u8(0x00).u30(1).u30(1).u30(0); // slot trait: slot_id 1, type mn1, no value
        w.u30(5).u8(0x05).u30(2).u30(0); // function trait: slot_id 2, function 0

        // classes: count == instances (no prefix): 1
        w.u30(0)          // init_method 0
            .u30(1);      // 1 trait
        w.u30(5).u8(0x04).u30(0).u30(0); // class trait: slot_id 0, class 0

        // scripts: 1, no traits
        w.u30(1).u30(0).u30(0);

        // method bodies: 1
        w.u30(1);
        w.u30(0)          // method 0
            .u30(4)       // max_stack
            .u30(2)       // num_locals
            .u30(0)       // init_scope_depth
            .u30(2)       // max_scope_depth
            .u30(2).u8(0x02).u8(0x48); // code: Nop, ReturnValue
        w.u30(1);          // 1 exception
        w.u30(0).u30(2).u30(0).u30(1).u30(2); // from,to,target,type(mn1),var(str2)
        w.u30(1);          // 1 trait
        w.u30(5).u8(0x01).u30(1).u30(0); // method trait: disp_id 1, method 0

        w.bytes()
    }

    #[test]
    fn parses_synthetic_abc() {
        let data = synth_abc();
        let f = AbcFile::parse(&data).expect("synthetic ABC must parse");

        assert_eq!((f.minor_version, f.major_version), (16, 46));

        let p = &f.constant_pool;
        assert_eq!(p.ints, [0, 42, -1]);
        assert_eq!(p.uints, [0, 7]);
        assert_eq!(p.doubles.len(), 4);
        assert_eq!(p.doubles[1].to_bits(), (-0.0f64).to_bits(), "negative zero preserved");
        assert!(p.doubles[2].is_nan(), "NaN preserved");
        assert_eq!(p.doubles[3], f64::INFINITY);
        assert_eq!(p.strings, ["", "Hello", "world", "P", "MyClass", "getName", "a", "b"]);
        assert_eq!(p.namespaces[1], Namespace { kind: 0x16, name: 3 });
        assert_eq!(p.namespaces[2], Namespace { kind: 0x19, name: 4 });
        assert_eq!(p.namespace_sets, vec![vec![], vec![1], vec![1, 2]]);
        assert_eq!(p.multinames[1], Multiname::QName { namespace: 1, name: 1 });
        assert_eq!(p.multinames[2], Multiname::Multiname { name: 4, namespace_set: 2 });

        let m = &f.methods[0];
        assert_eq!(m.param_count, 2);
        assert_eq!(m.return_type, 2);
        assert_eq!(m.params, [1, 2]);
        assert_eq!(f.method_name(0), Some("getName"));
        assert_eq!(m.flags, 0x88);
        assert!(m.has_optional() && m.has_param_names());
        assert_eq!(m.optional_defaults, [DefaultValue::Int(1)]);
        assert_eq!(m.param_names.as_deref(), Some(&[6u32, 7][..]));

        assert_eq!(f.metadata[0].name, 1);
        assert_eq!(f.metadata[0].items, [(2, 3)]);

        let i = &f.instances[0];
        assert_eq!(i.name, 2);
        assert_eq!(i.super_name, 1);
        assert!(i.is_sealed() && i.has_protected_namespace());
        assert!(!i.is_final() && !i.is_interface());
        assert_eq!(i.protected_namespace, Some(1));
        assert_eq!(i.interfaces, [1]);
        assert_eq!(i.init_method, 0);
        assert_eq!(i.traits.len(), 2);
        assert_eq!(
            i.traits[0].kind,
            TraitKind::Slot { slot_id: 1, type_name: 1, value: None }
        );
        assert_eq!(i.traits[1].kind, TraitKind::Function { slot_id: 2, function: 0 });

        assert_eq!(f.classes.len(), 1);
        assert_eq!(f.classes[0].init_method, 0);
        assert_eq!(f.classes[0].traits[0].kind, TraitKind::Class { slot_id: 0, class: 0 });

        assert_eq!(f.scripts.len(), 1);
        assert_eq!(f.scripts[0].traits.len(), 0);

        let b = &f.method_bodies[0];
        assert_eq!(b.method, 0);
        assert_eq!((b.max_stack, b.num_locals), (4, 2));
        assert_eq!((b.init_scope_depth, b.max_scope_depth), (0, 2));
        assert_eq!(b.code, [0x02, 0x48]);
        assert_eq!(
            b.exceptions,
            [Exception { from_offset: 0, to_offset: 2, target_offset: 0, type_name: 1, variable_name: 2 }]
        );
        assert_eq!(b.traits[0].kind, TraitKind::Method { disp_id: 1, method: 0 });

        // accessors / qname resolution
        assert_eq!(f.string(3), Some("P"));
        assert_eq!(f.namespace_name(1), Some("P"));
        let q = f.qname(1).expect("qname");
        assert_eq!(q.namespace, Some("P"));
        assert_eq!(q.name, "Hello");
        assert!(f.qname(2).is_none(), "plain multiname is not a qname");

        // summary
        let s = f.summary();
        assert_eq!(s.ints, 2);
        assert_eq!(s.traits, 4);
        assert!(s.to_string().contains("ABC v16:46"));

        // opcode decoding of the body
        assert_eq!(decode_code(&b.code).unwrap(), [Op::Nop, Op::ReturnValue]);
    }

    #[test]
    fn u30_roundtrip_and_i24() {
        let mut w = W::new();
        for v in [0u32, 1, 0x7f, 0x80, 129, 16383, 16384, u32::MAX] {
            w.u30(v);
        }
        let data = w.bytes();
        let mut cur = Cursor::new(&data);
        for v in [0u32, 1, 0x7f, 0x80, 129, 16383, 16384, u32::MAX] {
            assert_eq!(cur.read_u30().unwrap(), v);
        }
        assert_eq!(cur.remaining(), 0);

        // 5-byte negative encoding decodes to the right i32
        let mut w = W::new();
        w.i32c(-64);
        let bytes = w.bytes();
        let mut cur = Cursor::new(&bytes);
        assert_eq!(cur.read_i32().unwrap(), -64);

        // i24 sign extension
        let mut cur = Cursor::new(&[0x00, 0x00, 0x80]);
        assert_eq!(cur.read_i24().unwrap(), -8388608);
        let mut cur = Cursor::new(&[0xff, 0xff, 0x7f]);
        assert_eq!(cur.read_i24().unwrap(), 8388607);
    }

    #[test]
    fn opcodes_with_operands() {
        // PushInt(3), CallProperty(idx=1, 2 args), Jump(+5), LookupSwitch
        let data = [
            0x2d, 0x03, // PushInt 3
            0x46, 0x01, 0x02, // CallProperty 1, 2
            0x10, 0x05, 0x00, 0x00, // Jump +5
            0x1b, 0xff, 0xff, 0x7f, // LookupSwitch, default offset 8388607
            0x01,                          // 1 case -> 2 offsets total
            0x0a, 0x00, 0x00, 0x14, 0x00, 0x00, // case offsets 10, 20
            0xef, 0x01, 0x02, 0x03, 0xac, 0x02, // Debug
        ];
        let ops = decode_code(&data).unwrap();
        assert_eq!(ops[0], Op::PushInt { value: 3 });
        assert_eq!(ops[1], Op::CallProperty { index: 1, num_args: 2 });
        assert_eq!(ops[2], Op::Jump { offset: 5 });
        assert_eq!(
            ops[3],
            Op::LookupSwitch { default_offset: 8388607, case_offsets: vec![10, 20] }
        );
        assert_eq!(
            ops[4],
            Op::Debug { is_local_register: true, register_name: 2, register: 3, extra: 300 }
        );
        // unknown opcode rejected
        assert!(matches!(decode_code(&[0xff]), Err(AbcError::InvalidOpcode { byte: 0xff, .. })));
    }

    #[test]
    fn malformed_inputs_rejected() {
        let good = synth_abc();

        // every truncation must error cleanly, never panic
        for n in 0..good.len() {
            let r = AbcFile::parse(&good[..n]);
            assert!(r.is_err(), "prefix of length {n} should not parse");
        }
        assert!(AbcFile::parse(&good).is_ok());

        // empty input
        assert!(matches!(AbcFile::parse(&[]), Err(AbcError::Eof { .. })));

        // invalid UTF-8 string in the pool
        let mut w = W::new();
        // empty ints/uints/doubles, then 1 string: len 2, bytes ff fe
        w.u16(0).u16(46).u30(1).u30(1).u30(1).u30(2).u30(2).u8(0xff).u8(0xfe);
        assert!(matches!(AbcFile::parse(&w.bytes()), Err(AbcError::InvalidUtf8 { .. })));

        // invalid namespace kind (5th pool vector = namespaces; its entry
        // bytes follow the count immediately)
        let mut w = W::new();
        w.u16(0).u16(46).u30(1).u30(1).u30(1).u30(1).u30(2).u8(0x99).u30(0).u30(1).u30(1);
        assert!(matches!(
            AbcFile::parse(&w.bytes()),
            Err(AbcError::InvalidNamespaceKind { kind: 0x99, .. })
        ));

        // invalid multiname kind
        let mut w = W::new();
        w.u16(0).u16(46).u30(1).u30(1).u30(1).u30(1).u30(1).u30(1).u30(2);
        w.u8(0xee).u30(0).u30(0);
        assert!(matches!(
            AbcFile::parse(&w.bytes()),
            Err(AbcError::InvalidMultinameKind { kind: 0xee, .. })
        ));

        // invalid trait kind (kind nibble 7 is unassigned)
        let mut w = W::new();
        w.u16(0).u16(46);
        for _ in 0..7 {
            w.u30(1); // seven empty pool vectors (stored count 1 -> 0 entries)
        }
        w.u30(0); // methods: none
        w.u30(0); // metadata: none
        w.u30(1); // instances: 1
        w.u30(0).u30(0).u8(0x00).u30(0).u30(0); // name, super, flags, no interfaces, init
        w.u30(1).u30(0).u8(0x07); // 1 trait, name 0, kind 7 -> invalid
        assert!(matches!(
            AbcFile::parse(&w.bytes()),
            Err(AbcError::InvalidTraitKind { kind: 7, .. })
        ));

        // hostile count: strings claims 0xFFFF_FFFF entries with no data
        let mut w = W::new();
        w.u16(0).u16(46).u30(0xFFFFFFFF);
        let r = AbcFile::parse(&w.bytes());
        assert!(matches!(r, Err(AbcError::Eof { .. })), "hostile count must EOF, got {r:?}");

        // too many optional params
        let mut w = W::new();
        w.u16(0).u16(46);
        for _ in 0..7 {
            w.u30(1);
        }
        w.u30(1).u30(1).u30(0).u30(0).u30(0).u8(0x08).u30(5); // 1 param, 5 optional
        assert!(matches!(
            AbcFile::parse(&w.bytes()),
            Err(AbcError::TooManyOptionalParams { .. })
        ));

        // method body pointing past the method table
        let mut w = W::new();
        w.u16(0).u16(46);
        for _ in 0..7 {
            w.u30(1);
        }
        w.u30(0); // no methods
        w.u30(0); // no metadata
        w.u30(0); // no instances
        w.u30(0); // no scripts
        w.u30(1); // 1 body
        w.u30(9).u30(0).u30(0).u30(0).u30(0).u30(0).u30(0).u30(0); // method 9, empty rest
        // Broken method-body linkage is recorded (Flash surfaces it as a
        // VerifyError #1027 when the owning class is defined) instead of
        // rejecting the whole ABC.
        let abc = AbcFile::parse(&w.bytes())
            .expect("broken method-body linkage must not reject the ABC");
        assert!(
            abc.body_issues.iter().any(|i| i.kind == 0 && i.method == 9),
            "expected a recorded #1027 body issue, got {:?}",
            abc.body_issues
        );
    }

    #[test]
    fn double_special_values_roundtrip() {
        let mut w = W::new();
        w.u16(0).u16(46).u30(1); // ints: 0 entries
        w.u30(1); // uints: 0
        w.u30(5); // doubles: 4 entries
        for v in [-0.0f64, f64::NAN, f64::INFINITY, f64::NEG_INFINITY] {
            w.f64(v);
        }
        w.u30(1).u30(1).u30(1).u30(1); // empty strings/ns/nsset/mn
        w.u30(0).u30(0).u30(0).u30(0).u30(0); // empty methods/metadata/instances/scripts/bodies
        let f = AbcFile::parse(&w.bytes()).unwrap();
        let d = &f.constant_pool.doubles;
        assert_eq!(d.len(), 5); // implicit index 0 + 4 entries
        assert_eq!(d[1].to_bits(), (-0.0f64).to_bits());
        assert!(d[2].is_nan());
        assert_eq!(d[3], f64::INFINITY);
        assert_eq!(d[4], f64::NEG_INFINITY);
    }

    #[test]
    fn parses_mdi_sample_abcs() {
        use crate::swf::{parse_swf, Tag};
        let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../assets/flexlib/examples/MDI/MDI_Sample.swf");
        let data = std::fs::read(&path)
            .unwrap_or_else(|e| panic!("{}: {e}", path.display()));
        let swf = parse_swf(&data).expect("MDI_Sample.swf parses");
        let mut summaries = Vec::new();
        for tag in &swf.tags {
            if let Tag::DoAbc { name, data, .. } = tag {
                let abc = AbcFile::parse(data)
                    .unwrap_or_else(|e| panic!("ABC {name} failed to parse: {e}"));
                assert!(!abc.scripts.is_empty(), "ABC {name} has no scripts");
                assert!(!abc.method_bodies.is_empty(), "ABC {name} has no method bodies");
                assert!(abc.major_version >= 46, "ABC {name} version {}", abc.major_version);
                summaries.push((name.clone(), abc.summary()));
            }
        }
        assert_eq!(summaries.len(), 2, "expected two ABC blocks");
        let first = &summaries[0].1;
        assert!(first.instances > 10 && first.methods > 50 && first.strings > 100, "{}", summaries[0].1);
        let second = &summaries[1].1;
        assert!(second.instances > 100 && second.methods > 500 && second.strings > 1000, "{}", summaries[1].1);
    }

    /// Sweep the Ruffle AVM2 test corpus and parse every embedded DoABC block.
    /// Run with: `cargo test --lib parses_ruffle_abc_corpus -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn parses_ruffle_abc_corpus() {
        use crate::swf::{parse_swf, Tag};
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            let Ok(rd) = std::fs::read_dir(dir) else { return };
            for e in rd.flatten() {
                let p = e.path();
                if p.is_dir() {
                    walk(&p, out);
                } else if p.extension().map(|x| x == "swf").unwrap_or(false) {
                    out.push(p);
                }
            }
        }
        let root = std::path::Path::new("tools/ruffle_ref/tests/tests/swfs");
        let mut files = Vec::new();
        walk(root, &mut files);
        let mut swf_ok = 0usize;
        let mut abcs = 0usize;
        let mut ok = 0usize;
        let mut errors: Vec<(String, String)> = Vec::new();
        let mut panics: Vec<String> = Vec::new();
        for p in &files {
            if std::env::var_os("RF_CORPUS_TRACE").is_some() {
                eprintln!("ABC CORPUS {}", p.display());
            }
            let Ok(data) = std::fs::read(p) else { continue };
            let res = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                let swf = parse_swf(&data).map_err(|e| format!("swf: {e}"))?;
                let mut n = 0usize;
                for tag in &swf.tags {
                    let Tag::DoAbc { name, data, .. } = tag else { continue };
                    n += 1;
                    match AbcFile::parse(data) {
                        Ok(_) => {}
                        Err(e) => return Err(format!("abc {name}: {e:?}")),
                    }
                }
                Ok(n)
            }));
            match res {
                Err(_) => panics.push(p.display().to_string()),
                Ok(Ok(n)) => {
                    swf_ok += 1;
                    abcs += n;
                    if n > 0 {
                        ok += n;
                    }
                }
                Ok(Err(e)) => errors.push((p.display().to_string(), e)),
            }
        }
        eprintln!(
            "RUFFLE ABC CORPUS: files={} swf_ok={} abcs={} ok={} errors={} panics={}",
            files.len(), swf_ok, abcs, ok, errors.len(), panics.len()
        );
        for (p, e) in errors.iter().take(20) {
            eprintln!("  ERR {p}: {e}");
        }
        for p in panics.iter().take(20) {
            eprintln!("  PANIC {p}");
        }
        assert!(panics.is_empty(), "ABC parser panicked on {} files", panics.len());
    }
}