impl Avm2 {
    /// Trait default-value conversion with VM access, so namespace-typed
    /// defaults materialize as real `Namespace` objects instead of
    /// `undefined`.
    fn default_to_value_vm(&mut self, abc: &abc::AbcFile, dv: Option<abc::DefaultValue>) -> Value {
        use abc::DefaultValue as D;
        match dv {
            Some(D::Namespace(i))
            | Some(D::Package(i))
            | Some(D::PackageInternal(i))
            | Some(D::Protected(i))
            | Some(D::Explicit(i))
            | Some(D::StaticProtected(i))
            | Some(D::Private(i)) => {
                let uri = abc.namespace_name(i).unwrap_or("").to_string();
                let prefix = if uri.is_empty() {
                    Some(Rc::from(""))
                } else {
                    None
                };
                let proto = self.class_proto_obj("Namespace");
                let id = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    namespace_uri: Some(Rc::from(uri.as_str())),
                    namespace_prefix: prefix,
                    ..Default::default()
                });
                Value::Object(id)
            }
            other => default_to_value(abc, other),
        }
    }
}

/// Default value of an uninitialized slot, by declared type (Ruffle
/// `default_value_for_type`): `0` for int/uint, `NaN` for Number, `false`
/// for Boolean, `null` for reference types, `undefined` when untyped.
fn default_slot_value(abc: &abc::AbcFile, type_name: u32) -> Value {
    // Multiname index zero means "no declared type" (the ABC sentinel),
    // not the first user multiname.  Check it before doing a pool lookup:
    // synthetic ABCs used by the unit tests are zero-based, while parsed
    // ABCs have an implicit sentinel at index zero.
    if type_name == 0 {
        return Value::Undefined;
    }
    let Some(name) = multiname_name(abc, type_name) else {
        return Value::Null;
    };
    match name.as_str() {
        "*" => Value::Undefined,
        "Boolean" | "boolean" | "bool" => Value::Bool(false),
        "Number" | "number" | "double" | "float" => Value::Number(f64::NAN),
        "int" => Value::Number(0.0),
        "uint" => Value::Number(0.0),
        "String" | "string" => string_null_value(),
        _ => Value::Null,
    }
}

/// Local name of a trait whose multiname is in the public namespace, else
/// `None` (internal/private/protected traits are not public properties).
fn public_trait_name(abc: &abc::AbcFile, multiname_idx: u32) -> Option<String> {
    match abc.multiname(multiname_idx)? {
        abc::Multiname::QName { namespace, name }
        | abc::Multiname::QNameA { namespace, name } => {
            let ns = abc.namespace(*namespace)?;
            let is_public = match ns.kind {
                0x16 => true,
                0x08 => abc.string(ns.name).map_or(true, |s| s.is_empty()),
                _ => false,
            };
            if !is_public {
                return None;
            }
            abc.string(*name).map(str::to_owned)
        }
        abc::Multiname::RTQName { name } | abc::Multiname::RTQNameA { name } => {
            abc.string(*name).map(str::to_owned)
        }
        other => match other {
            abc::Multiname::Multiname { name, .. }
            | abc::Multiname::MultinameA { name, .. } => abc.string(*name).map(str::to_owned),
            _ => None,
        },
    }
}

fn method_is_function(abc: &abc::AbcFile, method: u32) -> bool {
    // Older ABCs declare free functions as `Function` traits; Flash CS
    // instead emits closure bodies only referenced by `NewFunction`, with
    // no class/instance/script trait tying them down.
    let mut explicitly_function = false;
    let mut tied_to_member = abc.instances.iter().any(|i| i.init_method == method)
        || abc.classes.iter().any(|c| c.init_method == method)
        || abc.scripts.iter().any(|s| s.init_method == method);
    let mut scan = |traits: &[abc::Trait]| {
        for t in traits {
            match t.kind {
                abc::TraitKind::Function { function, .. } if function == method => {
                    explicitly_function = true;
                }
                abc::TraitKind::Method { method: m, .. }
                | abc::TraitKind::Getter { method: m, .. }
                | abc::TraitKind::Setter { method: m, .. }
                    if m == method =>
                {
                    tied_to_member = true;
                }
                _ => {}
            }
        }
    };
    for s in &abc.scripts {
        scan(&s.traits);
    }
    for i in &abc.instances {
        scan(&i.traits);
    }
    for c in &abc.classes {
        scan(&c.traits);
    }
    for b in &abc.method_bodies {
        scan(&b.traits);
    }
    explicitly_function || !tied_to_member
}

/// Runtime class entry, built from an `abc::InstanceInfo` + `abc::ClassInfo`
/// pair when a file is run.
#[derive(Debug)]
pub struct RuntimeClass {
    pub name: Rc<str>,
    pub super_name: Rc<str>,
    /// Index into [`Avm2::abcs`] of the ABC that defined this class; its
    /// ctor/cinit method indices are only meaningful in that ABC.
    pub abc_id: u32,
    /// The class object (holds static traits).
    pub class_obj: ObjId,
    /// The prototype object (holds instance methods; instances point here).
    pub proto_obj: ObjId,
    /// Method info index of the instance constructor.
    pub ctor: u32,
    /// Method info index of the class initializer (run once, this = class).
    pub cinit: u32,
    pub instance_traits: Vec<abc::Trait>,
    pub class_traits: Vec<abc::Trait>,
    /// Index into `Avm2::classes` of the superclass, if any.
    pub super_idx: Option<usize>,
    /// Absolute slot offset where this class's own slots begin.
    pub slot_base: u32,
    /// Number of Slot/Const traits this class adds.
    pub slot_count: u32,
    /// True once cinit has run.
    pub initialized: bool,
    /// True once linking and trait installation completed.
    pub linked: bool,
    /// Fully-qualified names (as resolved via `multiname_name`) of the ABC
    /// interfaces this class implements.
    pub interfaces: Vec<Rc<str>>,
    /// Scope chain captured at class definition (the NewClass scope stack:
    /// global + pushed superclass objects). AVM2 `getouterscope` in the
    /// class's methods indexes this chain.
    pub class_scope: Vec<ObjId>,
    /// True when this class was compiled as an ABC interface.
    pub is_interface: bool,
    /// True for playerglobal builtin stubs registered by `register_builtins`.
    pub is_builtin: bool,
}

