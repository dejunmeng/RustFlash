// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Debug)]
pub enum Avm2Error {
    /// An operand was popped from an empty stack.
    StackUnderflow { offset: usize },
    /// A known AVM2 opcode this interpreter does not implement.
    UnsupportedOpcode { offset: usize },
    /// An invalid/unknown opcode byte in the instruction stream.
    InvalidOpcode { byte: u8, offset: usize },
    /// Out-of-range constant-pool / local / branch / call index.
    InvalidIndex { what: &'static str, index: u32, offset: usize },
    /// Property access or call on a non-object value.
    NotAnObject { offset: usize },
    /// A `Throw` was executed; carries the thrown value.
    Threw { value: Value, offset: usize },
    /// An error bubbling up from the ABC decoder.
    Abc(abc::AbcError),
}

impl fmt::Display for Avm2Error {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::StackUnderflow { offset } => write!(f, "stack underflow at offset {offset}"),
            Self::UnsupportedOpcode { offset } => write!(f, "unsupported opcode at offset {offset}"),
            Self::InvalidOpcode { byte, offset } => write!(f, "invalid opcode 0x{byte:02x} at offset {offset}"),
            Self::InvalidIndex { what, index, offset } => {
                write!(f, "invalid {what} index {index} at offset {offset}")
            }
            Self::NotAnObject { offset } => write!(f, "expected an object at offset {offset}"),
            Self::Threw { value, offset } => {
                write!(f, "script threw {} at offset {offset}", value.as_string())
            }
            Self::Abc(e) => write!(f, "abc: {e}"),
        }
    }
}

impl std::error::Error for Avm2Error {}

// ---------------------------------------------------------------------------
// Interpreter
// ---------------------------------------------------------------------------

/// Decoded, branch-resolved form of one ABC method body. ABCs are immutable
/// after `load_abc`, so this can be shared by every activation of the method.
#[derive(Debug)]
struct DecodedBody {
    prog: Vec<(usize, abc::Op)>,
    pos_of: HashMap<usize, usize>,
    /// Verification failure for this body (Ruffle verify semantics); thrown
    /// as a catchable VerifyError on every call.
    verify_error: Option<VerifyFailure>,
}

macro_rules! pop {
    ($stack:expr, $offset:expr) => {
        $stack.pop().ok_or(Avm2Error::StackUnderflow { offset: $offset })?
    };
}

macro_rules! binop {
    ($f:expr, $stack:expr, $offset:expr) => {{
        let b = pop!($stack, $offset);
        let a = pop!($stack, $offset);
        $stack.push(($f)(&a, &b));
    }};
}

macro_rules! unop {
    ($f:expr, $stack:expr, $offset:expr) => {{
        let a = pop!($stack, $offset);
        $stack.push(($f)(&a));
    }};
}

/// Resolve a branch target (a byte offset in the code) to a program index
/// and jump there when `$taken`. `$pc` is the caller's program counter
/// (passed in because macro_rules locals are hygienic).
macro_rules! branch {
    ($taken:expr, $target:expr, $pos:expr, $offset:expr, $pc:expr) => {
        if $taken {
            let t = usize::try_from($target).map_err(|_| {
                Avm2Error::InvalidIndex { what: "branch target", index: $target as u32, offset: $offset }
            })?;
            $pc = *$pos
                .get(&t)
                .ok_or(Avm2Error::InvalidIndex { what: "branch target", index: $target as u32, offset: $offset })?;
            continue;
        }
    };
}

/// Pop `n` arguments (top of stack first in the wire order) and return them
/// in declaration order.
fn take_args(stack: &mut Vec<Value>, n: u32, offset: usize) -> Result<Vec<Value>, Avm2Error> {
    let n = n as usize;
    if n > stack.len() {
        return Err(Avm2Error::StackUnderflow { offset });
    }
    let mut v = Vec::with_capacity(n);
    for _ in 0..n {
        v.push(stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?);
    }
    v.reverse();
    Ok(v)
}