/// Character kind of a frame-1 timeline child, used to pick the default
/// playerglobal class when the SWF has no `SymbolClass` binding for it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TimelineChildKind {
    Sprite,
    Shape,
    Bitmap,
    TextField,
    Button,
    Morph,
    Other,
}

/// Text formatting and layout stored in a DefineEditText tag.  The Player
/// resolves font names and twips here so the AVM2 timeline bridge does not
/// need access to the SWF dictionary.
#[derive(Debug, Clone)]
pub struct TimelineTextFormat {
    pub font: String,
    pub size: f64,
    pub color: u32,
    pub align: String,
    pub left_margin: f64,
    pub right_margin: f64,
    pub indent: f64,
    pub leading: f64,
    pub bold: bool,
    pub italic: bool,
    pub multiline: bool,
    pub word_wrap: bool,
    pub auto_size: bool,
    pub advanced_rendering: bool,
    pub grid_fit: u8,
    pub thickness: f32,
    pub sharpness: f32,
}

/// One display-list symbol placed on a timeline frame (frame 1) that the
/// Player bridges into the AVM2 display tree.  Matrices are in SWF twips.
#[derive(Debug, Clone)]
pub struct TimelineChildSpec {
    /// Stable DisplayList SObject index; used to keep the same AVM2 object
    /// across frame updates and to detect removed timeline children.
    pub so_id: usize,
    /// Globally unique placement-generation id (changes when a pooled/
    /// replaced display slot is reallocated or a template instance remapped).
    pub placement_uid: u64,
    /// Timeline placement depth (ascending z-order within the parent).
    pub depth: i32,
    /// SWF clip-depth boundary for this placement (zero when not a clipper).
    pub clip_depth: i32,
    /// Fully-qualified SymbolClass name, if any (e.g. `pkg.Symbol1_1`).
    pub class_name: Option<String>,
    /// SWF character id of the placed symbol, when known.
    pub character_id: Option<u16>,
    /// Flattened fill geometry for Shape/Morph symbols (shapeFlag hit tests).
    pub shape_edges: Rc<Vec<GfxEdge>>,
    pub kind: TimelineChildKind,
    pub name: Option<String>,
    pub visible: bool,
    /// PlaceObject3 filter list active on this placement (render + `filters`).
    pub filters: Vec<crate::swf::Filter>,
    /// Whether a timeline text field accepts mouse input. SWF no-select text
    /// fields are click-through; read-only static text is handled separately.
    pub mouse_enabled: bool,
    /// Whether this text field was created as static timeline content.
    pub was_static: bool,
    /// Initial SWF text for a timeline TextField.
    pub initial_text: Option<String>,
    /// Original HTML for an HTML-enabled DefineEditText tag.
    pub initial_html: Option<String>,
    /// DefineEditText formatting/layout, when this is a text field.
    pub text_format: Option<TimelineTextFormat>,
    /// Local matrix `(a, b, c, d)` as scale/rotation fractions (16.16 fixed
    /// divided by 65536) and translation in twips.
    pub mat_a: f32,
    pub mat_b: f32,
    pub mat_c: f32,
    pub mat_d: f32,
    pub tx: i32,
    pub ty: i32,
    /// Local geometry bounds `(x, y, width, height)` in pixels for leaf
    /// symbols (Shape/TextField/Bitmap), if known.
    pub bounds: Option<(f64, f64, f64, f64)>,
    /// Stroke-less edge bounds used by `getRect()` (DefineShape4 /
    /// DefineMorphShape2 edge bounds, or same as `bounds` when absent).
    pub edge_bounds: Option<(f64, f64, f64, f64)>,
    /// Number of timeline frames in this symbol (1 for leaves).
    pub total_frames: i32,
    /// Immediate children of this symbol's own frame 1, depth-ordered.
    pub children: Vec<TimelineChildSpec>,
}

/// Active Sprite.startDrag state. Positions and deltas are in stage pixels;
/// the constraint, when present, is in the dragged object's parent space.
#[derive(Debug, Clone, Copy)]
pub struct DragState {
    pub object: ObjId,
    pub last_mouse_x: f64,
    pub last_mouse_y: f64,
    pub lock_center: bool,
    pub constraint: Option<(f64, f64, f64, f64)>,
}

/// Result of trying to link a SymbolClass document class to the root.
#[derive(Debug)]
pub enum RootInstantiation {
    NotFound,
    Instantiated,
    /// The class does not extend Sprite; carries the formatted error line.
    NotSprite(String),
}

/// One active bytecode activation, used for `Error.getStackTrace`.
#[derive(Clone, Copy, Debug)]
struct FrameInfo {
    abc_id: u32,
    method: u32,
    class: Option<ObjId>,
    builtin: Option<&'static str>,
}

/// Native Date operations (see `ScriptObject::date_op`).
#[derive(Clone, Copy, Debug)]
enum DateOp {
    Parse,
    Utc,
    GetTime,
    SetTime,
    GetTimezoneOffset,
    GetFullYear,
    GetMonth,
    GetDate,
    GetDay,
    GetHours,
    GetMinutes,
    GetSeconds,
    GetMilliseconds,
    GetUTCFullYear,
    GetUTCMonth,
    GetUTCDate,
    GetUTCDay,
    GetUTCHours,
    GetUTCMinutes,
    GetUTCSeconds,
    GetUTCMilliseconds,
    SetFullYear,
    SetMonth,
    SetDate,
    SetHours,
    SetMinutes,
    SetSeconds,
    SetMilliseconds,
    SetUTCFullYear,
    SetUTCMonth,
    SetUTCDate,
    SetUTCHours,
    SetUTCMinutes,
    SetUTCSeconds,
    SetUTCMilliseconds,
    ToString,
    ToDateString,
    ToTimeString,
    ToLocaleString,
    ToLocaleDateString,
    ToLocaleTimeString,
    ToUTCString,
    ToJSON,
}

/// Element type of a `Vector.<T>`.
#[derive(Clone, Debug, PartialEq)]
enum VectorElem {
    Star,
    Object,
    Int,
    UInt,
    Number,
    Boolean,
    String,
    /// A user/builtin class type: `class_obj` for hierarchy checks,
    /// `qualified` is the package-qualified display name.
    Class { class_obj: ObjId, local: Rc<str>, qualified: String },
    /// A nested `Vector.<...>`.
    Vector { elem: Box<VectorElem>, qualified: String },
}

impl VectorElem {
    /// Qualified parameter name used in the parameterised class name.
    fn qualified_name(&self) -> String {
        match self {
            VectorElem::Star => "*".to_string(),
            VectorElem::Object => "Object".to_string(),
            VectorElem::Int => "int".to_string(),
            VectorElem::UInt => "uint".to_string(),
            VectorElem::Number => "Number".to_string(),
            VectorElem::Boolean => "Boolean".to_string(),
            VectorElem::String => "String".to_string(),
            VectorElem::Class { qualified, .. } => qualified.clone(),
            VectorElem::Vector { qualified, .. } => qualified.clone(),
        }
    }
    fn is_numeric(&self) -> bool {
        matches!(self, VectorElem::Int | VectorElem::UInt | VectorElem::Number)
    }
}

/// Runtime storage of a `Vector.<T>` instance.
#[derive(Clone, Debug)]
pub struct VectorObj {
    elem: VectorElem,
    fixed: bool,
    items: Vec<Value>,
}

/// Native Vector method operations (see `ScriptObject::vector_op`).
#[derive(Clone, Copy, Debug)]
enum VectorOp {
    Concat,
    Join,
    ToLocaleString,
    Some,
    Every,
    Filter,
    ForEach,
    Map,
    IndexOf,
    LastIndexOf,
    Pop,
    Push,
    Shift,
    Unshift,
    InsertAt,
    RemoveAt,
    Reverse,
    Slice,
    Sort,
    Splice,
}

/// Native `flash.geom.Matrix3D` / `Vector3D` operations.
#[derive(Clone, Copy, Debug)]
enum GeomOp {
    MIdentity,
    MClone,
    MAppend,
    MPrepend,
    MAppendTranslation,
    MPrependTranslation,
    MAppendScale,
    MPrependScale,
    MAppendRotation,
    MPrependRotation,
    MDeltaTransformVector,
    MTransformVector,
    MTransformVectors,
    MTranspose,
    MInvert,
    MRecompose,
    MDecompose,
    MCopyColumnTo,
    MCopyColumnFrom,
    MCopyRowTo,
    MCopyRowFrom,
    MCopyFrom,
    MCopyToMatrix3D,
    MCopyRawDataFrom,
    MCopyRawDataTo,
    MInterpolate,
    MInterpolateTo,
    VToString,
    VClone,
    VCopyFrom,
    VSetTo,
    VAdd,
    VSubtract,
    VIncrementBy,
    VDecrementBy,
    VScaleBy,
    VNegate,
    VProject,
    VNormalize,
    VDotProduct,
    VCrossProduct,
    VEquals,
    VNearEquals,
    VAngleBetween,
    VDistance,
    UProjectVector,
    UProjectVectors,
}

/// Native `flash.geom.Matrix` / `Point` / `Rectangle` operations.
#[derive(Clone, Copy, Debug)]
enum Geom2dOp {
    MatrixClone,
    MatrixConcat,
    MatrixCopyFrom,
    MatrixCreateBox,
    MatrixCreateGradientBox,
    MatrixDeltaTransformPoint,
    MatrixIdentity,
    MatrixInvert,
    MatrixRotate,
    MatrixScale,
    MatrixSetTo,
    MatrixTransformPoint,
    MatrixTranslate,
    MatrixCopyRowTo,
    MatrixCopyColumnTo,
    MatrixCopyRowFrom,
    MatrixCopyColumnFrom,
    PointClone,
    PointAdd,
    PointSubtract,
    PointNormalize,
    PointOffset,
    PointPolar,
    PointDistance,
    PointInterpolate,
    PointStaticPolar,
    PointEquals,
    RectClone,
    RectInflate,
    RectInflatePoint,
    RectOffset,
    RectOffsetPoint,
    RectContains,
    RectContainsPoint,
    RectContainsRect,
    RectIntersects,
    RectIntersection,
    RectUnion,
    RectIsEmpty,
    RectSetEmpty,
    RectEquals,
    RectCopyFrom,
    RectSetTo,
    PerspectiveToMatrix3D,
}

enum JsonReplacer {
    Function(Value),
    PropList(ObjId),
}

/// Insert into an ordered JSON object, overwriting an existing key in place
/// (matching `serde_json::Map::insert`).
fn json_object_insert(
    entries: &mut Vec<(String, crate::avm2_json::JsonValue)>,
    key: String,
    value: crate::avm2_json::JsonValue,
) {
    if let Some(e) = entries.iter_mut().find(|(k, _)| *k == key) {
        e.1 = value;
    } else {
        entries.push((key, value));
    }
}

/// Per-display-object timeline playback state exposed through MovieClip
/// properties ('currentFrame', 'totalFrames', 'isPlaying').
#[derive(Clone, Copy, Debug)]
pub struct TimelineFrameInfo {
    pub current_frame: i32,
    pub total_frames: i32,
    pub playing: bool,
}