/// Qualified display name of a multiname, matching Ruffle's
/// `Multiname::to_qualified_name`: namespace URI (when non-empty) + `::` +
/// local name, with `.<param>` appended for `TypeName` multinames.
/// Map local playerglobal stub class names to their Flash package-qualified
/// names (`getQualifiedClassName` form). Classes not present here are already
/// top-level (core classes, error classes) or are script classes whose names
/// come from ABC namespaces.
fn qualify_builtin_class_name(base: &str) -> String {
    let pkg = match base {
        "DisplayObject" | "InteractiveObject" | "DisplayObjectContainer" | "Stage"
        | "Sprite" | "MovieClip" | "SimpleButton" | "Shape" | "MorphShape"
        | "Bitmap" | "Loader" | "LoaderInfo" | "Video" | "Graphics"
        | "BitmapData" | "AVM1Movie" | "Shader" | "ShaderJob" | "ShaderData"
        | "ShaderInput" | "ShaderParameter" | "BlendMode" | "PixelSnapping"
        | "CapsStyle" | "JointStyle" | "LineScaleMode" | "GradientType"
        | "SpreadMethod" | "InterpolationMethod" | "StageScaleMode" | "StageAlign"
        | "StageDisplayState" | "StageQuality" | "FocusDirection" | "FrameLabel"
        | "Scene" | "SWFVersion" | "TriangleCulling" | "GraphicsPath"
        | "GraphicsPathCommand" | "GraphicsStroke" | "GraphicsSolidFill"
        | "GraphicsGradientFill" | "GraphicsBitmapFill" | "GraphicsEndFill"
        | "IGraphicsData" | "IGraphicsFill" | "IGraphicsPath" | "IGraphicsStroke"
        | "BitmapDataChannel" | "BitmapEncodingColorSpace" | "BitmapPixelFormat"
        | "ColorCorrection" | "ColorCorrectionSupport" | "Stage3D" | "Context3D"
        | "LCD" => "flash.display",
        "EventDispatcher" | "IEventDispatcher" | "Event" | "ProgressEvent" | "MouseEvent" | "ContextMenuEvent"
        | "EnterFrameEvent" | "TimerEvent" | "IOErrorEvent" | "FocusEvent"
        | "KeyboardEvent" | "TextEvent" | "EventPhase" | "UncaughtErrorEvent"
        | "ErrorEvent" | "NetStatusEvent" | "SecurityErrorEvent"
        | "AsyncErrorEvent" | "FullScreenEvent" | "ActivityEvent"
        | "AccelerometerEvent" | "GestureEvent" | "TouchEvent" | "DataEvent"
        | "SampleDataEvent" | "StageVideoEvent" | "StageVideoAvailabilityEvent"
        | "ShutdownEvent" | "AVDictionaryDataEvent" => "flash.events",
        "ByteArray" | "Dictionary" | "Timer" | "SharedObject" | "Endian"
        | "CompressionAlgorithm" | "ObjectEncoding" | "IDataInput" | "IDataOutput"
        | "IExternalizable" | "Proxy" => "flash.utils",
        "URLRequest" | "URLLoader" | "URLVariables" | "URLStream" | "Socket"
        | "NetConnection" | "NetStream" | "FileReference" | "FileFilter"
        | "FileReferenceList" | "LocalConnection" | "SharedObjectFlushStatus"
        | "NetGroup" | "SocketMonitor" | "XMLSocket" => "flash.net",
        "Point" | "Rectangle" | "Matrix" | "Matrix3D" | "Vector3D"
        | "Orientation3D" | "ColorTransform" | "Transform"
        | "PerspectiveProjection" => "flash.geom",
        "BitmapFilter" | "BlurFilter" | "ColorMatrixFilter" | "DropShadowFilter"
        | "GlowFilter" | "BevelFilter" | "GradientBevelFilter"
        | "GradientGlowFilter" | "ConvolutionFilter" | "DisplacementMapFilter"
        | "ShaderFilter" | "BitmapFilterQuality" | "BitmapFilterType" => {
            "flash.filters"
        }
        "TextField" | "TextFormat" | "Font" | "StyleSheet" | "TextRenderer"
        | "AntiAliasType" | "GridFitType" | "TextFieldAutoSize" | "TextFieldType"
        | "TextFormatAlign" | "FontType" | "FontStyle" | "CSMSettings"
        | "TextDisplayMode" | "TextFormatDisplay" => "flash.text",
        "TextLine" | "TextBlock" | "TextElement" | "GroupElement"
        | "ContentElement" | "ElementFormat" | "TabStop" | "TextJustifier"
        | "TextLineValidity" | "TextRotation" | "FontDescription" | "FontLookup"
        | "FontWeight" | "FontPosture" | "CFFHinting" | "Kerning"
        | "BreakOpportunity" | "DigitCase" | "DigitWidth" | "EastAsianJustifier"
        | "JustificationStyle" | "LigatureLevel" | "LineJustification" | "RenderingMode"
        | "SpaceJustifier" | "TabAlignment" | "TextBaseline" | "TypographicCase"
        | "TextLineCreationResult" | "TextLineMirrorRegion" | "GraphicElement"
        | "FontMetrics" => "flash.text.engine",
        "Capabilities" | "Security" | "System" | "LoaderContext"
        | "ApplicationDomain" | "SecurityDomain" | "SecurityPanel"
        | "JPEGLoaderContext" | "MessageChannel" | "Worker" | "WorkerDomain"
        | "WorkerState" | "FSCommand" => "flash.system",
        "Sound" | "SoundChannel" | "SoundTransform" | "SoundMixer"
        | "SoundLoaderContext" | "StageVideo" | "ID3Info" | "Microphone"
        | "Camera" | "VideoStreamSettings" | "AVNetworkingParams" => "flash.media",
        "ContextMenu" | "ContextMenuItem" | "ContextMenuBuiltInItems"
        | "ContextMenuClipboardItems" | "Keyboard" | "Mouse" | "Multitouch"
        | "MultitouchInputMode" | "MouseCursor" | "MouseCursorData" => "flash.ui",
        "Collator" | "NumberFormatter" | "DateTimeFormatter" | "LocaleID"
        | "DateTimeStyle" | "StringTools" => "flash.globalization",
        "FileMode" => "flash.filesystem",
        "IllegalOperationError" | "IOError" | "EOFError" | "MemoryError"
        | "ScriptTimeoutError" | "StackOverflowError" | "InvalidSWFError"
        | "DRMManagerError" => "flash.errors",
        _ => return base.to_string(),
    };
    format!("{pkg}::{base}")
}