/// Per-symbol SWF timeline definition: one spec snapshot per 0-based frame,
/// plus frame labels as (0-based frame index, name) and scene boundaries from
/// DefineSceneAndFrameLabelData (0-based start frames).
#[derive(Debug, Clone)]
pub struct SymbolTimelineDef {
    pub frames: Vec<Vec<TimelineChildSpec>>,
    pub labels: Vec<(i32, String)>,
    pub scenes: Vec<(i32, String)>,
}

/// Timeline-placement bookkeeping a child commits before its constructor
/// runs (see `Avm2::pending_ctor_bookkeeping`).
#[derive(Debug, Clone, Copy)]
struct TimelinePlacementCommit {
    so_id: usize,
    uid: u64,
    char_id: Option<u16>,
    depth: i32,
    parent: ObjId,
}

/// Per-instance playback state for a MovieClip driven by its SWF symbol
/// timeline inside the VM (constructor-created clips, not yet bridged to a
/// Player DisplayList thread).
#[derive(Debug, Clone)]
struct ObjTimelineState {
    char_id: u16,
    current_frame: i32,
    /// Template spec so_id -> per-instance VM so_id (keeps object identity
    /// stable across frame changes for this one instance). Template so_ids
    /// are stable per placement; walk specs never go through this map.
    so_map: HashMap<usize, usize>,
}

/// Definitions and parent link for one flash.system.ApplicationDomain.
/// Class indices refer to `Avm2::classes`; keeping them per domain is
/// essential when different loaded SWFs export the same local class name.
#[derive(Debug, Clone, Default)]
struct ApplicationDomainState {
    parent: Option<ObjId>,
    /// Script-global object for this domain. Its prototype is the parent
    /// domain's global (or the playerglobal scope for the main domain).
    global: Option<ObjId>,
    definitions: HashMap<String, usize>,
    /// Exported script functions/constants, keyed by local and qualified name.
    values: HashMap<String, Value>,
    resources_loaded: bool,
    symbol_timelines: HashMap<u16, Rc<SymbolTimelineDef>>,
    class_symbol_ids: HashMap<String, u16>,
    bitmap_assets: HashMap<u16, crate::bitmap::BitmapData>,
    embedded_bytearrays: HashMap<u16, Rc<Vec<u8>>>,
}

/// Identity key for bound-method receivers. Strings compare by allocation
/// pointer (matching Ruffle's `ValueKey`, so concatenated and literal text
/// stay distinct), while numbers compare by raw bits so `0.0`/`-0.0`/NaN stay
/// distinct.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) enum BoundReceiverKey {
    Undefined,
    Null,
    Bool(bool),
    Number(u64),
    String(usize),
    Object(ObjId),
}