fn multiname_to_qualified_name(abc: &abc::AbcFile, index: u32) -> Option<String> {
    match abc.multiname(index)? {
        abc::Multiname::QName { namespace, name }
        | abc::Multiname::QNameA { namespace, name } => {
            let local = abc.string(*name)?;
            let uri = abc.namespace_name(*namespace).unwrap_or("");
            if uri.is_empty() {
                Some(local.to_string())
            } else {
                Some(format!("{uri}::{local}"))
            }
        }
        abc::Multiname::RTQName { name }
        | abc::Multiname::RTQNameA { name }
        | abc::Multiname::Multiname { name, .. }
        | abc::Multiname::MultinameA { name, .. } => abc.string(*name).map(str::to_owned),
        abc::Multiname::TypeName { base_type, parameters } => {
            let base = multiname_to_qualified_name(abc, *base_type)?;
            let mut parts = Vec::with_capacity(parameters.len());
            for &p in parameters {
                parts.push(multiname_to_qualified_name(abc, p)?);
            }
            if parts.is_empty() {
                Some(format!("{base}.<*>"))
            } else {
                Some(format!("{base}.<{}>", parts.join(",")))
            }
        }
        abc::Multiname::RTQNameL
        | abc::Multiname::RTQNameLA
        | abc::Multiname::MultinameL { .. }
        | abc::Multiname::MultinameLA { .. } => None,
    }
}

/// Resolve the name component of a multiname (namespaces ignored). For a
/// `TypeName` this is the local base name with qualified parameter names,
/// e.g. `Vector.<int>` or `Vector.<rs.ruffle::CustomClass>`.
fn multiname_name(abc: &abc::AbcFile, index: u32) -> Option<String> {
    match abc.multiname(index)? {
        abc::Multiname::QName { name, .. }
        | abc::Multiname::QNameA { name, .. }
        | abc::Multiname::RTQName { name }
        | abc::Multiname::RTQNameA { name }
        | abc::Multiname::Multiname { name, .. }
        | abc::Multiname::MultinameA { name, .. } => abc.string(*name).map(str::to_owned),
        abc::Multiname::TypeName { base_type, parameters } => {
            let base = multiname_name(abc, *base_type)?;
            let mut parts = Vec::with_capacity(parameters.len());
            for &p in parameters {
                parts.push(multiname_to_qualified_name(abc, p)?);
            }
            if parts.is_empty() {
                Some(format!("{base}.<*>"))
            } else {
                Some(format!("{base}.<{}>", parts.join(",")))
            }
        }
        abc::Multiname::RTQNameL
        | abc::Multiname::RTQNameLA
        | abc::Multiname::MultinameL { .. }
        | abc::Multiname::MultinameLA { .. } => None,
    }
}

/// Compiler-generated interface namespace URIs look like
/// `"mx.core:IUIComponent"` (`package:DottedName`, no `/`). Member access
/// through such a namespace resolves to the implementing class's public
/// trait of the same local name, so it must behave like the public
/// namespace rather than an explicit property namespace.
fn is_interface_namespace_uri(uri: &str) -> bool {
    let Some((prefix, name)) = uri.split_once(':') else { return false };
    !prefix.is_empty()
        && !name.is_empty()
        && !prefix.contains('/')
        && !prefix.contains('\\')
        && !name.contains('/')
        && !name.contains('\\')
        && uri.matches(':').count() == 1
}

/// True for a user-declared explicit namespace (`namespace ns = "..."`,
/// ABC `CONSTANT_Namespace` / `CONSTANT_ExplicitNamespace`) that should act
/// as its own property namespace. Internal compiler namespaces (`.as$NN`,
/// the builtin namespace) and private/protected/package namespaces keep the
/// legacy local-name representation.
fn namespace_is_explicit_property_ns(abc: &abc::AbcFile, ns_index: u32) -> bool {
    let Some(ns) = abc.namespace(ns_index) else { return false };
    if !matches!(ns.kind, 0x08 | 0x19) {
        return false;
    }
    let Some(uri) = abc.string(ns.name) else { return false };
    if uri.is_empty()
        || uri == "http://adobe.com/AS3/2006/builtin"
        || uri.contains(".as$")
        || is_interface_namespace_uri(uri)
    {
        return false;
    }
    true
}

/// Property/trait name key for a multiname. Static explicit-namespace QNames
/// are keyed by their fully-qualified `uri::local` spelling so two traits
/// sharing a local name in different namespaces stay distinct. Everything
/// else behaves like [`multiname_name`].
fn multiname_property_name(abc: &abc::AbcFile, index: u32) -> Option<String> {
    match abc.multiname(index)? {
        abc::Multiname::QName { namespace, name }
        | abc::Multiname::QNameA { namespace, name } => {
            let local = abc.string(*name)?;
            if abc
                .namespace(*namespace)
                .map(|ns| ns.kind == 0)
                .unwrap_or(false)
            {
                return Some(format!("*::{local}"));
            }
            if namespace_is_explicit_property_ns(abc, *namespace) {
                let uri = abc.namespace_name(*namespace).unwrap_or("");
                Some(format!("{uri}::{local}"))
            } else {
                Some(local.to_string())
            }
        }
        abc::Multiname::Multiname { name, namespace_set }
        | abc::Multiname::MultinameA { name, namespace_set } => {
            let local = abc.string(*name)?;
            let set = abc.constant_pool.namespace_sets.get(*namespace_set as usize);
            if set.is_some_and(|set| {
                set.iter().any(|&ns| {
                    abc.namespace(ns).map(|namespace| namespace.kind == 0).unwrap_or(false)
                })
            }) {
                return Some(format!("*::{local}"));
            }
            if let Some(set) = set {
                let mut explicit_uris = set.iter().filter_map(|&ns| {
                    if namespace_is_explicit_property_ns(abc, ns) {
                        abc.namespace_name(ns)
                    } else {
                        None
                    }
                });
                let first_uri = explicit_uris.next();
                if first_uri.is_some() && explicit_uris.next().is_none() {
                    return Some(format!("{}::{local}", first_uri.unwrap()));
                }
                if set.len() == 1 && namespace_is_explicit_property_ns(abc, set[0]) {
                    let uri = abc.namespace_name(set[0]).unwrap_or("");
                    return Some(format!("{uri}::{local}"));
                }
            }
            Some(local.to_string())
        }
        _ => multiname_name(abc, index),
    }
}

/// Scope lookup retains public package qualification, but not HTTP/Flex
/// internal namespaces.  This lets `mx.rpc.http::HTTPService` find the base
/// class instead of a later same-local-name slot, while Flex internal fields
/// keep their existing local-name behavior.
fn multiname_scope_name(abc: &abc::AbcFile, index: u32) -> Option<String> {
    let (namespace, name) = match abc.multiname(index)? {
        abc::Multiname::QName { namespace, name }
        | abc::Multiname::QNameA { namespace, name } => (*namespace, *name),
        _ => return None,
    };
    let ns = abc.namespace(namespace)?;
    if !matches!(ns.kind, 0x08 | 0x16) {
        return None;
    }
    let uri = abc.namespace_name(namespace)?;
    if uri.is_empty() || uri.contains("://") {
        return None;
    }
    let local = abc.string(name)?;
    Some(format!("{uri}::{local}"))
}