/// The runtime: heap + global scope + trace buffer + class table + scope stack.
#[derive(Debug)]
pub struct Avm2 {
    heap: Heap,
    /// Toplevel global object holding playerglobal builtins (classes,
    /// top-level functions, constants). Kept distinct from script globals.
    global_scope: ObjId,
    /// Per-movie script global object: target of script traits, top-level
    /// `this`, unbound function receiver, and `GetGlobalScope`.
    script_global: ObjId,
    trace_buf: Rc<RefCell<Vec<String>>>,
    /// Runtime class table. Persists across `run_abc` calls so a later ABC
    /// can reference definitions from an earlier one.
    classes: Vec<RuntimeClass>,
    /// `(run epoch, class info index)` -> `classes` index. The epoch keeps
    /// per-file class indices from colliding when several ABCs share a runtime.
    created: HashMap<(u32, u32), usize>,
    /// Incremented at the start of every `run_abc`.
    run_epoch: u32,
    class_idx_by_obj: HashMap<ObjId, usize>,
    class_idx_by_proto: HashMap<ObjId, usize>,
    class_by_name: HashMap<Rc<str>, usize>,
    /// Runtime `registerClassAlias` names -> class objects.
    class_aliases: HashMap<String, ObjId>,
    /// ApplicationDomain object -> its own definitions and parent domain.
    application_domains: HashMap<ObjId, ApplicationDomainState>,
    /// Stable ABC id -> domain that loaded it. Method and class indices are
    /// ABC-local, so this also provides the resource namespace for a class.
    abc_domains: HashMap<u32, ObjId>,
    /// Domain used while loading/instantiating the current SWF. Loader event
    /// callbacks still use the main domain for getDefinitionByName.
    active_application_domain: Option<ObjId>,
    /// Per-execution scope chain (PushScope/PopScope), truncated per call.
    scopes: Vec<ObjId>,
    /// Static type narrowing of each `scopes` entry, set when the entry was
    /// pushed directly after a class-typed `coerce` (avmplus scope optimizer).
    scope_static: Vec<Option<ObjId>>,
    /// Class through which the next `call_method` was dispatched (set by
    /// `call_value` from the invoked method entry, consumed by `call_method`):
    /// re-executed `NewClass` produces several classes sharing one method
    /// index, so `method_owner_class` alone would pick the wrong one.
    dispatch_class: Option<ObjId>,
    /// Class type recorded by the most recent `coerce` on an object, consumed
    /// by an immediately following PushScope/PushWith.
    pending_coerce: Option<(ObjId, ObjId)>,
    /// Defining classes of the methods currently executing (for super calls).
    cur_class: Vec<ObjId>,
    /// Current bytecode call nesting depth (guards the native Rust stack).
    call_depth: u32,
    /// Every ABC that has run, kept so cross-ABC method references resolve
    /// against the ABC that actually defines the method (method indices are
    /// only unique within one ABC).
    abcs: Vec<Rc<abc::AbcFile>>,
    /// Decoded method bodies keyed by the stable loaded-ABC id and method.
    /// Temporary, unregistered ABC borrows deliberately do not use this cache.
    decoded_bodies: HashMap<(u32, u32), Rc<DecodedBody>>,
    /// Address of an ABC object (either the caller's borrow or a stored
    /// `Rc`'s heap pointer) -> index in `abcs`.
    abc_ptrs: HashMap<usize, u32>,
    /// Per-activation byte offset of the currently executing instruction.
    /// Used by the exception trampoline: a parent catches errors raised by a
    /// nested call at the call instruction's own offset, matching Ruffle's
    /// per-activation `handle_err`.
    offset_stack: Vec<usize>,
    /// Class object -> `(abc id, script index)` that defines it, so a class's
    /// script initializer can run lazily on first use (matching AVM2's lazy
    /// script initialization; Flex relies on this for static-init ordering).
    class_script: HashMap<ObjId, (u32, u32)>,
    /// Script initializers already started, keyed by `(abc id, script index)`.
    script_initialized: HashMap<(u32, u32), bool>,
    /// Function objects currently being invoked (for `arguments.callee`).
    callee_stack: Vec<Option<ObjId>>,
    /// Callee supplied by `call_value` for the next direct `call_method`.
    next_callee: Option<ObjId>,
    /// Active bytecode frames (innermost last) for Error stack traces.
    frames: Vec<FrameInfo>,
    /// The most recent explicit `throw` value and its call stack.  Unlike
    /// Error objects, arbitrary thrown values have no object in which to
    /// store a stack, so the VM keeps it for uncaught-error reporting.
    last_throw: Option<(Value, Rc<str>)>,
    /// Per-activation scope metadata: (local scope base index in `scopes`,
    /// captured outer scope chain for closures).
    scope_frames: Vec<(usize, Vec<ObjId>)>,
    /// Outer scope chain handed from `call_value` to the next `call_method`.
    pending_outer_scopes: Option<Vec<ObjId>>,
    /// SWF file version of the loaded movie (drives version-dependent
    /// global behaviour such as `encodeURI`). Defaults to 11 for tests
    /// that run ABC bytecode without a SWF container.
    swf_version: u8,
    /// Embedded outline fonts available to TextField layout, keyed by the
    /// normalized font name and by DefineEditText's font-class alias.
    font_metrics: HashMap<String, Arc<crate::swf::FontDef>>,
    /// Process-wide E4X settings exposed through XML.settings().
    xml_settings: avm2_e4x::XmlSettings,
    /// Current `default xml namespace` directive (empty means no default).
    default_xml_namespace: String,
    /// Legacy flash.xml identity caches, keyed by shared E4X node pointer.
    legacy_wrappers: HashMap<usize, ObjId>,
    legacy_children: HashMap<usize, ObjId>,
    legacy_attributes: HashMap<usize, ObjId>,
    legacy_child_owner: HashMap<ObjId, usize>,
    legacy_links: HashMap<usize, LegacyLinkOverrides>,
    /// XML notification callbacks, shared by all wrappers of a node.
    xml_notifications: HashMap<usize, Value>,
    /// Parameterised Vector class object -> its element type.
    vector_class_elem: HashMap<ObjId, VectorElem>,
    /// Per-script slot id offset (0-based) for script-global traits, keyed by
    /// `(abc id, method index)`. AVM2 script trait slot ids are script-local
    /// 1-based; multiple scripts share one global object, so each script's
    /// slots are allocated a disjoint range.
    method_slot_base: HashMap<(u32, u32), u32>,
    /// Next free 1-based global script slot id.
    next_script_slot: u32,
    /// Declared type names for traits with a slot, keyed by
    /// `(target object, 1-based effective slot id)`.
    slot_types: HashMap<(ObjId, usize), String>,
    /// Cache: `(abc id, method)` -> the class object whose trait defines the
    /// method, used for `super` resolution and frame display names.
    method_class_cache: HashMap<(u32, u32), Option<ObjId>>,
    /// Whether each active bytecode activation runs in AVM2 "interpreter
    /// mode" (script initializers and class initializers), matching Ruffle's
    /// `Activation::is_interpreter()`. Affects dynamic-name verifier paths.
    interpreter_stack: Vec<bool>,
    /// Document class instance created for the root timeline, used to drive
    /// `addFrameScript` callbacks as the SWF timeline advances.
    root_obj: Option<ObjId>,
    /// Qualified names of non-private script traits exported into the
    /// application domain (used by `getQualifiedDefinitionNames`).
    domain_defined_names: Vec<String>,
    /// Eager final-script initializers queued by `load_abc`, run by
    /// `run_pending_eager_scripts` once every DoABC in the movie is loaded.
    pending_eager_scripts: Vec<(u32, u32)>,
    /// Eager DoABC final-script initializers deferred to a later root frame
    /// (0-based SWF frame, abc id, script index), run when that frame executes.
    frame_eager_scripts: Vec<(i32, u32, u32)>,
    /// SymbolClass class names deferred to a later root frame; looking the
    /// class up at that frame runs its initializer like Flash/Ruffle.
    frame_symbol_classes: Vec<(i32, Rc<str>)>,
    /// DoABC/DoABC2 files attached to later root frames (0-based SWF frame,
    /// parsed ABC, lazy flag). They are registered only when that frame runs,
    /// so earlier frames cannot resolve classes defined in later ABCs.
    frame_abcs: Vec<(i32, Rc<abc::AbcFile>, bool)>,
    /// Root frames whose deferred eager tags have already run.
    processed_eager_frames: Vec<i32>,
    /// Cache of extracted bound methods keyed by (source method, receiver).
    /// Reading the same method off the same receiver returns the same
    /// Function object, while distinct primitive receivers get distinct ones.
    bound_method_cache: HashMap<(ObjId, BoundReceiverKey), ObjId>,
    /// Interned `PushString` literals. Constant-pool text yields the same
    /// `Rc<str>` pointer on every push, matching the stable atom identity of
    /// Flash/Ruffle string constants (corpus `primitive_bound_methods`).
    literal_string_cache: HashMap<String, Rc<str>>,
    /// Deduplicated string-concatenation results. Kept separate from the
    /// literal table so a runtime-built `"abc"` is not pointer-identical to a
    /// constant `"abc"`, while repeated concatenations of the same operands
    /// still share one pointer.
    concat_string_cache: HashMap<String, Rc<str>>,
    /// Shared Stage object exposed by root/display-list objects.
    stage_obj: Option<ObjId>,
    /// Stage dimensions in pixels (SWF header frame size).
    stage_w: f64,
    stage_h: f64,
    /// Host scale mode used to fit the stage into the render target.
    stage_scale_mode: u8,
    /// Viewport pixels per stage pixel (normally 1, HiDPI hosts may use 2).
    stage_contents_scale_factor: f64,
    /// Set by Stage.invalidate(); the host dispatches Event.RENDER on the
    /// next render and clears it.
    stage_invalidated: bool,
    /// PerspectiveProjection state for standalone instances.
    persp_state: HashMap<ObjId, PerspState>,
    /// PerspectiveProjection state stored on display objects.
    persp_display: HashMap<ObjId, PerspState>,
    /// PerspectiveProjection facade returned by Transform -> display owner.
    persp_link: HashMap<ObjId, ObjId>,
    /// Last mouse position in stage coordinates.
    mouse_x: f64,
    mouse_y: f64,
    /// Current and pressed mouse targets, used for click generation and
    /// over/out transitions.
    mouse_target: Option<ObjId>,
    mouse_down_target: Option<ObjId>,
    mouse_down_button: u8,
    mouse_down_click_index: Option<u32>,
    /// Anchor for mouse drag selection in a TextField.
    text_selection_anchor: Option<(ObjId, usize)>,
    drag_object: Option<DragState>,
    /// Current keyboard focus and physical-key state used by the input bridge.
    focus_target: Option<ObjId>,
    /// Text inserted by IME preedit whose TextEvent is committed on focus loss.
    ime_pending_text: Option<(ObjId, String)>,
    keys_down: std::collections::HashSet<(i32, u32)>,
    key_ctrl: bool,
    key_alt: bool,
    key_shift: bool,
    mouse_registered_cursors: std::collections::HashSet<String>,
    /// `Mouse.cursor` state. `None` means automatic cursor selection, while
    /// a custom registered name is kept separately for the AVM2 getter.
    mouse_forced_cursor: Option<String>,
    mouse_current_custom_cursor: Option<String>,
    /// Cursor exposed to the UI/test input bridge after automatic hover and
    /// forced-cursor resolution (Arrow, Hand, IBeam, Grab, ...).
    mouse_ui_cursor: String,
    /// Counter for default timeline instance names (`instanceN`).
    instance_counter: i32,
    /// DisplayList SObject index -> AVM2 object for timeline-placed children.
    timeline_objs: HashMap<usize, ObjId>,
    /// AVM2 container -> timeline child objects last synced for it (used to
    /// preserve script-added children when a frame update rebuilds the list).
    timeline_children_of: HashMap<ObjId, Vec<ObjId>>,
    /// Reverse mapping AVM2 timeline object -> DisplayList SObject index.
    timeline_so_of: HashMap<ObjId, usize>,
    /// Character id backing each timeline-placed AVM2 object (detects symbol
    /// replacement reusing the same DisplayList SObject slot).
    timeline_char_of: HashMap<ObjId, Option<u16>>,
    /// Per-parent timeline depth list (depth -> owning timeline child),
    /// mirroring Ruffle's ChildContainer depth_list. Script addChildAt moves
    /// a child only in the render list; timeline Place/RemoveObject operates
    /// on this map, which drives render-list insertion anchors.
    timeline_depth_lists: HashMap<ObjId, std::collections::BTreeMap<i32, ObjId>>,
    /// Timeline placement-generation ids removed by ActionScript removeChild:
    /// subsequent frame specs for the same still-persisting placement are
    /// ignored until the timeline places a new instance (new generation).
    timeline_removed_uids: std::collections::HashSet<u64>,
    /// Placement-generation id backing each timeline-placed AVM2 object.
    timeline_uid_of: HashMap<ObjId, u64>,
    /// Whether a document root clip is currently attached to the Stage
    /// (defaults true; toggled when Stage.addChild/removeChild moves it).
    root_on_stage: HashMap<ObjId, bool>,
    /// Pending timeline control requests for the Player to apply.
    pub timeline_cmds: Vec<TimelineCmd>,
    /// DisplayList SObject filters mirrored from PlaceObject3 placements,
    /// keyed by SObject index; applied to timeline objects as they are
    /// created (`filter_classes.rs`).
    placement_filters: std::collections::HashMap<usize, Vec<crate::swf::Filter>>,
    /// Filter lists assigned from script code that the Player must push to
    /// the display layer's SObjects (render path), as `(obj, filters)`.
    pending_filter_updates: Vec<(ObjId, Vec<crate::swf::Filter>)>,
    /// Frame-0 timeline children for the document-class root, installed right
    /// after root instance allocation and before its constructor body runs
    /// (Flash places timeline children before the constructor executes).
    pending_root_timeline: Option<Vec<TimelineChildSpec>>,
    /// True while instantiating Loader.content: marks the root clip as a
    /// timeline-placed child root without replacing `root_obj` or attaching
    /// to the Stage.
    pending_child_root: bool,
    /// LoaderInfo associated with the root currently being constructed for a
    /// Loader.loadBytes/load request.
    pending_loader_info: Option<ObjId>,
    /// Loader roots reattached directly to the Stage; their frame scripts run
    /// after the current ActionScript callback returns.
    pending_reattach_frames: Vec<ObjId>,
    /// Root clip produced by the most recent instantiate_loaded_root call.
    last_loaded_root: Option<ObjId>,
    /// Directory used to resolve relative `Loader.load(URLRequest)` URLs.
    loader_base_dir: Option<String>,
    /// URL exposed by the main document's LoaderInfo.
    root_loader_url: String,
    /// Raw SWF bytes backing the main document's LoaderInfo.bytes.
    root_loader_bytes: Option<Vec<u8>>,
    /// LoaderInfo object created for the main document root.
    root_loader_info: Option<ObjId>,
    /// Whether the root LoaderInfo init/progress/complete events fired.
    root_loader_events_fired: bool,
    /// URL of the SWF currently executing loader/frame scripts.
    current_movie_url: String,
    /// Loader instance -> its LoaderInfo object.
    loader_info_by_loader: HashMap<ObjId, ObjId>,
    /// Explicit ByteArray backing each ApplicationDomain's `domainMemory`
    /// property. Absence means the hidden default memory is in use.
    domain_memory: HashMap<ObjId, ObjId>,
    /// Hidden 1024-byte memory used while `domainMemory` is null.
    default_domain_memory: HashMap<ObjId, ObjId>,
    /// Asynchronous Loader.load requests awaiting the next Player tick.
    pending_loaders: Vec<LoaderRequest>,
    /// Asynchronous URLLoader.load requests awaiting the next Player tick.
    pending_url_loads: Vec<UrlLoadRequest>,
    /// Worker state notifications awaiting the next event-drain pass.
    pending_worker_events: Vec<(ObjId, &'static str)>,
    /// Normalized LocalConnection channel -> connected receiver.
    local_connections: HashMap<String, ObjId>,
    /// LocalConnection sends awaiting end-of-frame delivery.
    pending_local_connection_events: Vec<LocalConnectionEvent>,
    /// Active flash.utils.Timer instances.
    timer_states: Vec<(ObjId, TimerState)>,
    /// Pending flash.utils.setTimeout/setInterval callbacks.
    timeouts: Vec<TimeoutEntry>,
    /// Next id handed out by setTimeout/setInterval (Flash never uses 0).
    next_timeout_id: u32,
    /// Creation sequence shared by Timer instances and timeouts.
    next_timer_seq: u64,
    /// Virtual clock in milliseconds: frame time accumulated by
    /// `tick_timers`, plus the deterministic busy-wait advance of
    /// `timer_now_ms` (getTimer).
    clock_ms: f64,
    /// getTimer() calls seen since the last `tick_timers`; repeated calls
    /// within one tick advance the clock so script busy-waits terminate.
    gettimer_calls: u32,
    /// Stage.quality string (affects off-stage concatenatedMatrix).
    stage_quality: String,
    /// Stage.frameRate reported by the Stage object.
    stage_frame_rate: f64,
    /// Stage.color (alpha is always forced opaque on readback).
    stage_color: u32,
    /// Stage.stageFocusRect.
    stage_stage_focus_rect: bool,
    /// Stage.displayState.
    stage_display_state: String,
    /// Stage.colorCorrection.
    stage_color_correction: String,
    /// Lazily-created Stage.stage3Ds Vector.<Stage3D>.
    stage_stage3ds: Option<ObjId>,
    /// Timeline frame state per AVM2 display object, refreshed from the
    /// Player's DisplayList threads each tick.
    frame_info: HashMap<ObjId, TimelineFrameInfo>,
    /// Flash's broadcast_list: for enterFrame/exitFrame/frameConstructed/
    /// render, every object that has ever registered a listener for the
    /// event, in registration order. Broadcasts follow this order (not the
    /// display-tree order) and reach off-stage objects too.
    broadcast_list: HashMap<String, Vec<ObjId>>,
    /// While true, timeline-placement `added`/`addedToStage` events are
    /// queued instead of dispatched: placements (and construction) run in
    /// the frame tick's Enter phase, but their events fire after the
    /// enterFrame broadcast (Ruffle fires them in the Construct phase).
    defer_added_events: bool,
    /// Queued (child, fire addedToStage) placement events.
    deferred_added: Vec<(ObjId, bool)>,
    /// SWF root timeline length; used before the Player supplies frame info.
    root_total_frames: i32,
    /// DefineSceneAndFrameLabelData for the root timeline (0-based scene
    /// starts, 0-based label frames). Populated from the SWF's root tags.
    root_scenes: Vec<(i32, String)>,
    root_labels: Vec<(i32, String)>,
    /// Root timeline definition (per-frame spec templates + labels/scenes),
    /// built from the root tag stream like symbol timelines. Lets gotos on
    /// the root run their nested frame synchronously in the VM.
    root_timeline_def: Option<Rc<SymbolTimelineDef>>,
    /// Objects whose timeline children were installed by a VM symbol
    /// timeline before their constructor ran; their subtrees must not be
    /// re-reconciled from DisplayList snapshots.
    vm_timeline_owned: std::collections::HashSet<ObjId>,
    /// The object whose frame script is currently executing (a gotoAndStop
    /// on it is queued until the script returns, like Flash).
    executing_frame_script: Option<ObjId>,
    /// Gotos queued while their target's frame script executes; each entry
    /// overwrites an earlier queued goto for the same object. The last field
    /// is an absolute 0-based frame target (nextFrame/prevFrame), which
    /// bypasses label/scene resolution.
    queued_gotos: Vec<(ObjId, Value, Option<Value>, bool, Option<i32>)>,
    /// SWF<=9 goto child syncs deferred to the next Construct phase (Ruffle
    /// runs no nested frame: the placed children are constructed by the next
    /// `construct_frame` pass). Entries are (obj, target frame0, old frame0).
    pending_goto_syncs: Vec<(ObjId, i32, i32)>,
    /// Ruffle `has_pending_script` per clip, evaluated at the Construct
    /// phase: a frame script only runs at the FrameScripts phase if the
    /// clip's construct-check frame had one (a mid-tick goto must not pull
    /// its target frame's script into the same tick).
    script_gate: std::collections::HashMap<ObjId, bool>,
    /// Last timeline placement matrix applied per object: a re-placement
    /// whose matrix changed (or whose character changed) re-applies the
    /// placement transform; unchanged placements keep script-assigned
    /// transforms.
    timeline_place_mat: std::collections::HashMap<ObjId, [f32; 6]>,
    /// Timeline-placement bookkeeping committed before the constructor runs:
    /// a goto issued from a constructor re-enters timeline sync and must see
    /// this child as an existing placement (otherwise it re-creates the
    /// child and re-enters the constructor, looping forever).
    pending_ctor_bookkeeping: Option<TimelinePlacementCommit>,
    /// frame_info as of the previous tick's end: `removed` events fire
    /// before the frame counter advances (Flash processes RemoveObject tags
    /// with the old frame number).
    prev_frame_info: HashMap<ObjId, TimelineFrameInfo>,
    /// Clips whose next enterFrame broadcast is suppressed: a goto
    /// issued during an enterFrame handler already ran the target
    /// frame's lifecycle, so the following tick skips the enterFrame
    /// event (Ruffle `skip_next_enter_frame`).
    skip_next_enter_frame: std::collections::HashSet<ObjId>,
    /// True while an enterFrame broadcast is dispatching.
    in_enter_frame_broadcast: bool,
    /// Set on a skip tick: the DisplayList thread advanced one frame
    /// while the VM playhead was held, so the next tick's effective
    /// current frame is one behind the mirrored thread frame.
    skip_debt: bool,
    /// Character id -> decoded embedded bitmap pixels (0xAARRGGBB).
    bitmap_assets: HashMap<u16, crate::bitmap::BitmapData>,
    /// BitmapData subclasses whose superclass constructor has not run yet.
    /// Their native getters must report #2015 until that point, even when a
    /// linked SWF asset has already been attached for later use.
    bitmapdata_early_invalid: std::collections::HashSet<ObjId>,
    /// Character id -> DefineBinaryData payload for embedded ByteArray classes.
    embedded_bytearrays: HashMap<u16, Rc<Vec<u8>>>,
    /// Character id -> per-frame placement template.
    symbol_timelines: HashMap<u16, Rc<SymbolTimelineDef>>,
    /// Symbol class local/qualified name -> character id.
    class_symbol_ids: HashMap<String, u16>,
    /// VM-side timeline playback state for constructor-created MovieClips.
    obj_timelines: HashMap<ObjId, ObjTimelineState>,
    /// Next per-instance VM timeline SObject id (kept >= 1<<30 so it never
    /// collides with Player DisplayList object indices).
    next_vm_so_id: usize,
    /// Character id to attach as this instance's timeline before its
    /// constructor runs (set by construct_timeline_child_obj for VM specs).
    pending_symbol_timeline: Option<u16>,
    /// Playing state requested (stop()/play()) before a VM timeline was
    /// attached; consumed by attach_symbol_timeline.
    pending_playing: HashMap<ObjId, bool>,
    /// (parent, instance name, frame-1 children, initial text, initial HTML)
    /// applied to a timeline child before its constructor runs: Flash places
    /// children on the display list (named, parented, subtree constructed)
    /// before constructing them, so `this.name` / `this.parent` / nested
    /// children are visible in the constructor body. Text is initialized at
    /// the same point for linked TextField subclasses.
    pending_child_placement: Option<(
        ObjId,
        Rc<str>,
        Vec<TimelineChildSpec>,
        Option<String>,
        Option<String>,
    )>,
    /// Timeline children whose AVM2 construction is triggered by `super()`.
    /// The render-list placements are reserved before the constructor body,
    /// but their objects are not constructed until the superclass constructor.
    deferred_timeline_children: HashMap<ObjId, Vec<TimelineChildSpec>>,
    /// Parent instance-name assignments delayed during nested button-frame
    /// construction. The object can be visible through `getChildAt` only
    /// after its constructor has run, while the first button is exposed
    /// between frameConstructed and the root frame scripts.
    pending_timeline_parent_fields: Vec<(ObjId, Rc<str>, ObjId)>,
    defer_timeline_parent_fields: bool,
    hold_timeline_ctors: bool,
    /// Parents whose `pending_placements` was previewed by an Enter-phase
    /// sync (children placed in the DisplayList but not yet constructed).
    /// The following Construct-phase sync clears the preview instead of
    /// restoring the previewed count.
    pending_preview_parents: std::collections::HashSet<ObjId>,
    /// fscommand("quit") lifecycle: 0=off, 1=waiting for the current
    /// frame's exit, 2=one exit observed, 3=player stopped.
    fscommand_quit: u8,
    /// Non-zero while constructing a timeline child, suppressing automatic
    /// symbol-timeline lookup by class name.
    constructing_timeline_child: u32,
    /// Constructor bodies deferred while a timeline placement sync runs.
    /// Ruffle places every child of a frame (including nested subtrees)
    /// before running any constructor, so `instanceN` numbering and
    /// `numChildren` inside constructors see the complete frame.
    deferred_timeline_ctors: Vec<DeferredTimelineCtor>,
    /// `(parent, child)` pairs whose `added` event waits until the
    /// child's constructor body has run (ctor bodies are deferred
    /// during placement; Ruffle fires `added` from
    /// `fire_added_events` after construction). Dispatched in creation
    /// order when the outermost sync completes.
    /// Timeline-placement `added` events queued until the placing sync's
    /// constructor bodies have run, as (seq, parent, child) — the seq makes
    /// the per-sync dispatch robust against nested flushes removing
    /// entries (a stale positional base would drain out of range).
    deferred_added_events: Vec<(usize, ObjId, ObjId)>,
    deferred_added_seq: usize,
}

/// A timeline child's constructor body, deferred until all frame
/// placements of the outermost sync have been allocated.
#[derive(Debug)]
pub struct DeferredTimelineCtor {
    pub inst: ObjId,
    pub class_abc: Rc<abc::AbcFile>,
    pub ctor: u32,
    pub class_obj: ObjId,
}