/// If `name` is a vector type name (`Vector.<T>` or
/// `__AS3__.vec::Vector.<T>`), returns the parameter type name `T`.
/// Qualified export name of a script trait, or `None` when its namespace is
/// private (script-internal declarations are not exported to the domain).
fn trait_export_name(abc: &abc::AbcFile, index: u32) -> Option<String> {
    match abc.multiname(index)? {
        abc::Multiname::QName { namespace, name }
        | abc::Multiname::QNameA { namespace, name } => {
            let ns = abc.namespace(*namespace)?;
            if ns.kind == 0x05 {
                return None;
            }
            let local = abc.string(*name)?;
            let uri = abc.namespace_name(*namespace).unwrap_or("");
            if uri.is_empty() {
                Some(local.to_string())
            } else {
                Some(format!("{uri}::{local}"))
            }
        }
        abc::Multiname::Multiname { name, namespace_set }
        | abc::Multiname::MultinameA { name, namespace_set } => {
            let local = abc.string(*name)?;
            let set = abc.constant_pool.namespace_sets.get(*namespace_set as usize)?;
            let mut chosen: Option<&str> = None;
            for &ns_idx in set {
                let Some(ns) = abc.namespace(ns_idx) else { continue };
                if ns.kind == 0x05 {
                    continue;
                }
                chosen = Some(abc.namespace_name(ns_idx).unwrap_or(""));
                break;
            }
            let uri = chosen?;
            if uri.is_empty() {
                Some(local.to_string())
            } else {
                Some(format!("{uri}::{local}"))
            }
        }
        _ => multiname_to_qualified_name(abc, index),
    }
}

fn vector_parameter_from_name(name: &str) -> Option<&str> {
    if name.starts_with("__AS3__.vec::Vector.<") || name.starts_with("Vector.<") {
        let start = name.find(".<")?;
        if let Some(inner) = name[start + 2..].strip_suffix('>') {
            return Some(inner);
        }
    }
    None
}

/// Pops the runtime components of a multiname operand and returns its name.
///
/// Per the AVM2 late-binding rules:
/// - `QName`/`QNameA`/`Multiname`/`MultinameA`/`TypeName` are fully static:
///   the name comes from the constant pool and nothing is popped.
/// - `RTQName`/`RTQNameA` carry a lazy namespace: one namespace value is
///   popped (ignored — resolution here is name-based); the name is static.
/// - `RTQNameL`/`RTQNameLA` carry a lazy name *and* namespace: the name is
///   popped first (top, coerced to string), then the namespace.
/// - `MultinameL`/`MultinameLA` carry a lazy name: the name is popped (top,
///   coerced to string); the namespace set lives in the multiname.
///
/// Callers must have already popped any args/value; the stack then holds
/// `[receiver, <lazy parts>]` with the lazy parts above the receiver.
fn pop_multiname_name(
    abc: &abc::AbcFile,
    index: u32,
    stack: &mut Vec<Value>,
    offset: usize,
) -> Result<String, Avm2Error> {
    match abc.multiname(index) {
        Some(abc::Multiname::MultinameL { .. }) | Some(abc::Multiname::MultinameLA { .. }) => {
            let v = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
            Ok(v.as_string())
        }
        Some(abc::Multiname::RTQNameL { .. }) | Some(abc::Multiname::RTQNameLA { .. }) => {
            let v = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
            let name = v.as_string();
            let _ns = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
            Ok(name)
        }
        Some(abc::Multiname::RTQName { .. }) | Some(abc::Multiname::RTQNameA { .. }) => {
            let _ns = stack.pop().ok_or(Avm2Error::StackUnderflow { offset })?;
            multiname_property_name(abc, index)
                .ok_or(Avm2Error::InvalidIndex { what: "multiname", index, offset })
        }
        _ => multiname_property_name(abc, index)
            .ok_or(Avm2Error::InvalidIndex { what: "multiname", index, offset }),
    }
}

/// True when a `MultinameL`/`MultinameLA` namespace set contains the unnamed
/// public namespace (`Namespace`/`Package` with empty URI), matching Ruffle's
/// `valid_dynamic_name` check.
fn multiname_valid_dynamic_name(abc: &abc::AbcFile, index: u32) -> bool {
    let set_idx = match abc.multiname(index) {
        Some(abc::Multiname::MultinameL { namespace_set }) => *namespace_set,
        // Attribute late multinames are never valid dynamic names
        // (`valid_dynamic_name` excludes attributes).
        Some(abc::Multiname::MultinameLA { .. }) => return false,
        _ => return true,
    };
    let Some(set) = abc.constant_pool.namespace_sets.get(set_idx as usize) else {
        // Hand-built ABCs in the unit tests often omit namespace sets and
        // use the zero entry as the public namespace.  A missing entry is
        // different from a parsed ABC's explicit empty sentinel set.
        return true;
    };
    set.iter().any(|&ni| {
        match abc.constant_pool.namespaces.get(ni as usize) {
            Some(ns) => {
                (ns.kind == 0x08 || ns.kind == 0x16)
                    && abc.string(ns.name).map(|s| s.is_empty()).unwrap_or(false)
            }
            None => false,
        }
    })
}

/// Script initializers and class initializers always execute in AVM2
/// "interpreter mode" (Ruffle `MethodAssociation.is_interpreted`), while
/// ordinary instance/class methods run in JIT mode.
fn method_runs_in_interpreter_mode(abc: &abc::AbcFile, method: u32) -> bool {
    abc.scripts.iter().any(|s| s.init_method == method)
        || abc.classes.iter().any(|c| c.init_method == method)
}

/// Runtime property key resolved from a late-bound multiname for Dictionary
/// and dynamic property access.
#[derive(Clone, Debug)]
enum DynPropKeyKind {
    Str(String),
    Object(ObjId),
    Namespaced(String),
}

#[derive(Clone, Debug)]
struct DynPropKey {
    kind: DynPropKeyKind,
    /// Name used by the pre-Dictionary legacy path (ignores namespaces and
    /// prints bare object ids like the old `Value::as_string`).
    legacy: String,
    numeric: bool,
    /// Set when the runtime operand was a `QName` object. In interpreter mode
    /// Dictionary fast paths use it as an object-space key; in JIT mode the
    /// QName is parsed into a multiname instead.
    qname_obj: Option<ObjId>,
}

impl DynPropKey {
    fn str_key(name: String, numeric: bool) -> Self {
        Self {
            legacy: name.clone(),
            kind: DynPropKeyKind::Str(name),
            numeric,
            qname_obj: None,
        }
    }
}

/// Number of required parameters declared by a script method, used to
/// populate `Function.length` (optional defaults and a trailing `...rest`
/// parameter do not count).
fn method_required_params(abc: &abc::AbcFile, method: u32) -> u32 {
    let Some(mi) = abc.methods.get(method as usize) else { return 0 };
    let mut n = mi.param_count;
    if mi.has_optional() {
        n = n.saturating_sub(mi.optional_defaults.len() as u32);
    }
    // A `...rest` parameter is not included in `param_count`.
    n
}

/// Normalize a non-wrapping index parameter used by `String.substring` and
/// `String.indexOf` into `[0, len]`, matching Flash's helper.
fn string_index(i: f64, len: usize) -> usize {
    if i == f64::INFINITY {
        len
    } else if i < 0.0 {
        0
    } else {
        (i as usize).min(len)
    }
}

/// Normalize a wrapping index parameter used by `String.slice`/`substr`.
/// Flash treats values `<= -1.0` as counting from the end (including
/// `-Infinity` clamping to 0), while `-1 < i < 0` truncates to 0.
fn string_wrapping_index(i: f64, len: usize) -> usize {
    if i <= -1.0 {
        if i.is_infinite() {
            return 0;
        }
        let offset = i as isize;
        len.saturating_sub((-offset) as usize)
    } else if i.is_infinite() {
        len
    } else {
        (i as usize).min(len)
    }
}

/// Convert a trait default value into a runtime Value. Namespace-like and
/// unknown defaults become Undefined.
fn default_to_value(abc: &abc::AbcFile, dv: Option<abc::DefaultValue>) -> Value {
    use abc::DefaultValue as D;
    match dv {
        None | Some(D::Undefined) => Value::Undefined,
        Some(D::Null) => Value::Null,
        Some(D::True) => Value::Bool(true),
        Some(D::False) => Value::Bool(false),
        Some(D::Int(i)) => Value::Number(f64::from(abc.constant_pool.int(i).unwrap_or(0))),
        Some(D::Uint(i)) => Value::Number(f64::from(abc.constant_pool.uint(i).unwrap_or(0))),
        Some(D::Double(i)) => Value::Number(abc.constant_pool.double(i).unwrap_or(f64::NAN)),
        Some(D::String(i)) => Value::String(Rc::from(abc.constant_pool.string(i).unwrap_or(""))),
        _ => Value::Undefined,
    }
}

