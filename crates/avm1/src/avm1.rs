//! Small ActionScript 1 (AVM1) bytecode interpreter for timeline control and
//! simple logic. The original C player compiled the interpreter but disabled
//! it with an early `return;` in `SPlayer::DoActions`, and the C# Raster2 port
//! stubbed `DoActions()` out completely; this implementation re-enables a
//! useful subset (play/stop/goto, variables, arithmetic, trace, properties).

use crate::display::DisplayList;
use crate::geom::{fmul, SPoint};
use crate::swf::Character;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::rc::Rc;

#[derive(Clone, Debug)]
pub struct Avm1Function {
    name: String,
    params: Vec<String>,
    /// Register index per parameter (DefineFunction2), if any.
    param_regs: Vec<Option<u8>>,
    /// DefineFunction2 flags (PRELOAD_*/SUPPRESS_*); 0 for DefineFunction.
    flags: u16,
    code: Rc<Vec<u8>>,
    constants: Vec<String>,
    /// Own script-assigned properties (e.g. `fn.toString = null`).
    props: RefCell<HashMap<String, Value>>,
    /// Own `addProperty` accessors (e.g. a `prototype` getter
    /// installed via `addProperty.call`).
    accessors: RefCell<HashMap<String, (Option<Value>, Option<Value>)>>,
    /// Object index of the clip where this function was defined
    /// (Ruffle `base_clip`); bare variable lookups resolve there
    /// first when the function runs.
    base_clip: RefCell<Option<usize>>,
    /// Snapshot of the defining frame's locals (Ruffle captures
    /// the scope chain at definition time, so nested functions
    /// can read enclosing parameters/locals).
    captured_locals: RefCell<HashMap<String, Value>>,
}

/// A script-created object: own properties, an optional prototype, and
/// accessor properties installed via `addProperty`.
#[derive(Debug, Default)]
pub struct Avm1Object {
    pub props: HashMap<String, Value>,
    /// First-insertion order of `props` keys (Flash enumeration order).
    pub order: Vec<String>,
    pub proto: Option<Value>,
    pub class: String,
    /// name -> (getter, setter) as stored by `addProperty`.
    pub accessors: HashMap<String, (Option<Value>, Option<Value>)>,
    /// Property names marked read-only via `ASSetPropFlags` (best effort).
    pub readonly: HashSet<String>,
    /// Property names marked non-enumerable via `ASSetPropFlags`.
    pub nonenum: HashSet<String>,
    /// Property names marked non-deletable via `ASSetPropFlags`.
    pub dontdel: HashSet<String>,
    /// Version-gated property names whose VERSION flag was cleared
    /// via `ASSetPropFlags(..., clear_flags & 128)`.
    pub version_ungated: HashSet<String>,
    /// Raw `ASSetPropFlags` version bits per property (Ruffle
    /// `VERSION_MASK` region); a property is hidden when the
    /// current SWF version's mask intersects these bits.
    pub version_flags: HashMap<String, u16>,
    /// Primitive wrapped by `Object(primitive)` / `String(x)` /
    /// `Number(x)` / `Boolean(x)` native wrappers.
    pub wrapped: Option<Value>,
    /// Upgrading a plain object via the `Array` constructor
    /// (`super()` on a subclass): numeric indices update `length`.
    pub is_array: bool,
}

/// A script-created array. Elements live in a sparse map so huge indices
/// (e.g. `a[2147483647]`) do not allocate; `length` tracks the Flash
/// length semantics separately from the stored elements.
#[derive(Debug, Default)]
pub struct Avm1Array {
    pub elems: HashMap<i64, Value>,
    pub props: HashMap<String, Value>,
    /// First-insertion order of `props` keys (Flash enumeration order).
    pub order: Vec<String>,
    /// First-insertion order of ALL own keys (indices and named props
    /// interleaved, as in Ruffle's single `PropertyMap`). Enumeration
    /// iterates this in reverse (most-recently-added first).
    pub key_order: Vec<String>,
    pub proto: Option<Value>,
    /// The constructor this array was created from (current `_global.Array`
    /// at creation time); exposed as the own `constructor` property.
    pub ctor: Value,
    pub length: i64,
    pub accessors: HashMap<String, (Option<Value>, Option<Value>)>,
    pub readonly: HashSet<String>,
    pub version_flags: HashMap<String, u16>,
    /// Property names marked non-enumerable via `ASSetPropFlags`.
    pub nonenum: HashSet<String>,
    /// Property names marked non-deletable via `ASSetPropFlags`.
    pub dontdel: HashSet<String>,
}

impl Default for Value {
    fn default() -> Self {
        Value::Undefined
    }
}

#[derive(Clone, Debug)]
pub enum Value {
    Undefined,
    Null,
    Bool(bool),
    Num(f64),
    Str(String),
    /// A display object in this AVM1 movie's DisplayList.
    Object(usize),
    Function(Rc<Avm1Function>),
    /// A script-created generic object.
    Generic(Rc<RefCell<Avm1Object>>),
    /// A script-created array.
    Array(Rc<RefCell<Avm1Array>>),
    /// A Date value, stored as epoch milliseconds. The `Rc`
    /// gives each construction a distinct identity, so two
    /// `new Date(1000)` values are not `===` (Ruffle objects).
    Date(Rc<f64>),
    /// A native/builtin function, identified by a stable id such as
    /// `"Array"`, `"Array.push"`, `"String.charAt"` or `"trace"`.
    Builtin(String),
}

impl Value {
    pub fn to_num(&self) -> f64 {
        match self {
            Value::Undefined | Value::Null => 0.0,
            Value::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            Value::Num(n) => *n,
            Value::Str(s) => parse_avm1_number(s, 6),
            _ => f64::NAN,
        }
    }
    pub fn to_int(&self) -> i32 {
        let n = self.to_num();
        if n.is_nan() {
            0
        } else if n > i32::MAX as f64 {
            i32::MAX
        } else if n < i32::MIN as f64 {
            i32::MIN
        } else {
            n as i32
        }
    }
    fn as_num(&self) -> &f64 {
        match self {
            Value::Num(n) => n,
            _ => &0.0,
        }
    }

    pub fn to_str(&self) -> String {
        match self {
            Value::Undefined => String::new(),
            Value::Null => "null".to_string(),
            Value::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            Value::Num(n) => format_avm1_number(*n, 6),
            Value::Str(s) => s.clone(),
            Value::Object(_) | Value::Generic(_) => "[object Object]".to_string(),
            Value::Array(a) => array_to_string(a),
            Value::Date(ms) => format!("{}", **ms as i64),
            Value::Function(_) => "function".to_string(),
            Value::Builtin(id) => format!("function {}() {{}}", builtin_display_name(id)),
        }
    }
    pub fn truthy(&self) -> bool {
        match self {
            Value::Undefined | Value::Null => false,
            Value::Bool(b) => *b,
            Value::Num(n) => *n != 0.0,
            Value::Str(s) => s.parse::<f64>().map(|v| v != 0.0).unwrap_or(false),
            Value::Object(_) | Value::Function(_) | Value::Generic(_) | Value::Array(_) | Value::Builtin(_) => true,
            Value::Date(_) => true,
        }
    }
    pub fn is_primitive(&self) -> bool {
        !matches!(
            self,
            Value::Object(_) | Value::Generic(_) | Value::Array(_) | Value::Date(_) | Value::Builtin(_) | Value::Function(_)
        )
    }
    /// Identity equality for objects/functions (Rc pointer identity).
    pub fn ptr_eq(&self, other: &Value) -> bool {
        match (self, other) {
            (Value::Generic(a), Value::Generic(b)) => Rc::ptr_eq(a, b),
            (Value::Array(a), Value::Array(b)) => Rc::ptr_eq(a, b),
            (Value::Function(a), Value::Function(b)) => Rc::ptr_eq(a, b),
            (Value::Object(a), Value::Object(b)) => a == b,
            (Value::Date(a), Value::Date(b)) => Rc::ptr_eq(a, b),
            (Value::Builtin(a), Value::Builtin(b)) => a == b,
            _ => false,
        }
    }
    pub fn as_str(&self) -> String {
        match self {
            Value::Str(s) => s.clone(),
            _ => self.to_str(),
        }
    }
}

/// Parse a string as a number following Flash's version-gated rules:
/// SWF >= 6 understands hex/octal prefixes (signed hex is a bug-compat
/// NaN), SWF >= 5 requires the whole trimmed string to parse, older
/// versions fall back to 0.0 on failure.
fn parse_avm1_number(s: &str, swf_version: u8) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return if swf_version >= 5 { f64::NAN } else { 0.0 };
    }
    if swf_version >= 6 {
        if let Some(radix) = guess_radix(t) {
            if radix != 10 {
                // Hex: skip exactly the first two bytes (`0x`/`0X`)
                // of the original string; a sign before `0x` then
                // leaves `x...` which fails to parse (Ruffle bug
                // compat). Octal parses the full string.
                let digits = if radix == 16 { &t[2..] } else { t };
                let (neg, digits) = match digits.strip_prefix('-') {
                    Some(d) => (true, d),
                    None => (false, digits.strip_prefix('+').unwrap_or(digits)),
                };
                if digits.is_empty() || !digits.chars().all(|c| c.is_digit(radix)) {
                    return f64::NAN;
                }
                let mut val: i32 = 0;
                for c in digits.chars() {
                    val = val.wrapping_mul(radix as i32).wrapping_add(c.to_digit(radix).unwrap() as i32);
                }
                if neg { val = val.wrapping_neg(); }
                return val as f64;
            }
        }
    }
    let strict = swf_version >= 5;
    match parse_float_strict(t) {
        Some(v) => v,
        None => {
            if strict {
                f64::NAN
            } else {
                0.0
            }
        }
    }
}

fn guess_radix(s: &str) -> Option<u32> {
    // Ruffle: strip an optional sign, then `0x`/`0X` means hex
    // (no digit validation here) and a leading `0` followed by
    // only octal digits means octal.
    let t = s.strip_prefix(|c| c == '+' || c == '-').unwrap_or(s);
    if let Some(rest) = t.strip_prefix('0') {
        if rest.starts_with('x') || rest.starts_with('X') {
            return Some(16);
        }
        if rest.chars().all(|c| ('0'..='7').contains(&c)) {
            return Some(8);
        }
    }
    None
}

fn parse_float_strict(t: &str) -> Option<f64> {
    // Ruffle `parse_float_impl` accepts only digits, a decimal
    // point and an exponent; "Infinity"/"NaN" parse as NaN.
    // Rust's parser accepts a leading '+'; require at least one digit or
    // a decimal point followed by a digit, and reject trailing junk.
    let bytes = t.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut digits = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        i += 1;
        if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
            i += 1;
        }
        let mut exp_digits = 0usize;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            exp_digits += 1;
        }
        if exp_digits == 0 {
            return None;
        }
    }
    if i != bytes.len() {
        return None;
    }
    t.parse::<f64>().ok()
}

/// Format a number the way Flash's `toString` does (shortest round-trip
/// via Rust, integers without a decimal point, exponent form for very
/// large/small magnitudes).
fn format_avm1_number(n: f64, _swf_version: u8) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n.is_infinite() {
        return if n > 0.0 { "Infinity".to_string() } else { "-Infinity".to_string() };
    }
    if n == 0.0 {
        return "0".to_string();
    }
    if n.fract() == 0.0 && n.abs() < 1e21 {
        format!("{}", n as i64)
    } else if n.abs() >= 1e21 || (n.abs() < 1e-6 && n.abs() > 0.0) {
        let s = format!("{:e}", n);
        // Rust: "1.23e30" / "1e-7"; Flash keeps the exponent as-is.
        s
    } else {
        format!("{}", n)
    }
}

fn this_array_length(v: &Value) -> i64 {
    match v {
        Value::Array(a) => a.borrow().length.max(0),
        _ => 0,
    }
}

fn this_array_elem(v: &Value, idx: i64) -> Option<Value> {
    match v {
        Value::Array(a) => a.borrow().elems.get(&idx).cloned(),
        _ => None,
    }
}

fn array_to_string(a: &Rc<RefCell<Avm1Array>>) -> String {
    let a = a.borrow();
    let mut parts = Vec::new();
    for idx in 0..a.length.max(0) {
        match a.elems.get(&idx) {
            Some(Value::Undefined) => parts.push("undefined".to_string()),
            Some(v) => parts.push(v.to_str()),
            // Flash renders array holes as "undefined" in toString.
            None => parts.push("undefined".to_string()),
        }
    }
    parts.join(",")
}

fn builtin_display_name(id: &str) -> &str {
    id.rsplit('.').next().unwrap_or(id)
}

/// Parse a property name as a canonical array index (0 <= i < 2^31).
fn array_index_of(name: &str) -> Option<i64> {
    // Canonical decimal indices only (Ruffle
    // `parse_canonical_array_index`): digits, no sign, no leading
    // zeros. Non-canonical spellings such as "-0", "05", " 5" and
    // "+5" are stored as named properties, not elements.
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if name.len() > 1 && name.starts_with('0') {
        return None;
    }
    name.parse::<i64>().ok()
}

pub struct AvmState {
    pub globals: HashMap<String, Value>,
    pub thread_vars: HashMap<usize, HashMap<String, Value>>,
    /// AVM1 member properties attached to display objects, keyed by their
    /// stable DisplayList SObject index.
    pub object_props: HashMap<usize, HashMap<String, Value>>,
    /// `addProperty` accessors on display objects, keyed by object
    /// index: name -> (getter, setter).
    pub object_accessors: HashMap<usize, HashMap<String, (Option<Value>, Option<Value>)>>,
    /// `addProperty` accessors on native Builtin constructors,
    /// keyed by builtin id: name -> (getter, setter).
    pub builtin_accessors: HashMap<String, HashMap<String, (Option<Value>, Option<Value>)>>,
    /// Own script-assigned properties on Date values, keyed by the
    /// date's millisecond value (Dates are plain f64 values here).
    /// Own script-assigned properties per Date instance,
    /// keyed by the `Rc<f64>` identity of the `Value::Date`.
    pub date_props: HashMap<usize, HashMap<String, Value>>,
    /// Value thrown by a nested `call_avm1_function` call; the
    /// enclosing `Interp::run` loop picks it up and unwinds.
    pub pending_throw: Option<Value>,
    /// First XML attribute conversion error seen during AMF
    /// serialization; thrown by the caller after the whole
    /// value has been serialized.
    pub amf_deferred_error: Option<Value>,
    /// True while an AMF0 write is in progress.
    pub amf_serializing: bool,
    /// True while deserializing a LocalConnection payload: Date
    /// markers become Deferred placeholders, resolved after the
    /// callback runs.
    pub amf_defer_dates: bool,
    pub logs: Vec<String>,
    pub last_url: Option<String>,
    pub mouse: SPoint,
    pub mouse_down: bool,
    /// Total size in bytes of the loaded SWF (MovieClip.getBytesLoaded /
    /// getBytesTotal; offline movies are fully loaded).
    pub bytes_total: usize,
    call_depth: u32,
    /// SWF version used for version-gated coercion. The Player does not
    /// currently forward `swf.version` into AVM1; default 6 (see the
    /// hook note in the final report).
    pub swf_version: u8,
    /// Shared prototype objects per constructor name ("Array", ...).
    pub prototypes: HashMap<String, Rc<RefCell<Avm1Object>>>,
    /// Prototype objects for user functions, keyed by `Rc::as_ptr`.
    pub function_prototypes: HashMap<usize, Rc<RefCell<Avm1Object>>>,
    /// Script-assigned `.prototype` overrides, keyed by function pointer.
    pub function_prototype_overrides: HashMap<usize, Value>,
    /// Script-assigned `Ctor.prototype` for native Builtin
    /// constructors, keyed by builtin id.
    pub builtin_prototype_overrides: HashMap<String, Value>,
    /// The `_global` object (backed by `globals` for dotted access).
    pub global_object: Option<Rc<RefCell<Avm1Object>>>,
    /// Registered LocalConnection instances by computed key
    /// (`_name` lowercased, or `superdomain:name`).
    /// `Selection` broadcast listeners (AVM1 `Selection.addListener`):
    /// objects with `onSetFocus(old, new)` / `onKillFocus` handlers,
    /// notified on every focus change in registration order.
    pub selection_listeners: Vec<Value>,
    pub local_connections: HashMap<String, Value>,
    /// Connected LocalConnection instances: `Rc` pointer -> key.
    pub lc_keys: HashMap<usize, String>,
    /// Queued LocalConnection deliveries (delivered at the end
    /// of each top-level action block, like Ruffle's
    /// `update_connections`).
    pub lc_queue: Vec<QueuedLcMessage>,
    /// Live SharedObject instances by full name.
    pub shared_objects: HashMap<String, Value>,
    /// Serialized LSO bytes by full SharedObject name.
    pub shared_object_storage: HashMap<String, Vec<u8>>,
    /// SharedObject instance `Rc` pointer -> full name.
    pub so_names: HashMap<usize, String>,
    /// `childNodes` array `Rc` pointer -> (array, owning XML/XMLNode).
    /// Ruffle caches childNodes arrays and refreshes them when the
    /// tree mutates, so previously-returned arrays track changes.
    pub xml_child_arrays: HashMap<usize, (Rc<RefCell<Avm1Array>>, Value)>,
    /// `Object.registerClass` registrations: constructor `Rc`
    /// pointer -> class name (AMF0 TypedObject naming).
    pub class_registrations: HashMap<usize, String>,
    /// Registered constructors by `Rc` pointer, for TypedObject
    /// deserialization.
    pub registered_ctors: HashMap<usize, Value>,
    /// ScriptLimits `max_recursion` (0 = unset; Ruffle default 255).
    pub max_recursion: u32,
    /// Per-property accessor invocation depth (Ruffle
    /// `PROPERTY_RECURSION_LIMIT` = 65).
    pub prop_recursion: HashMap<String, u32>,
    /// Set by `call_avm1_function` when the recursion limit is hit;
    /// consumed by the run loop to abort with an uncatchable error
    /// (Ruffle propagates FunctionRecursionLimit past Try/catch).
    pub recursion_error: bool,
}

/// A queued LocalConnection delivery: either a method call on
/// the target connection or an `onStatus` failure on the sender.
pub struct QueuedLcMessage {
    pub target: Value,
    pub method: String,
    pub args: Vec<Value>,
    /// Serialized AMF0 payload for non-status messages;
    /// deserialized at delivery time (Ruffle `update_connections`),
    /// not at `send` time.
    pub bytes: Vec<u8>,
    pub is_status: bool,
}

thread_local! {
    /// SharedObject `.sol` seeds registered by the test harness
    /// (from a test.toml `[shared_objects]` section) before
    /// `Player::load_with_base` creates the `AvmState`; drained
    /// into `shared_object_storage` by `AvmState::new()`.
    static PENDING_SO_SEEDS: std::cell::RefCell<Vec<(String, Vec<u8>)>> =
        std::cell::RefCell::new(Vec::new());
}

/// Register a pre-loaded SharedObject file for the next
/// `AvmState::new()` on this thread (harness `.sol` seeding).
pub fn seed_shared_object(name: &str, bytes: Vec<u8>) {
    PENDING_SO_SEEDS.with(|seeds| seeds.borrow_mut().push((name.to_string(), bytes)));
}

impl AvmState {
    pub fn new() -> Self {
        let mut state = Self {
            selection_listeners: Vec::new(),
            globals: HashMap::new(),
            thread_vars: HashMap::new(),
            object_props: HashMap::new(),
            object_accessors: HashMap::new(),
            builtin_accessors: HashMap::new(),
            date_props: HashMap::new(),
            pending_throw: None,
            amf_deferred_error: None,
            amf_serializing: false,
            amf_defer_dates: false,
            logs: Vec::new(),
            last_url: None,
            mouse: SPoint::default(),
            mouse_down: false,
            bytes_total: 0,
            call_depth: 0,
            xml_child_arrays: HashMap::new(),
            swf_version: 8,
            prototypes: HashMap::new(),
            function_prototypes: HashMap::new(),
            function_prototype_overrides: HashMap::new(),
            builtin_prototype_overrides: HashMap::new(),
            global_object: None,
            local_connections: HashMap::new(),
            lc_keys: HashMap::new(),
            lc_queue: Vec::new(),
            shared_objects: HashMap::new(),
            shared_object_storage: PENDING_SO_SEEDS.with(|seeds| {
                std::mem::take(&mut *seeds.borrow_mut())
                    .into_iter()
                    .collect()
            }),
            so_names: HashMap::new(),
            class_registrations: HashMap::new(),
            registered_ctors: HashMap::new(),
            max_recursion: 0,
            prop_recursion: HashMap::new(),
            recursion_error: false,
        };
        state.seed_globals();
        state
    }

    fn seed_globals(&mut self) {
        // The global scope object has no prototype (Ruffle
        // `new_without_proto`): `valueOf`/`toString` lookups on
        // `_global` yield Undefined, so Add2 on `_global`
        // coerces to "undefined" while `this === _global`
        // still holds by identity.
        self.global_object = Some(Rc::new(RefCell::new(Avm1Object {
            proto: None,
            class: "Global".to_string(),
            ..Default::default()
        })));
        // `flash.geom` library (Ruffle ships Matrix.as / Point.as).
        let geom = make_generic(self, "Object");
        {
            let mut o = geom.borrow_mut();
            o.props.insert("Matrix".to_string(), Value::Builtin("flash.geom.Matrix".to_string()));
            o.props.insert("Point".to_string(), Value::Builtin("flash.geom.Point".to_string()));
            o.order.push("Matrix".to_string());
            o.order.push("Point".to_string());
        }
        let external = make_generic(self, "Object");
        {
            let mut o = external.borrow_mut();
            o.props.insert("ExternalInterface".to_string(), Value::Builtin("flash.external.ExternalInterface".to_string()));
            o.order.push("ExternalInterface".to_string());
        }
        let filters = make_generic(self, "Object");
        {
            let mut o = filters.borrow_mut();
            o.props.insert("BlurFilter".to_string(), Value::Builtin("flash.filters.BlurFilter".to_string()));
            o.order.push("BlurFilter".to_string());
        }
        let flash = make_generic(self, "Object");
        {
            let mut o = flash.borrow_mut();
            o.props.insert("geom".to_string(), Value::Generic(geom));
            o.props.insert("external".to_string(), Value::Generic(external));
            o.props.insert("filters".to_string(), Value::Generic(filters));
            o.order.push("geom".to_string());
            o.order.push("external".to_string());
            o.order.push("filters".to_string());
        }
        {
            let proto = self.proto_for("flash.external.ExternalInterface");
            let mut o = proto.borrow_mut();
            o.props.insert("_jsQuoteString".to_string(), Value::Builtin("flash.external.ExternalInterface._jsQuoteString".to_string()));
            o.props.insert("jsQuoteString".to_string(), Value::Builtin("flash.external.ExternalInterface.jsQuoteString".to_string()));
            o.props.insert("call".to_string(), Value::Builtin("flash.external.ExternalInterface.call".to_string()));
            o.props.insert("available".to_string(), Value::Bool(true));
            for m in ["_escapeXML", "_unescapeXML", "_toXML", "_arrayToXML", "_argumentsToXML", "_objectToXML", "_objectToAS", "_arrayToAS", "_callIn", "_argumentsToAS", "_toAS", "_arrayToJS", "_objectToJS", "_toJS", "_evalJS", "_callOut", "_initJS", "_useSetReturnValueHack", "_objectID", "_addCallback", "addCallback", "call"] {
                o.props.insert(m.to_string(), Value::Builtin(format!("flash.external.ExternalInterface.{m}")));
            }
        }
        for (proto_name, methods) in [
            ("XML", ["createElement", "createTextNode", "toString", "load", "send", "sendAndLoad", "getBytesLoaded", "getBytesTotal", "parseXML", "appendChild", "insertBefore", "removeChild", "replaceChild", "cloneNode", "setAttribute", "getAttribute", "removeAttribute", "hasChildNodes", "hasAttributes", "getNamespaceForPrefix", "getPrefixForNamespace", "namespaceURI"].as_slice()),
            ("XMLNode", ["appendChild", "insertBefore", "removeChild", "replaceChild", "cloneNode", "removeNode", "setAttribute", "getAttribute", "removeAttribute", "hasChildNodes", "hasAttributes", "toString", "getNamespaceForPrefix", "getPrefixForNamespace", "namespaceURI"].as_slice()),
        ] {
            let proto = self.proto_for(proto_name);
            let mut o = proto.borrow_mut();
            for meth in methods {
                o.props.insert(meth.to_string(), Value::Builtin(format!("{proto_name}.{meth}")));
            }
        }
        for (proto_name, methods) in [
            ("flash.geom.Matrix", ["concat", "invert", "createBox", "createGradientBox", "clone", "identity", "rotate", "translate", "scale", "deltaTransformPoint", "transformPoint", "toString"].as_slice()),
            ("flash.geom.Point", ["add", "subtract", "equals", "clone", "toString"].as_slice()),
            ("flash.filters.BlurFilter", ["clone", "toString"].as_slice()),
        ] {
            let proto = self.proto_for(proto_name);
            let mut o = proto.borrow_mut();
            for meth in methods {
                o.props.insert(meth.to_string(), Value::Builtin(format!("{proto_name}.{meth}")));
            }
        }
        let g = &mut self.globals;
        for name in [
            "Array", "String", "Number", "Boolean", "Object", "Function", "Date",
            "Math", "Error", "EvalError", "RangeError", "ReferenceError", "SyntaxError",
            "TypeError", "URIError",
        ] {
            g.insert(name.to_string(), Value::Builtin(name.to_string()));
        }
        for name in ["trace", "parseInt", "parseFloat", "isNaN", "isFinite", "eval", "escape", "unescape", "ASSetPropFlags", "getProperty", "setProperty", "addProperty", "removeProperty", "hasOwnProperty", "fscommand", "loadMovie", "loadMovieNum", "unloadMovie", "unloadMovieNum", "XML", "XMLNode", "XMLSocket", "LocalConnection", "Sound", "SharedObject", "System", "Key", "Mouse", "Stage", "Selection", "TextField", "TextFormat", "Color", "MovieClip", "Button", "Sprite", "Video", "NetStream", "NetConnection", "LoadVars", "System", "length", "mblength", "ord", "chr"] {
            g.entry(name.to_string()).or_insert_with(|| Value::Builtin(name.to_string()));
        }
        g.insert("NaN".to_string(), Value::Num(f64::NAN));
        g.insert("Infinity".to_string(), Value::Num(f64::INFINITY));
        g.insert("undefined".to_string(), Value::Undefined);
        g.insert("null".to_string(), Value::Null);
        g.insert("flash".to_string(), Value::Generic(flash));
    }

    /// Get (creating on first use) the shared prototype object for a
    /// constructor name such as `"Array"` or `"Object"`.
    pub fn proto_for(&mut self, name: &str) -> Rc<RefCell<Avm1Object>> {
        if let Some(p) = self.prototypes.get(name) {
            return Rc::clone(p);
        }
        let proto = Rc::new(RefCell::new(Avm1Object {
            class: format!("{} prototype", name),
            ..Default::default()
        }));
        self.prototypes.insert(name.to_string(), Rc::clone(&proto));
        proto
    }
}

/// Create a generic object with the named prototype.
fn make_generic(state: &mut AvmState, proto_name: &str) -> Rc<RefCell<Avm1Object>> {
    let proto = Value::Generic(state.proto_for(proto_name));
    Rc::new(RefCell::new(Avm1Object {
        proto: Some(proto),
        class: proto_name.to_string(),
        ..Default::default()
    }))
}

impl AvmState {
    fn function_proto_state(&mut self, function: &Rc<Avm1Function>) -> Rc<RefCell<Avm1Object>> {
        let key = Rc::as_ptr(function) as usize;
        if let Some(p) = self.function_prototypes.get(&key) {
            return Rc::clone(p);
        }
        let proto = Rc::new(RefCell::new(Avm1Object {
            class: "Function prototype".to_string(),
            ..Default::default()
        }));
        self.function_prototypes.insert(key, Rc::clone(&proto));
        proto
    }
}

fn make_array(state: &mut AvmState) -> Rc<RefCell<Avm1Array>> {
    // ArrayBuilder semantics (plain `Array()`, InitArray, builtins):
    // resolve the *current* global `Array` binding and set both
    // own `__proto__` and own `constructor` from it.
    make_array_for(state, state.globals.get("Array").cloned(), true)
}

fn make_array_for(state: &mut AvmState, ctor: Option<Value>, own_ctor: bool) -> Rc<RefCell<Avm1Array>> {
    let (proto, ctor) = match ctor {
        Some(Value::Function(f)) => {
            // Use the function's current `prototype` property (it may
            // have been reassigned by script), else its stored proto.
            let proto = match state.function_prototype_overrides.get(&(Rc::as_ptr(&f) as usize)) {
                Some(p) if matches!(p, Value::Generic(_) | Value::Array(_)) => Some(p.clone()),
                _ => Some(Value::Generic(state.function_proto_state(&f))),
            };
            (proto, if own_ctor { Value::Function(f) } else { Value::Undefined })
        }
        Some(Value::Builtin(id)) if id == "Array" => (
            // `new Array()` inherits `constructor` from
            // `Array.prototype`; plain `Array()` sets it as own.
            Some(Value::Generic(state.proto_for("Array"))),
            if own_ctor { Value::Builtin("Array".to_string()) } else { Value::Undefined },
        ),
        Some(other) => {
            // A non-function global `Array` (e.g. `{prototype: 5}`):
            // the builder reads its `prototype` property.
            let proto = raw_get_prop(state, &other, "prototype");
            (if matches!(proto, Value::Undefined) { None } else { Some(proto) }, if own_ctor { other } else { Value::Undefined })
        }
        _ => (None, Value::Undefined),
    };
    Rc::new(RefCell::new(Avm1Array {
        proto,
        ctor,
        ..Default::default()
    }))
}

const ROOT_THREAD: usize = 0; // resolved dynamically via thread id == 1

struct Interp<'a> {
    display: &'a mut DisplayList,
    state: &'a mut AvmState,
    tid: usize,
    code: &'a [u8],
    pc: usize,
    stack: Vec<Value>,
    constants: Vec<String>,
    regs: Vec<Value>,
    target_stack: Vec<Option<String>>,
    /// `with (...) { }` scope objects, innermost last.
    with_scope: Vec<Value>,
    /// Function-local variables (params, `var`, DefineLocal) when
    /// `in_function` is set; empty at top level.
    locals: HashMap<String, Value>,
    this_value: Value,
    callee: Value,
    in_function: bool,
    /// Defining clip of the function being run (see
    /// `Avm1Function::base_clip`).
    base_clip: Option<usize>,
    /// Set when the running function was invoked via CallMethod
    /// (receiver enters the bare-variable scope chain).
    method_call: bool,
    /// Prototype depth of the next CallMethod lookup (Ruffle
    /// `call_method` passes `depth.max(1)`); consumed by
    /// `call_value`.
    next_call_depth: u8,
    /// Set by `construct_value_is_new` before `call_value` so
    /// PRELOAD_THIS frames can tell `new` apart from plain calls.
    next_is_new: bool,
    /// Set by Throw; unwinds the current run loop (Try catches it).
    thrown: Option<Value>,
    /// Recursion-limit errors bypass Try/catch (Ruffle).
    thrown_uncatchable: bool,
    rng_state: u64,
    frames: Vec<()>,
    frame_time: f64,
    guard: u32,
    return_value: Option<Value>,
}

fn root_thread_id(display: &DisplayList) -> Option<usize> {
    display.threads.iter().position(|t| match t {
        Some(t) => t.alive && t.id == 1,
        None => false,
    })
}

/// Parent display-object index for the thread's root object, if any.
fn parent_object(display: &DisplayList, tid: usize) -> Option<usize> {
    let root_obj = display.threads.get(tid).and_then(|t| t.as_ref())?.root_object?;
    let parent = display.objects.get(root_obj)?.parent?;
    // The base clip for root-timeline calls is the root clip itself,
    // which has no `_parent` (Ruffle `avm1_parent`): its only
    // "parent" in the display list is the stage container, which
    // itself has no parent.
    if parent == root_obj || display.objects.get(parent).and_then(|o| o.parent).is_none() {
        None
    } else {
        Some(parent)
    }
}

fn find_object_by_path(display: &DisplayList, path: &str) -> Option<usize> {
    let rtid = root_thread_id(display)?;
    let root_obj = display.threads[rtid].as_ref()?.root_object?;
    let path = path.trim();
    if path.is_empty() || path == "/" || path == "_root" || path == "_level0" {
        return Some(root_obj);
    }
    let p = path.trim_start_matches('/');
    let mut cur = root_obj;
    for seg in p.split('/') {
        if seg.is_empty() || seg == "_root" || seg == "_level0" {
            continue;
        }
        if seg == ".." || seg == "_parent" {
            if let Some(pi) = display.objects[cur].parent {
                if pi != display.root {
                    cur = pi;
                }
            }
            continue;
        }
        // Search direct children first, then thread roots below (recursive)
        let found = find_child_named(display, cur, seg);
        match found {
            Some(n) => cur = n,
            None => return None,
        }
    }
    Some(cur)
}

fn find_child_named(display: &DisplayList, parent: usize, name: &str) -> Option<usize> {
    // Breadth-first over the object tree (sprites contain their timeline items)
    let mut queue = vec![parent];
    let mut guard = 0;
    while let Some(idx) = queue.pop() {
        guard += 1;
        if guard > 100_000 {
            break;
        }
        let mut child = display.objects[idx].bottom_child;
        while let Some(ci) = child {
            if !display.objects[ci].alive {
                child = display.objects[ci].above;
                continue;
            }
            if display.objects[ci].name.as_deref() == Some(name) {
                return Some(ci);
            }
            queue.push(ci);
            child = display.objects[ci].above;
        }
    }
    None
}

fn resolve_target_obj(display: &DisplayList, current_tid: usize, target: Option<&str>) -> Option<usize> {
    match target {
        // No explicit target: the current clip, i.e. the
        // executing thread's root object (not the root thread's
        // when running inside a sprite timeline).
        None | Some("") | Some("/") => {
            display.threads.get(current_tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object)
        }
        Some(t) => {
            if t == "_parent" {
                let cur_root = display.threads.get(current_tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object)?;
                let parent = display.objects[cur_root].parent?;
                if parent == display.root {
                    return Some(cur_root);
                }
                return Some(parent);
            }
            find_object_by_path(display, t)
        }
    }
}

fn thread_for_target(display: &DisplayList, current_tid: usize, target: Option<&str>) -> Option<usize> {
    match target {
        None | Some("") | Some("/") | Some("_root") | Some("_level0") => root_thread_id(display),
        Some(t) => {
            if t == "_parent" {
                let cur_root = display.threads.get(current_tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object)?;
                let parent_obj = display.objects[cur_root].parent?;
                if parent_obj == display.root {
                    return root_thread_id(display);
                }
                if let Some(pid) = display.objects[parent_obj].thread {
                    return Some(pid);
                }
                // parent is a timeline item inside the parent sprite; find owning sprite thread
                let mut cur = parent_obj;
                let mut guard = 0;
                while let Some(p) = display.objects[cur].parent {
                    if let Some(tid) = display.objects[p].thread {
                        return Some(tid);
                    }
                    if p == display.root {
                        break;
                    }
                    cur = p;
                    guard += 1;
                    if guard > 1000 {
                        break;
                    }
                }
                return root_thread_id(display);
            }
            let obj = find_object_by_path(display, t)?;
            // root object belongs to root thread
            if Some(obj) == display.threads.get(root_thread_id(display)?).and_then(|t| t.as_ref()).and_then(|t| t.root_object) {
                return root_thread_id(display);
            }
            if let Some(tid) = display.objects[obj].thread {
                return Some(tid);
            }
            // variable on a shape inside a sprite -> owning thread
            let mut cur = obj;
            let mut guard = 0;
            while let Some(p) = display.objects[cur].parent {
                if let Some(tid) = display.objects[p].thread {
                    return Some(tid);
                }
                if p == display.root {
                    break;
                }
                cur = p;
                guard += 1;
                if guard > 1000 {
                    break;
                }
            }
            root_thread_id(display)
        }
    }
}

fn scroll_suffix(name: &str) -> Option<(&str, bool)> {
    // Returns (edit-text variable name, is_maxscroll); mirrors the C++
    // `.scroll` / `.maxscroll` interception in GetVariable/SetVariable.
    if let Some(b) = name.strip_suffix(".maxscroll") {
        Some((b, true))
    } else if let Some(b) = name.strip_suffix(".scroll") {
        Some((b, false))
    } else {
        None
    }
}

fn get_var_in(display: &DisplayList, state: &AvmState, tid: usize, vname: &str) -> Value {
    if let Some((base, is_max)) = scroll_suffix(vname) {
        return match display.edit_scroll_get(tid, base, is_max) {
            Some(v) => Value::Num(v as f64),
            None => Value::Undefined,
        };
    }
    if let Some(v) = state.thread_vars.get(&tid).and_then(|m| m.get(vname)).cloned() {
        return v;
    }
    // Timeline variables are also properties of the thread's root clip
    // (e.g. written via SetMember on the `_root` preload register).
    if let Some(root_obj) = display.threads.get(tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object) {
        let v = object_member(state, root_obj, vname);
        if !matches!(v, Value::Undefined) {
            return v;
        }
    }
    Value::Undefined
}

fn set_var_in(display: &mut DisplayList, state: &mut AvmState, tid: usize, vname: &str, value: Value) {
    if let Some((base, is_max)) = scroll_suffix(vname) {
        if !is_max {
            let v = value.to_int();
            display.edit_scroll_set(tid, base, v);
        }
        return;
    }
    let sval = value.to_str();
    if let Some(root_obj) = display.threads.get(tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object) {
        set_object_member(state, root_obj, vname, value.clone());
    }
    state.thread_vars.entry(tid).or_insert_with(HashMap::new).insert(vname.to_string(), value);
    display.update_edit_vars(tid, vname, &sval);
}

fn object_member(state: &AvmState, object: usize, name: &str) -> Value {
    state
        .object_props
        .get(&object)
        .and_then(|props| props.get(name))
        .cloned()
        .unwrap_or(Value::Undefined)
}

fn set_object_member(state: &mut AvmState, object: usize, name: &str, value: Value) {
    state
        .object_props
        .entry(object)
        .or_default()
        .insert(name.to_string(), value);
}

/// Best-effort path (e.g. "/clip") for a display object, walking the
/// parent chain. The root object reports "/".
fn object_path(display: &DisplayList, mut idx: usize) -> String {
    if idx == display.root {
        return "_level0".to_string();
    }
    let mut segments = Vec::new();
    let mut guard = 0;
    while idx != display.root {
        if guard > 1000 {
            break;
        }
        guard += 1;
        let Some(name) = display.objects.get(idx).and_then(|o| o.name.clone()) else {
            break;
        };
        if !name.is_empty() {
            segments.push(name);
        }
        match display.objects.get(idx).and_then(|o| o.parent) {
            Some(parent) => idx = parent,
            None => break,
        }
    }
    segments.reverse();
    if segments.is_empty() {
        return "_level0".to_string();
    }
    format!("_level0.{}", segments.join("."))
}

fn value_object(display: &DisplayList, value: &Value) -> Option<usize> {
    match value {
        Value::Object(object) => Some(*object),
        Value::Str(path) => find_object_by_path(display, path),
        _ => None,
    }
}

/// Resolve `object.member` (including nested members) without confusing a
/// display object's name with an ordinary thread-local variable.
fn get_object_path(display: &DisplayList, state: &AvmState, path: &str) -> Option<Value> {
    let mut parts = path.split('.');
    let base = parts.next()?;
    let mut current = Value::Object(find_object_by_path(display, base)?);
    for part in parts {
        let Value::Object(object) = current else {
            return Some(current);
        };
        // Display children (placed by name) take precedence over
        // script-assigned properties of the same name.
        if let Some(child) = find_child_named(display, object, part) {
            current = Value::Object(child);
            continue;
        }
        current = object_member(state, object, part);
    }
    Some(current)
}

fn set_object_path(
    display: &DisplayList,
    state: &mut AvmState,
    path: &str,
    value: Value,
) -> bool {
    let parts: Vec<&str> = path.split('.').collect();
    if parts.len() < 2 {
        return false;
    }
    let Some(mut object) = find_object_by_path(display, parts[0]) else {
        return false;
    };
    for part in &parts[1..parts.len() - 1] {
        let Value::Object(next) = object_member(state, object, part) else {
            return false;
        };
        object = next;
    }
    set_object_member(state, object, parts[parts.len() - 1], value);
    true
}

pub fn get_var(display: &DisplayList, state: &AvmState, tid: usize, name: &str) -> Value {
    let name = name.trim();
    if name.is_empty() {
        return Value::Undefined;
    }
    // Path form: target:var
    if let Some(pos) = name.rfind(':') {
        let (tpath, vname) = name.split_at(pos);
        let vname = &vname[1..];
        if tpath == "_global" {
            return state.globals.get(vname).cloned().unwrap_or(Value::Undefined);
        }
        let target = if tpath.is_empty() || tpath == "/" || tpath == "_root" || tpath == "_level0" {
            None
        } else {
            Some(tpath)
        };
        if let Some(ttid) = thread_for_target(display, tid, target) {
            return get_var_in(display, state, ttid, vname);
        }
        return Value::Undefined;
    }
    if let Some(rest) = name.strip_prefix("_global.") {
        return state.globals.get(rest).cloned().unwrap_or(Value::Undefined);
    }
    if let Some(rest) = name.strip_prefix("_root.") {
        if let Some(rtid) = root_thread_id(display) {
            let v = get_var_in(display, state, rtid, rest);
            if !matches!(v, Value::Undefined) {
                return v;
            }
        }
        return get_object_path(display, state, name).unwrap_or(Value::Undefined);
    }
    if name == "_global" {
        let variable = get_var_in(display, state, tid, name);
        if !matches!(variable, Value::Undefined) {
            return variable;
        }
        return state
            .global_object
            .as_ref()
            .map(|o| Value::Generic(Rc::clone(o)))
            .unwrap_or(Value::Undefined);
    }
    if name == "_root" || name == "_level0" {
        // A script-assigned `_root` variable shadows the root clip
        // (Ruffle resolves `_root` through the scope chain first).
        let variable = get_var_in(display, state, tid, name);
        if !matches!(variable, Value::Undefined) {
            return variable;
        }
        return find_object_by_path(display, name).map(Value::Object).unwrap_or(Value::Undefined);
    }
    let variable = get_var_in(display, state, tid, name);
    if !matches!(variable, Value::Undefined) {
        return variable;
    }
    // Bare global names (trace, Array, NaN, Infinity, undefined, ...)
    // live in state.globals.
    if let Some(global) = state.globals.get(name) {
        return global.clone();
    }
    if name.contains('.') {
        if let Some(value) = get_object_path(display, state, name) {
            return value;
        }
    }
    if let Some(object) = find_object_by_path(display, name) {
        return Value::Object(object);
    }
    Value::Undefined
}

pub fn set_var(display: &mut DisplayList, state: &mut AvmState, tid: usize, name: &str, value: Value) {
    let name = name.trim();
    if name.is_empty() {
        return;
    }
    if let Some(pos) = name.rfind(':') {
        let (tpath, vname) = name.split_at(pos);
        let vname = &vname[1..];
        if tpath == "_global" {
            state.globals.insert(vname.to_string(), value);
            return;
        }
        let target = if tpath.is_empty() || tpath == "/" || tpath == "_root" || tpath == "_level0" {
            None
        } else {
            Some(tpath)
        };
        if let Some(ttid) = thread_for_target(display, tid, target) {
            set_var_in(display, state, ttid, vname, value);
        }
        return;
    }
    if let Some(rest) = name.strip_prefix("_global.") {
        state.globals.insert(rest.to_string(), value);
        return;
    }
    if let Some(rest) = name.strip_prefix("_root.") {
        if let Some(rtid) = root_thread_id(display) {
            set_var_in(display, state, rtid, rest, value);
        }
        return;
    }
    if name.contains('.') && set_object_path(display, state, name, value.clone()) {
        return;
    }
    set_var_in(display, state, tid, name, value);
}

/// Resolve the C++ Flash 4 `<variable>_changed` frame handler for a focused
/// EditText and return its `DoAction` blocks without moving the timeline.
pub fn changed_handler_actions(
    display: &DisplayList,
    tid: usize,
    var_name: &str,
) -> Vec<(usize, std::rc::Rc<Vec<u8>>)> {
    let handler = format!("{}_changed", var_name);
    let (ttid, fname) = match handler.find(':') {
        Some(i) => {
            let tpath = &handler[..i];
            let fname = &handler[i + 1..];
            match thread_for_target(display, tid, Some(tpath)) {
                Some(t) => (t, fname),
                None => return Vec::new(),
            }
        }
        None => (tid, handler.as_str()),
    };
    let frame = if let Ok(n) = fname.trim().parse::<i32>() {
        n - 1
    } else {
        find_frame_label(display, ttid, fname).unwrap_or(-1)
    };
    if frame < 0 {
        return Vec::new();
    }
    let Some(tags) = display.threads.get(ttid).and_then(|t| t.as_ref()).map(|t| t.tags.clone()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let mut cur = 0i32;
    for tag in tags.iter() {
        match tag {
            crate::swf::Tag::DoAction(code) => {
                if cur == frame {
                    out.push((ttid, code.clone()));
                }
            }
            crate::swf::Tag::ShowFrame => {
                if cur >= frame {
                    break;
                }
                cur += 1;
            }
            _ => {}
        }
    }
    out
}

pub(crate) fn find_frame_label(display: &DisplayList, tid: usize, label: &str) -> Option<i32> {
    let tags = display.threads.get(tid)?.as_ref()?.tags.clone();
    let mut frame = 0i32;
    for tag in tags.iter() {
        match tag {
            crate::swf::Tag::FrameLabel(l) => {
                if l == label {
                    return Some(frame);
                }
            }
            crate::swf::Tag::ShowFrame => frame += 1,
            _ => {}
        }
    }
    None
}

fn goto_frame(display: &mut DisplayList, tid: usize, frame: i32, play: Option<bool>) {
    if !display.thread_alive(tid) {
        return;
    }
    let target = frame.max(0);
    display.draw_frame(tid, target, true);
    if let Some(p) = play {
        if let Some(t) = display.threads[tid].as_mut() {
            t.playing = p;
        }
    }
}

static LOWERCASE_TABLE_RUNS: &[(u16, u16, i32)] = &[
    (65, 90, 32), (192, 214, 32), (216, 222, 32), (256, 256, 1), (258, 258, 1), (260, 260, 1), (262, 262, 1), (264, 264, 1), (266, 266, 1), (268, 268, 1), (270, 270, 1), (272, 272, 1), (274, 274, 1), (276, 276, 1), (278, 278, 1), (280, 280, 1), (282, 282, 1), (284, 284, 1), (286, 286, 1), (288, 288, 1), (290, 290, 1), (292, 292, 1), (294, 294, 1), (296, 296, 1), (298, 298, 1), (300, 300, 1), (302, 302, 1), (304, 304, -199), (306, 306, 1), (308, 308, 1), (310, 310, 1), (313, 313, 1), (315, 315, 1), (317, 317, 1), (319, 319, 1), (321, 321, 1), (323, 323, 1), (325, 325, 1), (327, 327, 1), (330, 330, 1), (332, 332, 1), (334, 334, 1), (336, 336, 1), (338, 338, 1), (340, 340, 1), (342, 342, 1), (344, 344, 1), (346, 346, 1), (348, 348, 1), (350, 350, 1), (352, 352, 1), (354, 354, 1), (356, 356, 1), (358, 358, 1), (360, 360, 1), (362, 362, 1), (364, 364, 1), (366, 366, 1), (368, 368, 1), (370, 370, 1), (372, 372, 1), (374, 374, 1), (376, 376, -121), (377, 377, 1), (379, 379, 1), (381, 381, 1), (385, 385, 210), (386, 386, 1), (388, 388, 1), (390, 390, 206), (391, 391, 1), (393, 394, 205), (395, 395, 1), (398, 398, 79), (399, 399, 202), (400, 400, 203), (401, 401, 1), (403, 403, 205), (404, 404, 207), (406, 406, 211), (407, 407, 209), (408, 408, 1), (412, 412, 211), (413, 413, 213), (415, 415, 214), (416, 416, 1), (418, 418, 1), (420, 420, 1), (422, 422, 218), (423, 423, 1), (425, 425, 218), (428, 428, 1), (430, 430, 218), (431, 431, 1), (433, 434, 217), (435, 435, 1), (437, 437, 1), (439, 439, 219), (440, 440, 1), (444, 444, 1), (452, 452, 2), (453, 453, 1), (455, 455, 2), (456, 456, 1), (458, 458, 2), (459, 459, 1), (461, 461, 1), (463, 463, 1), (465, 465, 1), (467, 467, 1), (469, 469, 1), (471, 471, 1), (473, 473, 1), (475, 475, 1), (478, 478, 1), (480, 480, 1), (482, 482, 1), (484, 484, 1), (486, 486, 1), (488, 488, 1), (490, 490, 1), (492, 492, 1), (494, 494, 1), (497, 497, 2), (498, 498, 1), (500, 500, 1), (502, 502, -97), (503, 503, -56), (504, 504, 1), (506, 506, 1), (508, 508, 1), (510, 510, 1), (512, 512, 1), (514, 514, 1), (516, 516, 1), (518, 518, 1), (520, 520, 1), (522, 522, 1), (524, 524, 1), (526, 526, 1), (528, 528, 1), (530, 530, 1), (532, 532, 1), (534, 534, 1), (536, 536, 1), (538, 538, 1), (540, 540, 1), (542, 542, 1), (546, 546, 1), (548, 548, 1), (550, 550, 1), (552, 552, 1), (554, 554, 1), (556, 556, 1), (558, 558, 1), (560, 560, 1), (562, 562, 1), (902, 902, 38), (904, 906, 37), (908, 908, 64), (910, 911, 63), (913, 939, 32), (984, 984, 1), (986, 986, 1), (988, 988, 1), (990, 990, 1), (992, 992, 1), (994, 994, 1), (996, 996, 1), (998, 998, 1), (1000, 1000, 1), (1002, 1002, 1), (1004, 1004, 1), (1006, 1006, 1), (1012, 1012, -60), (1024, 1039, 80), (1040, 1071, 32), (1120, 1120, 1), (1122, 1122, 1), (1124, 1124, 1), (1126, 1126, 1), (1128, 1128, 1), (1130, 1130, 1), (1132, 1132, 1), (1134, 1134, 1), (1136, 1136, 1), (1138, 1138, 1), (1140, 1140, 1), (1142, 1142, 1), (1144, 1144, 1), (1146, 1146, 1), (1148, 1148, 1), (1150, 1150, 1), (1152, 1152, 1), (1162, 1162, 1), (1164, 1164, 1), (1166, 1166, 1), (1168, 1168, 1), (1170, 1170, 1), (1172, 1172, 1), (1174, 1174, 1), (1176, 1176, 1), (1178, 1178, 1), (1180, 1180, 1), (1182, 1182, 1), (1184, 1184, 1), (1186, 1186, 1), (1188, 1188, 1), (1190, 1190, 1), (1192, 1192, 1), (1194, 1194, 1), (1196, 1196, 1), (1198, 1198, 1), (1200, 1200, 1), (1202, 1202, 1), (1204, 1204, 1), (1206, 1206, 1), (1208, 1208, 1), (1210, 1210, 1), (1212, 1212, 1), (1214, 1214, 1), (1217, 1217, 1), (1219, 1219, 1), (1223, 1223, 1), (1227, 1227, 1), (1232, 1232, 1), (1234, 1234, 1), (1236, 1236, 1), (1238, 1238, 1), (1240, 1240, 1), (1242, 1242, 1), (1244, 1244, 1), (1246, 1246, 1), (1248, 1248, 1), (1250, 1250, 1), (1252, 1252, 1), (1254, 1254, 1), (1256, 1256, 1), (1258, 1258, 1), (1260, 1260, 1), (1262, 1262, 1), (1264, 1264, 1), (1266, 1266, 1), (1268, 1268, 1), (1270, 1270, 1), (1272, 1272, 1), (1329, 1366, 48), (4256, 4293, 48), (7680, 7680, 1), (7682, 7682, 1), (7684, 7684, 1), (7686, 7686, 1), (7688, 7688, 1), (7690, 7690, 1), (7692, 7692, 1), (7694, 7694, 1), (7696, 7696, 1), (7698, 7698, 1), (7700, 7700, 1), (7702, 7702, 1), (7704, 7704, 1), (7706, 7706, 1), (7708, 7708, 1), (7710, 7710, 1), (7712, 7712, 1), (7714, 7714, 1), (7716, 7716, 1), (7718, 7718, 1), (7720, 7720, 1), (7722, 7722, 1), (7724, 7724, 1), (7726, 7726, 1), (7728, 7728, 1), (7730, 7730, 1), (7732, 7732, 1), (7734, 7734, 1), (7736, 7736, 1), (7738, 7738, 1), (7740, 7740, 1), (7742, 7742, 1), (7744, 7744, 1), (7746, 7746, 1), (7748, 7748, 1), (7750, 7750, 1), (7752, 7752, 1), (7754, 7754, 1), (7756, 7756, 1), (7758, 7758, 1), (7760, 7760, 1), (7762, 7762, 1), (7764, 7764, 1), (7766, 7766, 1), (7768, 7768, 1), (7770, 7770, 1), (7772, 7772, 1), (7774, 7774, 1), (7776, 7776, 1), (7778, 7778, 1), (7780, 7780, 1), (7782, 7782, 1), (7784, 7784, 1), (7786, 7786, 1), (7788, 7788, 1), (7790, 7790, 1), (7792, 7792, 1), (7794, 7794, 1), (7796, 7796, 1), (7798, 7798, 1), (7800, 7800, 1), (7802, 7802, 1), (7804, 7804, 1), (7806, 7806, 1), (7808, 7808, 1), (7810, 7810, 1), (7812, 7812, 1), (7814, 7814, 1), (7816, 7816, 1), (7818, 7818, 1), (7820, 7820, 1), (7822, 7822, 1), (7824, 7824, 1), (7826, 7826, 1), (7828, 7828, 1), (7840, 7840, 1), (7842, 7842, 1), (7844, 7844, 1), (7846, 7846, 1), (7848, 7848, 1), (7850, 7850, 1), (7852, 7852, 1), (7854, 7854, 1), (7856, 7856, 1), (7858, 7858, 1), (7860, 7860, 1), (7862, 7862, 1), (7864, 7864, 1), (7866, 7866, 1), (7868, 7868, 1), (7870, 7870, 1), (7872, 7872, 1), (7874, 7874, 1), (7876, 7876, 1), (7878, 7878, 1), (7880, 7880, 1), (7882, 7882, 1), (7884, 7884, 1), (7886, 7886, 1), (7888, 7888, 1), (7890, 7890, 1), (7892, 7892, 1), (7894, 7894, 1), (7896, 7896, 1), (7898, 7898, 1), (7900, 7900, 1), (7902, 7902, 1), (7904, 7904, 1), (7906, 7906, 1), (7908, 7908, 1), (7910, 7910, 1), (7912, 7912, 1), (7914, 7914, 1), (7916, 7916, 1), (7918, 7918, 1), (7920, 7920, 1), (7922, 7922, 1), (7924, 7924, 1), (7926, 7926, 1), (7928, 7928, 1), (7944, 7951, -8), (7960, 7965, -8), (7976, 7983, -8), (7992, 7999, -8), (8008, 8013, -8), (8025, 8025, -8), (8027, 8027, -8), (8029, 8029, -8), (8031, 8031, -8), (8040, 8047, -8), (8072, 8079, -8), (8088, 8095, -8), (8104, 8111, -8), (8120, 8121, -8), (8122, 8123, -74), (8124, 8124, -9), (8136, 8139, -86), (8140, 8140, -9), (8152, 8153, -8), (8154, 8155, -100), (8168, 8169, -8), (8170, 8171, -112), (8172, 8172, -7), (8184, 8185, -128), (8186, 8187, -126), (8188, 8188, -9), (8486, 8486, -7517), (8490, 8490, -8383), (8491, 8491, -8262), (8544, 8559, 16), (9398, 9423, 26), (65313, 65338, 32)];
static UPPERCASE_TABLE_RUNS: &[(u16, u16, i32)] = &[
    (97, 122, -32), (224, 246, -32), (248, 254, -32), (255, 255, 121), (257, 257, -1), (259, 259, -1), (261, 261, -1), (263, 263, -1), (265, 265, -1), (267, 267, -1), (269, 269, -1), (271, 271, -1), (273, 273, -1), (275, 275, -1), (277, 277, -1), (279, 279, -1), (281, 281, -1), (283, 283, -1), (285, 285, -1), (287, 287, -1), (289, 289, -1), (291, 291, -1), (293, 293, -1), (295, 295, -1), (297, 297, -1), (299, 299, -1), (301, 301, -1), (303, 303, -1), (305, 305, -232), (307, 307, -1), (309, 309, -1), (311, 311, -1), (314, 314, -1), (316, 316, -1), (318, 318, -1), (320, 320, -1), (322, 322, -1), (324, 324, -1), (326, 326, -1), (328, 328, -1), (331, 331, -1), (333, 333, -1), (335, 335, -1), (337, 337, -1), (339, 339, -1), (341, 341, -1), (343, 343, -1), (345, 345, -1), (347, 347, -1), (349, 349, -1), (351, 351, -1), (353, 353, -1), (355, 355, -1), (357, 357, -1), (359, 359, -1), (361, 361, -1), (363, 363, -1), (365, 365, -1), (367, 367, -1), (369, 369, -1), (371, 371, -1), (373, 373, -1), (375, 375, -1), (378, 378, -1), (380, 380, -1), (382, 382, -1), (383, 383, -300), (387, 387, -1), (389, 389, -1), (392, 392, -1), (396, 396, -1), (402, 402, -1), (405, 405, 97), (409, 409, -1), (417, 417, -1), (419, 419, -1), (421, 421, -1), (424, 424, -1), (429, 429, -1), (432, 432, -1), (436, 436, -1), (438, 438, -1), (441, 441, -1), (445, 445, -1), (447, 447, 56), (453, 453, -1), (454, 454, -2), (456, 456, -1), (457, 457, -2), (459, 459, -1), (460, 460, -2), (462, 462, -1), (464, 464, -1), (466, 466, -1), (468, 468, -1), (470, 470, -1), (472, 472, -1), (474, 474, -1), (476, 476, -1), (477, 477, -79), (479, 479, -1), (481, 481, -1), (483, 483, -1), (485, 485, -1), (487, 487, -1), (489, 489, -1), (491, 491, -1), (493, 493, -1), (495, 495, -1), (498, 498, -1), (499, 499, -2), (501, 501, -1), (505, 505, -1), (507, 507, -1), (509, 509, -1), (511, 511, -1), (513, 513, -1), (515, 515, -1), (517, 517, -1), (519, 519, -1), (521, 521, -1), (523, 523, -1), (525, 525, -1), (527, 527, -1), (529, 529, -1), (531, 531, -1), (533, 533, -1), (535, 535, -1), (537, 537, -1), (539, 539, -1), (541, 541, -1), (543, 543, -1), (547, 547, -1), (549, 549, -1), (551, 551, -1), (553, 553, -1), (555, 555, -1), (557, 557, -1), (559, 559, -1), (561, 561, -1), (563, 563, -1), (595, 595, -210), (596, 596, -206), (598, 599, -205), (601, 601, -202), (603, 603, -203), (608, 608, -205), (611, 611, -207), (616, 616, -209), (617, 617, -211), (623, 623, -211), (626, 626, -213), (629, 629, -214), (640, 640, -218), (643, 643, -218), (648, 648, -218), (650, 651, -217), (658, 658, -219), (837, 837, 84), (940, 940, -38), (941, 943, -37), (945, 971, -32), (972, 972, -64), (973, 974, -63), (976, 976, -62), (977, 977, -57), (981, 981, -47), (982, 982, -54), (985, 985, -1), (987, 987, -1), (989, 989, -1), (991, 991, -1), (993, 993, -1), (995, 995, -1), (997, 997, -1), (999, 999, -1), (1001, 1001, -1), (1003, 1003, -1), (1005, 1005, -1), (1007, 1007, -1), (1008, 1008, -86), (1009, 1009, -80), (1010, 1010, -79), (1013, 1013, -96), (1072, 1103, -32), (1104, 1119, -80), (1121, 1121, -1), (1123, 1123, -1), (1125, 1125, -1), (1127, 1127, -1), (1129, 1129, -1), (1131, 1131, -1), (1133, 1133, -1), (1135, 1135, -1), (1137, 1137, -1), (1139, 1139, -1), (1141, 1141, -1), (1143, 1143, -1), (1145, 1145, -1), (1147, 1147, -1), (1149, 1149, -1), (1151, 1151, -1), (1153, 1153, -1), (1163, 1163, -1), (1165, 1165, -1), (1167, 1167, -1), (1169, 1169, -1), (1171, 1171, -1), (1173, 1173, -1), (1175, 1175, -1), (1177, 1177, -1), (1179, 1179, -1), (1181, 1181, -1), (1183, 1183, -1), (1185, 1185, -1), (1187, 1187, -1), (1189, 1189, -1), (1191, 1191, -1), (1193, 1193, -1), (1195, 1195, -1), (1197, 1197, -1), (1199, 1199, -1), (1201, 1201, -1), (1203, 1203, -1), (1205, 1205, -1), (1207, 1207, -1), (1209, 1209, -1), (1211, 1211, -1), (1213, 1213, -1), (1215, 1215, -1), (1218, 1218, -1), (1220, 1220, -1), (1224, 1224, -1), (1228, 1228, -1), (1233, 1233, -1), (1235, 1235, -1), (1237, 1237, -1), (1239, 1239, -1), (1241, 1241, -1), (1243, 1243, -1), (1245, 1245, -1), (1247, 1247, -1), (1249, 1249, -1), (1251, 1251, -1), (1253, 1253, -1), (1255, 1255, -1), (1257, 1257, -1), (1259, 1259, -1), (1261, 1261, -1), (1263, 1263, -1), (1265, 1265, -1), (1267, 1267, -1), (1269, 1269, -1), (1271, 1271, -1), (1273, 1273, -1), (1377, 1414, -48), (7681, 7681, -1), (7683, 7683, -1), (7685, 7685, -1), (7687, 7687, -1), (7689, 7689, -1), (7691, 7691, -1), (7693, 7693, -1), (7695, 7695, -1), (7697, 7697, -1), (7699, 7699, -1), (7701, 7701, -1), (7703, 7703, -1), (7705, 7705, -1), (7707, 7707, -1), (7709, 7709, -1), (7711, 7711, -1), (7713, 7713, -1), (7715, 7715, -1), (7717, 7717, -1), (7719, 7719, -1), (7721, 7721, -1), (7723, 7723, -1), (7725, 7725, -1), (7727, 7727, -1), (7729, 7729, -1), (7731, 7731, -1), (7733, 7733, -1), (7735, 7735, -1), (7737, 7737, -1), (7739, 7739, -1), (7741, 7741, -1), (7743, 7743, -1), (7745, 7745, -1), (7747, 7747, -1), (7749, 7749, -1), (7751, 7751, -1), (7753, 7753, -1), (7755, 7755, -1), (7757, 7757, -1), (7759, 7759, -1), (7761, 7761, -1), (7763, 7763, -1), (7765, 7765, -1), (7767, 7767, -1), (7769, 7769, -1), (7771, 7771, -1), (7773, 7773, -1), (7775, 7775, -1), (7777, 7777, -1), (7779, 7779, -1), (7781, 7781, -1), (7783, 7783, -1), (7785, 7785, -1), (7787, 7787, -1), (7789, 7789, -1), (7791, 7791, -1), (7793, 7793, -1), (7795, 7795, -1), (7797, 7797, -1), (7799, 7799, -1), (7801, 7801, -1), (7803, 7803, -1), (7805, 7805, -1), (7807, 7807, -1), (7809, 7809, -1), (7811, 7811, -1), (7813, 7813, -1), (7815, 7815, -1), (7817, 7817, -1), (7819, 7819, -1), (7821, 7821, -1), (7823, 7823, -1), (7825, 7825, -1), (7827, 7827, -1), (7829, 7829, -1), (7835, 7835, -59), (7841, 7841, -1), (7843, 7843, -1), (7845, 7845, -1), (7847, 7847, -1), (7849, 7849, -1), (7851, 7851, -1), (7853, 7853, -1), (7855, 7855, -1), (7857, 7857, -1), (7859, 7859, -1), (7861, 7861, -1), (7863, 7863, -1), (7865, 7865, -1), (7867, 7867, -1), (7869, 7869, -1), (7871, 7871, -1), (7873, 7873, -1), (7875, 7875, -1), (7877, 7877, -1), (7879, 7879, -1), (7881, 7881, -1), (7883, 7883, -1), (7885, 7885, -1), (7887, 7887, -1), (7889, 7889, -1), (7891, 7891, -1), (7893, 7893, -1), (7895, 7895, -1), (7897, 7897, -1), (7899, 7899, -1), (7901, 7901, -1), (7903, 7903, -1), (7905, 7905, -1), (7907, 7907, -1), (7909, 7909, -1), (7911, 7911, -1), (7913, 7913, -1), (7915, 7915, -1), (7917, 7917, -1), (7919, 7919, -1), (7921, 7921, -1), (7923, 7923, -1), (7925, 7925, -1), (7927, 7927, -1), (7929, 7929, -1), (7936, 7943, 8), (7952, 7957, 8), (7968, 7975, 8), (7984, 7991, 8), (8000, 8005, 8), (8017, 8017, 8), (8019, 8019, 8), (8021, 8021, 8), (8023, 8023, 8), (8032, 8039, 8), (8048, 8049, 74), (8050, 8053, 86), (8054, 8055, 100), (8056, 8057, 128), (8058, 8059, 112), (8060, 8061, 126), (8064, 8071, 8), (8080, 8087, 8), (8096, 8103, 8), (8112, 8113, 8), (8115, 8115, 9), (8126, 8126, -7205), (8131, 8131, 9), (8144, 8145, 8), (8160, 8161, 8), (8165, 8165, 7), (8179, 8179, 9), (8560, 8575, -16), (9424, 9449, -26), (65345, 65370, -32)];
fn swf_case_unit(u: u16, runs: &[(u16, u16, i32)]) -> u16 {
    // Binary search over run intervals (Flash/WSTR case tables).
    let mut lo = 0usize;
    let mut hi = runs.len();
    while lo < hi {
        let mid = (lo + hi) / 2;
        if u < runs[mid].0 {
            hi = mid;
        } else if u > runs[mid].1 {
            lo = mid + 1;
        } else {
            return (u as i32 + runs[mid].2) as u16;
        }
    }
    u
}

fn swf_to_lowercase(s: &str) -> String {
    String::from_utf16_lossy(&s.encode_utf16().map(|u| swf_case_unit(u, LOWERCASE_TABLE_RUNS)).collect::<Vec<_>>())
}

fn swf_to_uppercase(s: &str) -> String {
    String::from_utf16_lossy(&s.encode_utf16().map(|u| swf_case_unit(u, UPPERCASE_TABLE_RUNS)).collect::<Vec<_>>())
}

fn string_extract_num(s: &str, index: i32, count: i32) -> String {
    // Ruffle `StringExtract`/`MBStringExtract`: 1-based index over
    // UTF-16 code units; index and count are coerced via wrapping
    // i32 first. A negative count is not a valid usize, so the
    // extract runs to the end of the string.
    let units: Vec<u16> = s.encode_utf16().collect();
    let len = units.len() as i32;
    let start = if index >= 1 { (index - 1).min(len).max(0) } else { 0 };
    let end = if count < 0 {
        units.len()
    } else {
        (start + count).min(len) as usize
    };
    String::from_utf16_lossy(&units[start as usize..end])
}

fn string_extract_bytes(s: &str, index: f64, count: f64) -> String {
    let bytes = s.as_bytes();
    let len = bytes.len() as i64;
    let start = if index < 0.0 { (len + index as i64).max(0) } else { (index as i64).min(len) };
    let cnt = if count < 0.0 { 0 } else { (count as i64).min(len - start).max(0) };
    String::from_utf8_lossy(&bytes[start as usize..(start + cnt) as usize]).into_owned()
}

fn string_extract(s: &str, index: Value, count: Value) -> String {
    let chars: Vec<char> = s.chars().collect();
    let start = index.to_int();
    let cnt = count.to_int();
    let len = chars.len() as i32;
    let start = if start < 0 { (len + start).max(0) } else { start.min(len) } as usize;
    let cnt = if cnt < 0 { 0 } else { cnt as usize };
    chars.into_iter().skip(start).take(cnt).collect()
}

fn get_property(display: &DisplayList, state: &AvmState, tid: usize, target: Option<&str>, prop: i32) -> Value {
    let obj = resolve_target_obj(display, tid, target);
    let ttid = thread_for_target(display, tid, target);
    match prop {
        0 | 1 | 2 | 3 | 6 | 7 | 8 | 9 | 10 => {
            let Some(oi) = obj else { return Value::Num(0.0) };
            let o = &display.objects[oi];
            // combined with parent transforms for x/y/scale/rotation basic support
            let m = o.xform.mat;
            let sx = m.a as f64 / 65536.0;
            let sy = m.d as f64 / 65536.0;
            let alpha = o.xform.cxform.aa as f64 * 100.0 / 256.0;
            match prop {
                0 => Value::Num(m.tx as f64 / 20.0),
                1 => Value::Num(m.ty as f64 / 20.0),
                2 => Value::Num(sx * 100.0),
                3 => Value::Num(sy * 100.0),
                6 => Value::Num(alpha.clamp(0.0, 100.0)),
                7 => Value::Num(if o.visible { 1.0 } else { 0.0 }),
                8 | 9 => {
                    // width/height from character bounds is not cached here
                    Value::Num(0.0)
                }
                10 => {
                    let rot = (m.b as f64).atan2(m.a as f64) * 180.0 / std::f64::consts::PI;
                    Value::Num(rot)
                }
                _ => Value::Undefined,
            }
        }
        4 => Value::Num(ttid.and_then(|t| display.threads[t].as_ref()).map(|t| (t.cur_frame + 1) as f64).unwrap_or(0.0)),
        5 => Value::Num(ttid.and_then(|t| display.threads[t].as_ref()).map(|t| t.num_frames as f64).unwrap_or(0.0)),
        12 => Value::Str(ttid.and_then(|t| display.threads[t].as_ref()).and_then(|t| t.current_label.clone()).unwrap_or_default()),
        13 => Value::Num(ttid.and_then(|t| display.threads[t].as_ref()).map(|t| t.num_frames as f64).unwrap_or(0.0)),
        14 => Value::Str(obj.and_then(|oi| display.objects[oi].name.clone()).unwrap_or_default()),
        15 => Value::Str("/".to_string()),
        16 => Value::Str(state.last_url.clone().unwrap_or_default()),
        17 => Value::Num(if display.antialias { 1.0 } else { 0.0 }),
        18 => Value::Num(1.0),
        19 => Value::Num(0.0),
        20 => Value::Num(if display.antialias { 1.0 } else { 0.0 }),
        21 => Value::Num(state.mouse.x as f64 / 20.0),
        22 => Value::Num(state.mouse.y as f64 / 20.0),
        _ => Value::Undefined,
    }
}

fn set_property(display: &mut DisplayList, tid: usize, target: Option<&str>, prop: i32, value: Value) {
    let Some(oi) = resolve_target_obj(display, tid, target) else { return };
    if !matches!(prop, 0 | 1 | 2 | 3 | 6 | 7 | 10) {
        return;
    }
    display.invalidate_subtree(oi);
    let v = value.to_num();
    let o = &mut display.objects[oi];
    match prop {
        0 => {
            o.xform.mat.tx = (v * 20.0) as i32;
        }
        1 => {
            o.xform.mat.ty = (v * 20.0) as i32;
        }
        2 => {
            let s = (v * 65536.0 / 100.0) as i32;
            o.xform.mat.a = s;
        }
        3 => {
            let s = (v * 65536.0 / 100.0) as i32;
            o.xform.mat.d = s;
        }
        6 => {
            let a = ((v.clamp(0.0, 100.0) * 256.0 / 100.0) as i32).clamp(0, 256) as i16;
            o.xform.cxform.aa = a;
            o.xform.cxform.calc_flags();
        }
        7 => {
            o.visible = value.truthy();
        }
        10 => {
            let rad = v * std::f64::consts::PI / 180.0;
            let cos = (rad.cos() * 65536.0) as i32;
            let sin = (rad.sin() * 65536.0) as i32;
            let sa = o.xform.mat.a;
            let sd = o.xform.mat.d;
            o.xform.mat.a = fmul(sa, cos);
            o.xform.mat.b = fmul(sd, sin);
            o.xform.mat.c = -fmul(sa, sin);
            o.xform.mat.d = fmul(sd, cos);
        }
        _ => {}
    }
}

fn avm1_cstr(data: &[u8], pos: &mut usize) -> Option<String> {
    let start = *pos;
    let end = data.get(start..)?.iter().position(|b| *b == 0)? + start;
    *pos = end + 1;
    Some(String::from_utf8_lossy(&data[start..end]).into_owned())
}

fn avm1_u16(data: &[u8], pos: &mut usize) -> Option<u16> {
    let bytes = data.get(*pos..*pos + 2)?;
    *pos += 2;
    Some(u16::from_le_bytes([bytes[0], bytes[1]]))
}

fn avm1_u8(data: &[u8], pos: &mut usize) -> Option<u8> {
    let value = *data.get(*pos)?;
    *pos += 1;
    Some(value)
}

/// Parse a DefineFunction/DefineFunction2 payload and return the function
/// plus the number of bytecode bytes following the payload.
fn parse_avm1_function(
    payload: &[u8],
    body: &[u8],
    constants: &[String],
    define2: bool,
) -> Option<(Rc<Avm1Function>, usize)> {
    let mut pos = 0usize;
    let name = avm1_cstr(payload, &mut pos)?;
    let param_count = avm1_u16(payload, &mut pos)? as usize;
    let mut params = Vec::with_capacity(param_count);
    let mut param_regs = Vec::with_capacity(param_count);
    let mut flags: u16 = 0;
    if define2 {
        let _register_count = avm1_u8(payload, &mut pos)?;
        flags = avm1_u16(payload, &mut pos)?;
    }
    for _ in 0..param_count {
        if define2 {
            param_regs.push(Some(avm1_u8(payload, &mut pos)?));
        } else {
            param_regs.push(None);
        }
        params.push(avm1_cstr(payload, &mut pos)?);
    }
    let code_len = avm1_u16(payload, &mut pos)? as usize;
    let code = body.get(..code_len)?;
    Some((
        Rc::new(Avm1Function {
            name,
            params,
            param_regs,
            flags,
            code: Rc::new(code.to_vec()),
            constants: constants.to_vec(),
            props: RefCell::new(HashMap::new()),
            accessors: RefCell::new(HashMap::new()),
            base_clip: RefCell::new(None),
            captured_locals: RefCell::new(HashMap::new()),
        }),
        code_len,
    ))
}

fn call_avm1_function(
    display: &mut DisplayList,
    state: &mut AvmState,
    tid: usize,
    function: Rc<Avm1Function>,
    args: Vec<Value>,
    frame_time: f64,
    this_value: Value,
    method_call: bool,
    caller_this: Value,
    proto_depth: u8,
    is_new: bool,
) -> Value {
    // Ruffle's default recursion limit is 255; ScriptLimits tags
    // can lower it (synced into `state.max_recursion` by `execute`).
    let limit = if state.max_recursion > 0 { state.max_recursion } else { 255 };
    // Ruffle: `function_count` (parent + 1) >= max_recursion_depth
    // throws FunctionRecursionLimit.
    if state.call_depth + 1 >= limit {
        state.recursion_error = true;
        return Value::Undefined;
    }

    state.call_depth += 1;
    let result = {
        // Build locals (params + `arguments`) before the Interp takes
        // ownership of the &mut borrows. Captured (enclosing-frame)
        // locals form the base layer; parameters override them.
        let mut locals: HashMap<String, Value> = function.captured_locals.borrow().clone();
        for (index, name) in function.params.iter().enumerate() {
            locals.insert(
                name.clone(),
                args.get(index).cloned().unwrap_or(Value::Undefined),
            );
        }
        let args_obj = {
            let arr = make_array(state);
            {
                let mut a = arr.borrow_mut();
                for (i, v) in args.iter().enumerate() {
                    a.elems.insert(i as i64, v.clone());
                    arr_key_insert(&mut a, &(i as i64).to_string());
                }
                a.length = args.len() as i64;
                a.props.insert("callee".to_string(), Value::Function(Rc::clone(&function)));
                arr_key_insert(&mut a, "callee");
                a.nonenum.insert("callee".to_string());
            }
            Value::Array(arr)
        };
        let suppress_arguments = function.flags & 0x08 != 0;
        let preload_arguments = function.flags & 0x04 != 0;
        // Ruffle: suppress without preload skips the local; with
        // preload only the register is set, not the local.
        if !suppress_arguments && !preload_arguments {
            locals.insert("arguments".to_string(), args_obj.clone());
        }
        let callee = Value::Function(Rc::clone(&function));
        // DefineFunction2 preload registers start at #1 (register #0 is
        // always free), in this, arguments, super, root, parent, global
        // order; parameter registers are then bound explicitly.
        let mut regs = vec![Value::Undefined; 256];
        let mut preload_r = 1usize;
        if function.flags & 0x01 != 0 {
            regs[preload_r] = if function.flags & 0x02 != 0 {
                Value::Undefined
            } else {
                this_value.clone()
            };
            preload_r += 1;
        }
        if preload_arguments {
            regs[preload_r] = args_obj.clone();
            preload_r += 1;
        }

        // Ruffle SuperObject: `base_proto` walks `proto_depth`
        // steps along the target's proto chain, then `proto()`
        // takes that object's proto (display objects have none).
        let mut proto_of = |v: &Value| -> Option<Value> {
            match v {
                Value::Generic(o) => {
                    let p = o.borrow().proto.clone();
                    if p.is_none() && o.borrow().class.ends_with(" prototype") && o.borrow().class != "Object prototype" {
                        // Constructor prototypes inherit from
                        // Object.prototype (Ruffle `fn_proto`).
                        Some(Value::Generic(state.proto_for("Object")))
                    } else {
                        p
                    }
                }
                Value::Array(a) => a.borrow().proto.clone(),
                Value::Date(_) => Some(Value::Generic(state.proto_for("Date"))),
                Value::Function(_) => Some(Value::Generic(state.proto_for("Function"))),
                _ => None,
            }
        };
        let mut base = this_value.clone();
        for _ in 0..proto_depth {
            match proto_of(&base) {
                Some(p) => base = p,
                None => { base = Value::Undefined; break; }
            }
        }
        let super_proto = if matches!(base, Value::Undefined) { None } else { proto_of(&base) };
        let make_super = || {
            let mut o = Avm1Object {
                proto: super_proto.clone(),
                class: "Super".to_string(),
                ..Default::default()
            };
            // `Super::call` (empty method name) looks up
            // `__constructor__` on the base prototype itself
            // (depth steps from `this`), one level above the
            // property-access proto.
            o.props.insert("_super_base".to_string(), base.clone());
            o.order.push("_super_base".to_string());
            // SUPPRESS_THIS makes the frame's `this` undefined;
            // the Super call still uses the real receiver.
            o.props.insert("_super_this".to_string(), this_value.clone());
            o.order.push("_super_this".to_string());
            Value::Generic(Rc::new(RefCell::new(o)))
        };
        if function.flags & 0x10 != 0 {
            // PRELOAD_SUPER: a Super object when `this` is an object
            // and SUPPRESS_SUPER is unset; otherwise undefined.
            regs[preload_r] = if function.flags & 0x20 == 0
                && matches!(this_value, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_))
            {
                make_super()
            } else {
                Value::Undefined
            };
            preload_r += 1;
        } else if function.flags & 0x20 == 0
            && matches!(this_value, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_))
        {
            // Without PRELOAD_SUPER, `super` becomes a local when
            // `this` is an object and SUPPRESS_SUPER is unset.
            locals.insert("super".to_string(), make_super());
        }
        if function.flags & 0x40 != 0 {
            regs[preload_r] = find_object_by_path(display, "_root")
                .map(Value::Object)
                .unwrap_or(Value::Undefined);
            preload_r += 1;
        }
        if function.flags & 0x80 != 0 {
            // Only consume a register when a parent clip exists.
            if let Some(parent) = parent_object(display, tid) {
                regs[preload_r] = Value::Object(parent);
                preload_r += 1;
            }
        }
        if function.flags & 0x100 != 0 {
            regs[preload_r] = state
                .global_object
                .clone()
                .map(Value::Generic)
                .unwrap_or(Value::Undefined);
            preload_r += 1;
        }
        for (index, reg) in function.param_regs.iter().enumerate() {
            if let Some(r) = reg {
                if (*r as usize) < 256 {
                    regs[*r as usize] = args.get(index).cloned().unwrap_or(Value::Undefined);
                }
            }
        }

        // The function's timeline scope is the `this` clip's
        // thread when called as a clip method (e.g. gotoAndPlay
        // inside `clip.f()` targets the clip, not the caller).
        let eff_tid = if let Value::Object(idx) = &this_value {
            display.objects.get(*idx).and_then(|o| o.thread.or(o.owner_thread)).unwrap_or(tid)
        } else {
            tid
        };
        // Ruffle: PRELOAD_THIS/SUPPRESS_THIS frames inherit the
        // caller's `this` for plain calls; a `new` instance is
        // used as-is.
        let frame_this = if function.flags & 0x03 != 0 && !is_new { caller_this } else { this_value };
        let mut interp = Interp {
            display,
            state,
            tid: eff_tid,
            code: function.code.as_slice(),
            pc: 0,
            stack: Vec::new(),
            constants: function.constants.clone(),
            regs,
            target_stack: Vec::new(),
            with_scope: Vec::new(),
            locals,
            this_value: frame_this,
            callee,
            in_function: true,
            base_clip: *function.base_clip.borrow(),
            method_call,
            next_call_depth: 0,
            next_is_new: false,
            thrown: None,
            thrown_uncatchable: false,
            rng_state: 0x9E3779B97F4A7C15 ^ (frame_time as u64).wrapping_mul(0x1000193),
            frames: Vec::new(),
            frame_time,
            guard: 0,
            return_value: None,
        };
        let _ = interp.run();
        let thrown = interp.thrown.take();
        let ret = interp.return_value.take();
        let uncatchable = interp.thrown_uncatchable;
        drop(interp);
        if uncatchable {
            state.recursion_error = true;
        }
        let result = if let Some(thrown) = thrown {
            state.pending_throw = Some(thrown);
            Value::Undefined
        } else {
            ret.unwrap_or(Value::Undefined)
        };
        result
    };
    state.call_depth -= 1;
    result
}

fn call_avm1_member(
    display: &mut DisplayList,
    state: &mut AvmState,
    tid: usize,
    object: &Value,
    name: &str,
    args: Vec<Value>,
    frame_time: f64,
) -> Value {
    let this_value = object.clone();
    match raw_get_prop(state, object, name) {
        Value::Function(function) => {
            call_avm1_function(display, state, tid, function, args, frame_time, this_value.clone(), true, this_value, 1, false)
        }
        _ => Value::Undefined,
    }
}

/// Invoke an AVM1 handler installed on a display object (for example
/// `input_txt.onSetFocus`). This is used by the Player's focus bridge.
pub fn call_object_method(
    display: &mut DisplayList,
    state: &mut AvmState,
    tid: usize,
    object: usize,
    name: &str,
) -> Value {
    match object_member(state, object, name) {
        Value::Function(function) => {
            call_avm1_function(display, state, tid, function, Vec::new(), 0.0, Value::Object(object), true, Value::Object(object), 1, false)
        }
        _ => Value::Undefined,
    }
}

/// Invoke an AVM1 focus handler with one argument: the *other* focus
/// target (the previous focus for `onSetFocus`, the new focus for
/// `onKillFocus`), or `null` when there is none.
pub fn call_object_method_with_arg(
    display: &mut DisplayList,
    state: &mut AvmState,
    tid: usize,
    object: usize,
    name: &str,
    arg: Value,
) -> Value {
    match object_member(state, object, name) {
        Value::Function(function) => {
            call_avm1_function(display, state, tid, function, vec![arg], 0.0, Value::Object(object), true, Value::Object(object), 1, false)
        }
        _ => Value::Undefined,
    }
}

/// Notify `Selection` listeners of a focus change. Each listener's
/// `onSetFocus(old, new)` receives the old and new focus targets as
/// display objects, or `null` when unfocused (Ruffle
/// `notify_system_listeners` for `Selection`).
pub fn dispatch_selection_focus(
    display: &mut DisplayList,
    state: &mut AvmState,
    tid: usize,
    old: Option<usize>,
    new: Option<usize>,
) {
    let listeners = state.selection_listeners.clone();
    let old_v = old.map(Value::Object).unwrap_or(Value::Null);
    let new_v = new.map(Value::Object).unwrap_or(Value::Null);
    for listener in listeners {
        let handler = match &listener {
            Value::Object(idx) => object_member(state, *idx, "onSetFocus"),
            Value::Function(_) | Value::Generic(_) | Value::Array(_) => {
                raw_get_prop(state, &listener, "onSetFocus")
            }
            _ => Value::Undefined,
        };
        if let Value::Function(function) = handler {
            let _ = call_avm1_function(
                display,
                state,
                tid,
                function,
                vec![old_v.clone(), new_v.clone()],
                0.0,
                listener.clone(),
                true,
                listener,
                1,
                false,
            );
        }
    }
}

/// Days since the Unix epoch for a civil date (Howard Hinnant's
/// algorithm). Months are 1-based.
fn days_from_civil(y: i64, m: i64, d: i64) -> i64 {
    let y = if m <= 2 { y - 1 } else { y };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (m + 9) % 12;
    let doy = (153 * mp + 2) / 5 + d - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

/// (year, month 1-based, day) from days since the Unix epoch.
fn civil_from_days(z: i64) -> (i64, i64, i64) {
    let z = z + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = if mp < 10 { mp + 3 } else { mp - 9 };
    (if m <= 2 { y + 1 } else { y }, m, d)
}

/// Local UTC offset in milliseconds, derived from the C runtime's
/// `localtime` via the `TZ` environment handling in libc is not
/// available; fall back to 0 (UTC) unless the `TZ_OFFSET_MIN` env
/// var is set. Date tests that depend on the host zone are
/// nondeterministic in the corpus and are skipped by the harness.
fn local_timezone_offset_ms() -> i64 {
    std::env::var("TZ_OFFSET_MIN")
        .ok()
        .and_then(|v| v.parse::<i64>().ok())
        .unwrap_or(0)
        * 60000
}

fn parse_int_js(s: &str, radix: u32) -> f64 {
    let t = s.trim_start();
    let (sign, rest) = if let Some(r) = t.strip_prefix('-') {
        (-1.0, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (1.0, r)
    } else {
        (1.0, t)
    };
    let mut radix = radix;
    let mut digits = rest;
    if radix == 0 {
        if let Some(hex) = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")) {
            radix = 16;
            digits = hex;
        } else if rest.len() > 1 && rest.starts_with('0') {
            radix = 8;
        } else {
            radix = 10;
        }
    } else if radix == 16 {
        digits = rest.strip_prefix("0x").or_else(|| rest.strip_prefix("0X")).unwrap_or(rest);
    }
    if radix < 2 || radix > 36 {
        return f64::NAN;
    }
    let mut val: f64 = 0.0;
    let mut any = false;
    for c in digits.chars() {
        match c.to_digit(radix) {
            Some(d) => {
                val = val * radix as f64 + d as f64;
                any = true;
            }
            None => break,
        }
    }
    if any { sign * val } else { f64::NAN }
}

fn parse_float_js(s: &str) -> f64 {
    let t = s.trim_start();
    if t.is_empty() {
        return f64::NAN;
    }
    let mut end = 0usize;
    let bytes = t.as_bytes();
    let mut i = 0usize;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut digits = 0usize;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if i < bytes.len() && bytes[i] == b'.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return f64::NAN;
    }
    if i < bytes.len() && (bytes[i] == b'e' || bytes[i] == b'E') {
        let mut j = i + 1;
        if j < bytes.len() && (bytes[j] == b'+' || bytes[j] == b'-') {
            j += 1;
        }
        let mut exp_digits = 0usize;
        while j < bytes.len() && bytes[j].is_ascii_digit() {
            j += 1;
            exp_digits += 1;
        }
        if exp_digits > 0 {
            i = j;
        }
    }
    end = i;
    t[..end].parse::<f64>().unwrap_or(f64::NAN)
}

fn escape_js(s: &str) -> String {
    // Ruffle `escape_internal`: only ASCII alphanumerics survive;
    // every other UTF-8 byte is percent-encoded (no `%u` form).
    let mut out = String::new();
    for &b in s.as_bytes() {
        if b.is_ascii_alphanumeric() {
            out.push(b as char);
        } else {
            out.push_str(&format!("%{:02X}", b));
        }
    }
    out
}

fn unescape_js(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = String::new();
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'%' && i + 1 < bytes.len() {
            if bytes[i + 1] == b'u' && i + 6 <= bytes.len() {
                if let Ok(v) = u32::from_str_radix(&s[i + 2..i + 6], 16) {
                    if let Some(c) = char::from_u32(v) {
                        out.push(c);
                    }
                    i += 6;
                    continue;
                }
            } else if i + 3 <= bytes.len() {
                if let Ok(v) = u32::from_str_radix(&s[i + 1..i + 3], 16) {
                    if let Some(c) = char::from_u32(v) {
                        out.push(c);
                    }
                    i += 3;
                    continue;
                }
            }
        }
        out.push(bytes[i] as char);
        i += 1;
    }
    out
}

fn find_subslice(hay: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return if from <= hay.len() { Some(from) } else { None };
    }
    hay.windows(needle.len()).enumerate().skip(from).find(|(_, w)| *w == needle).map(|(i, _)| i)
}

fn rfind_subslice(hay: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(hay.len()));
    }
    let end = from.min(hay.len().saturating_sub(needle.len()));
    (0..=end).rev().find(|&i| hay[i..i + needle.len()] == *needle)
}

fn format_date_string(ms: f64, utc: bool) -> String {
    let local_ms = if utc { ms } else { ms + local_timezone_offset_ms() as f64 };
    let (y, mo, d) = civil_from_days((local_ms.div_euclid(86400000.0)) as i64);
    let rem = local_ms.rem_euclid(86400000.0);
    let h = (rem / 3600000.0) as i64;
    let mi = ((rem % 3600000.0) / 60000.0) as i64;
    let sec = ((rem % 60000.0) / 1000.0) as i64;
    let weekday = ((local_ms.div_euclid(86400000.0)) as i64 + 4).rem_euclid(7);
    let weekdays = ["Sun", "Mon", "Tue", "Wed", "Thu", "Fri", "Sat"];
    let months = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];
    let tz_label = if utc {
        "UTC".to_string()
    } else {
        let off_min = local_timezone_offset_ms() / 60000;
        let sign = if off_min < 0 { "-" } else { "+" };
        let a = off_min.abs();
        format!("GMT{}{:02}{:02}", sign, a / 60, a % 60)
    };
    format!(
        "{} {} {} {:02}:{:02}:{:02} {} {}",
        weekdays[weekday as usize],
        months[(mo - 1).clamp(0, 11) as usize],
        d,
        h,
        mi,
        sec,
        tz_label,
        y
    )
}

/// Apply a Date setter. Returns the new epoch milliseconds.
fn apply_date_set(ms: f64, name: &str, args: &[Value], interp: &mut Interp) -> f64 {
    let utc = name.starts_with("setUTC");
    let offset = if utc { 0.0 } else { local_timezone_offset_ms() as f64 };
    let local_ms = ms + offset;
    let (mut y, mut mo, mut d) = civil_from_days((local_ms.div_euclid(86400000.0)) as i64);
    let rem = local_ms.rem_euclid(86400000.0);
    let (mut h, mut mi, mut sec, mut msec) = (
        (rem / 3600000.0) as i64,
        ((rem % 3600000.0) / 60000.0) as i64,
        ((rem % 60000.0) / 1000.0) as i64,
        (rem % 1000.0) as i64,
    );
    let mut num = |i: usize, fallback: i64| -> i64 {
        args.get(i).map(|v| interp.to_num(v) as i64).unwrap_or(fallback)
    };
    match name {
        "setTime" => return interp.to_num(args.first().unwrap_or(&Value::Undefined)),
        "setFullYear" | "setUTCFullYear" => {
            y = num(0, y);
            if args.len() > 1 { mo = num(1, mo) + 1; }
            if args.len() > 2 { d = num(2, d); }
            if args.len() > 3 { h = num(3, h); }
            if args.len() > 4 { mi = num(4, mi); }
            if args.len() > 5 { sec = num(5, sec); }
            if args.len() > 6 { msec = num(6, msec); }
        }
        "setMonth" | "setUTCMonth" => {
            mo = num(0, mo - 1) + 1;
            if args.len() > 1 { d = num(1, d); }
        }
        "setDate" | "setUTCDate" => d = num(0, d),
        "setHours" | "setUTCHours" => {
            h = num(0, h);
            if args.len() > 1 { mi = num(1, mi); }
            if args.len() > 2 { sec = num(2, sec); }
            if args.len() > 3 { msec = num(3, msec); }
        }
        "setMinutes" | "setUTCMinutes" => {
            mi = num(0, mi);
            if args.len() > 1 { sec = num(1, sec); }
            if args.len() > 2 { msec = num(2, msec); }
        }
        "setSeconds" | "setUTCSeconds" => {
            sec = num(0, sec);
            if args.len() > 1 { msec = num(1, msec); }
        }
        "setMilliseconds" | "setUTCMilliseconds" => msec = num(0, msec),
        _ => return ms,
    }
    days_from_civil(y, mo, d) as f64 * 86400000.0 + (h * 3600 + mi * 60 + sec) as f64 * 1000.0 + msec as f64 - offset
}

fn is_array_ctor_name(name: &str) -> bool {
    matches!(name, "Array" | "String" | "Number" | "Boolean" | "Object" | "Function" | "Date" | "Error" | "EvalError" | "RangeError" | "ReferenceError" | "SyntaxError" | "TypeError" | "URIError")
}

/// Look up a property without invoking user accessors. Native methods
/// are returned as `Value::Builtin("Class.method")` and dispatched by
/// `Interp::call_builtin` with the receiver as `this`.
fn raw_get_prop(state: &AvmState, obj: &Value, name: &str) -> Value {
    raw_get_prop_inner(state, obj, name, true)
}

fn raw_get_prop_inner(state: &AvmState, obj: &Value, name: &str, allow_native: bool) -> Value {
    raw_get_prop_depth(state, obj, name, allow_native, 0)
}

/// Ruffle `VERSION_MASKS`: a property's version bits hide it
/// when the mask for the running SWF version intersects them.
const VERSION_MASKS: [u16; 10] = [
    0b0111_1111_1111_1000, 0b0111_1111_1111_1000, 0b0111_1111_1111_1000,
    0b0111_1111_1111_1000, 0b0111_1111_1111_1000, 0b0111_0100_1000_0000,
    0b0111_0101_0000_0000, 0b0111_0000_0000_0000, 0b0110_0000_0000_0000,
    0b0100_0000_0000_0000,
];
fn prop_version_hidden(swf_version: u8, flags: u16) -> bool {
    let idx = (swf_version as usize).min(9);
    VERSION_MASKS[idx] & flags != 0
}

fn raw_get_prop_depth(state: &AvmState, obj: &Value, name: &str, allow_native: bool, depth: usize) -> Value {
    match obj {
        Value::Array(a) => {
            let a = a.borrow();
            if name == "length" {
                return Value::Num(a.length as f64);
            }
            // Ruffle sets `__proto__` and `constructor` as own (non-enum)
            // properties on every native array.
            if name == "__proto__" {
                return a.proto.clone().unwrap_or(Value::Undefined);
            }
            if name == "constructor" && !a.props.contains_key(name) {
                if !matches!(a.ctor, Value::Undefined) {
                    return a.ctor.clone();
                }
                // No own constructor: fall through to the prototype
                // chain (e.g. `new Array()`).
            }
            if let Some(idx) = array_index_of(name) {
                if let Some(v) = a.elems.get(&idx) {
                    return v.clone();
                }
                // Fall through: prototypes may supply indices.
            } else if let Some(v) = a.props.get(name) {
                if !prop_version_hidden(state.swf_version, a.version_flags.get(name).copied().unwrap_or(0)) {
                    return v.clone();
                }
                // Hidden by version: fall through to the prototype chain.
            }
            if depth < 32 {
                if let Some(proto) = a.proto.clone() {
                    let v = raw_get_prop_depth(state, &proto, name, false, depth + 1);
                    if !matches!(v, Value::Undefined) {
                        return v;
                    }
                }
            }
            // Array natives are class-specific, so they stay available
            // when walking a prototype chain (e.g. __proto__ = array).
            let _ = allow_native;
            match name {
                "push" | "pop" | "shift" | "unshift" | "concat" | "join" | "reverse"
                | "sort" | "sortOn" | "splice" | "slice" | "toString" | "toLocaleString" | "valueOf" => {
                    Value::Builtin(format!("Array.{}", name))
                }
                // Arrays also expose the Object natives.
                "hasOwnProperty" | "addProperty" | "removeProperty" => {
                    Value::Builtin(format!("Object.{}", name))
                }
                _ => Value::Undefined,
            }
        }
        Value::Generic(o) => {
            let o = o.borrow();
            // Lazy XML prototype properties: getters with no native
            // state when reached through a prototype chain.
            if o.props.contains_key("_xml_lazy_installed") {
                match name {
                    "contentType" => return Value::Str("application/x-www-form-urlencoded".to_string()),
                    "ignoreWhite" => return Value::Bool(false),
                    "docTypeDecl" | "status" | "xmlDecl" | "loaded" => return Value::Undefined,
                    _ => {}
                }
            }
            if name == "__proto__" {
                return o.proto.clone().unwrap_or(Value::Undefined);
            }
            if let Some(v) = o.props.get(name) {
                if !prop_version_hidden(state.swf_version, o.version_flags.get(name).copied().unwrap_or(0)) {
                    return v.clone();
                }
                // Hidden by version: fall through to the prototype chain.
            }
            if o.class == "LoadVars" && name == "toString" {
                return Value::Builtin("LoadVars.toString".to_string());
            }
            if let Some(w) = o.wrapped.clone() {
                // Native primitive wrappers delegate to the
                // primitive's own methods (String/Number/Boolean).
                let v = raw_get_prop_depth(state, &w, name, allow_native, depth);
                if !matches!(v, Value::Undefined) {
                    return v;
                }
            }
            if depth < 32 {
                if let Some(proto) = o.proto.clone() {
                    let v = raw_get_prop_depth(state, &proto, name, false, depth + 1);
                    if !matches!(v, Value::Undefined) {
                        return v;
                    }
                }
            }
            if name == "constructor" && (o.proto.is_some() || o.class.ends_with(" prototype")) {
                let base = o.class.strip_suffix(" prototype").unwrap_or(&o.class);
                if is_array_ctor_name(base) || matches!(base, "XML" | "XMLNode" | "XMLSocket" | "LoadVars" | "LocalConnection" | "SharedObject" | "Sound" | "NetConnection" | "NetStream" | "System" | "Key" | "Mouse" | "Stage" | "Selection" | "TextField" | "TextFormat" | "Color" | "MovieClip" | "Button" | "Sprite" | "Video" | "Date" | "String" | "Number" | "Boolean" | "Function" | "Error" | "flash.geom.Matrix" | "flash.geom.Point" | "flash.filters.BlurFilter" | "flash.external.ExternalInterface") {
                    return Value::Builtin(base.to_string());
                }
                return Value::Builtin("Object".to_string());
            }
            if o.class == "LocalConnection prototype" {
                // `isPerUser` is a stub property returning Undefined
                // in Ruffle, not a method.
                return match name {
                    "connect" | "send" | "close" | "domain" => {
                        Value::Builtin(format!("LocalConnection.{name}"))
                    }
                    _ => Value::Undefined,
                };
            }
            if o.class == "SharedObject prototype" {
                // Instance methods are VERSION_6-gated in SWF < 6
                // unless the flag was cleared via ASSetPropFlags.
                if state.swf_version < 6 && !o.version_ungated.contains(name) {
                    return Value::Undefined;
                }
                return match name {
                    "connect" | "send" | "flush" | "close" | "getSize" | "setFps" | "clear" => {
                        Value::Builtin(format!("SharedObject.{name}"))
                    }
                    _ => Value::Undefined,
                };
            }
            // Only `Object.prototype` itself exposes the Object natives
            // when reached through a prototype-chain walk (e.g. bare
            // `hasOwnProperty` via the global object's prototype).
            // Other prototypes (Array, ...) use their class natives.
            // A prototypeless object (e.g. plain `Function()` result)
            // has no Object.prototype in its chain. Constructor
            // prototypes DO inherit Object.prototype (Ruffle
            // `fn_proto`), but only for the Object-native names;
            // class natives (e.g. Array.toString) are handled by
            // the caller's own match, so they must not be shadowed.
            let is_ctor_proto = o.class.ends_with(" prototype") && o.class != "Object prototype";
            // Native prototypes reached through a `__proto__` chain
            // (e.g. a script Date subclass) still expose their
            // class natives; `Value::Date` receivers dispatch the
            // same names through the Date arm below.
            if o.class == "Date prototype"
                && (name.starts_with("get") || name.starts_with("set")
                    || matches!(name, "toString" | "toDateString" | "toTimeString" | "toUTCString" | "valueOf"))
            {
                return Value::Builtin(format!("Date.{name}"));
            }
            if o.proto.is_none() && o.class != "Object prototype" && !is_ctor_proto {
                return Value::Undefined;
            }
            if !allow_native && !is_ctor_proto && o.class != "Object prototype" {
                return Value::Undefined;
            }
            if is_ctor_proto && (o.class == "Array prototype" || !matches!(name, "toString" | "valueOf" | "hasOwnProperty" | "addProperty" | "removeProperty")) {
                return Value::Undefined;
            }
            match name {
                "toString" => Value::Builtin("Object.toString".to_string()),
                "valueOf" => Value::Builtin("Object.valueOf".to_string()),
                "hasOwnProperty" => Value::Builtin("Object.hasOwnProperty".to_string()),
                "addProperty" => Value::Builtin("Object.addProperty".to_string()),
                "removeProperty" => Value::Builtin("Object.removeProperty".to_string()),
                _ => Value::Undefined,
            }
        }
        Value::Str(s) => {
            if name == "length" {
                return Value::Num(s.encode_utf16().count() as f64);
            }
            match name {
                "charAt" | "charCodeAt" | "concat" | "indexOf" | "lastIndexOf" | "slice"
                | "split" | "substr" | "substring" | "toLowerCase" | "toUpperCase"
                | "toString" | "valueOf" | "match" | "replace" | "search" | "big" | "blink"
                | "bold" | "fixed" | "fontcolor" | "fontsize" | "italics" | "link"
                | "small" | "strike" | "sub" | "sup" => Value::Builtin(format!("String.{}", name)),
                _ => Value::Undefined,
            }
        }
        Value::Num(_) => match name {
            "toString" | "toFixed" | "toPrecision" | "toExponential" | "valueOf" => {
                Value::Builtin(format!("Number.{}", name))
            }
            _ => Value::Undefined,
        },
        Value::Bool(_) => match name {
            "toString" | "valueOf" => Value::Builtin(format!("Boolean.{}", name)),
            _ => Value::Undefined,
        },
        Value::Date(ms) => {
            // Own script-assigned properties shadow the natives.
            if let Some(v) = state.date_props.get(&(Rc::as_ptr(ms) as usize)).and_then(|m| m.get(name)) {
                return v.clone();
            }
            match name {
            "getTime" | "getFullYear" | "getYear" | "getMonth" | "getDate" | "getDay"
            | "getHours" | "getMinutes" | "getSeconds" | "getMilliseconds"
            | "getTimezoneOffset" | "getUTCFullYear" | "getUTCYear" | "getUTCMonth"
            | "getUTCDate" | "getUTCDay" | "getUTCHours" | "getUTCMinutes"
            | "getUTCSeconds" | "getUTCMilliseconds" | "setTime" | "setFullYear"
            | "setMonth" | "setDate" | "setHours" | "setMinutes" | "setSeconds"
            | "setMilliseconds" | "setUTCFullYear" | "setUTCMonth" | "setUTCDate"
            | "setUTCHours" | "setUTCMinutes" | "setUTCSeconds" | "setUTCMilliseconds"
            | "toString" | "toDateString" | "toTimeString" | "toUTCString" | "valueOf" => {
                Value::Builtin(format!("Date.{}", name))
            }
            "hasOwnProperty" | "addProperty" | "removeProperty" => {
                Value::Builtin(format!("Object.{}", name))
            }
            "constructor" => Value::Builtin("Date".to_string()),
            _ => Value::Undefined,
            }
        }
        Value::Builtin(id) => match name {
            "CASEINSENSITIVE" if id == "Array" => Value::Num(1.0),
            "DESCENDING" if id == "Array" => Value::Num(2.0),
            "UNIQUESORT" if id == "Array" => Value::Num(4.0),
            "RETURNINDEXEDARRAY" if id == "Array" => Value::Num(8.0),
            "NUMERIC" if id == "Array" => Value::Num(16.0),
            "fromCharCode" if id == "String" => Value::Builtin("String.fromCharCode".to_string()),
            "getLocal" | "getRemote" | "deleteAll" | "getDiskUsage" if id == "SharedObject" => {
                Value::Builtin(format!("SharedObject.{name}"))
            }
            "registerClass" if id == "Object" => Value::Builtin("Object.registerClass".to_string()),
            "addListener" | "removeListener" if id == "Selection" => {
                Value::Builtin(format!("Selection.{name}"))
            }
            "jsQuoteString" | "_jsQuoteString" | "call" | "_escapeXML" | "_unescapeXML" | "_toXML" | "_arrayToXML" | "_argumentsToXML" | "_objectToXML" | "_objectToAS" | "_arrayToAS" | "_callIn" | "_argumentsToAS" | "_toAS" | "_arrayToJS" | "_objectToJS" | "_toJS" | "_evalJS" | "_callOut" | "_initJS" | "_useSetReturnValueHack" | "_objectID" | "_addCallback" | "addCallback" if id == "flash.external.ExternalInterface" => {
                Value::Builtin(format!("flash.external.ExternalInterface.{name}"))
            }
            "available" if id == "flash.external.ExternalInterface" => Value::Bool(true),
            "prototype" if matches!(id.as_str(), "Array" | "String" | "Number" | "Boolean" | "Object" | "Function" | "Date" | "Error" | "EvalError" | "RangeError" | "ReferenceError" | "SyntaxError" | "TypeError" | "URIError" | "SharedObject" | "LocalConnection" | "LoadVars" | "Sound" | "XML" | "XMLNode" | "XMLSocket" | "NetConnection" | "NetStream" | "System" | "Key" | "Mouse" | "Stage" | "Selection" | "TextField" | "TextFormat" | "Color" | "MovieClip" | "Button" | "Sprite" | "Video" | "flash.geom.Matrix" | "flash.geom.Point" | "flash.filters.BlurFilter" | "flash.external.ExternalInterface") => {
                // Read-only path: reuse the cached prototype if
                // one was created (via `proto_for`), else return a
                // detached one (instance creation populates the cache).
                if let Some(p) = state.builtin_prototype_overrides.get(id) {
                    p.clone()
                } else if let Some(p) = state.prototypes.get(id) {
                    Value::Generic(Rc::clone(p))
                } else {
                    Value::Generic(Rc::new(RefCell::new(Avm1Object {
                        class: format!("{} prototype", id),
                        ..Default::default()
                    })))
                }
            }
            // All natives inherit Function.prototype.call/apply.
            "call" => Value::Builtin("Function.call".to_string()),
            "apply" => Value::Builtin("Function.apply".to_string()),
            "hasOwnProperty" | "addProperty" | "removeProperty" => {
                Value::Builtin(format!("Object.{name}"))
            }
            "toString" | "valueOf" => Value::Builtin(format!("Object.{name}")),
            _ => Value::Undefined,
        },
        Value::Builtin(id) if id == "Math" => match name {
            "PI" => Value::Num(std::f64::consts::PI),
            "E" => Value::Num(std::f64::consts::E),
            "LN2" => Value::Num(std::f64::consts::LN_2),
            "LN10" => Value::Num(std::f64::consts::LN_10),
            "LOG2E" => Value::Num(std::f64::consts::LOG2_E),
            "LOG10E" => Value::Num(std::f64::consts::LOG10_E),
            "SQRT1_2" => Value::Num((1.0f64 / 2.0).sqrt()),
            "SQRT2" => Value::Num(std::f64::consts::SQRT_2),
            "abs" | "acos" | "asin" | "atan" | "atan2" | "ceil" | "cos" | "exp" | "floor"
            | "log" | "max" | "min" | "pow" | "random" | "round" | "sin" | "sqrt" | "tan" => {
                Value::Builtin(format!("Math.{}", name))
            }
            _ => Value::Undefined,
        },
        Value::Object(idx) => {
            let v = object_member(state, *idx, name);
            if matches!(v, Value::Undefined) {
                match name {
                    "getBytesLoaded" | "getBytesTotal" | "removeMovieClip" => {
                        Value::Builtin(format!("MovieClip.{name}"))
                    }
                    _ => v,
                }
            } else {
                v
            }
        }
        Value::Function(f) => {
            if let Some(v) = f.props.borrow().get(name) {
                return v.clone();
            }
            // Accessors are invoked by `get_prop`; the raw layer
            // leaves them uninvoked (stored semantics).
            if name == "prototype" {
                let key = Rc::as_ptr(f) as usize;
                if let Some(p) = state.function_prototype_overrides.get(&key) {
                    if matches!(p, Value::Generic(_) | Value::Array(_)) {
                        return p.clone();
                    }
                }
                if let Some(p) = state.function_prototypes.get(&key) {
                    return Value::Generic(Rc::clone(p));
                }
                return Value::Generic(Rc::new(RefCell::new(Avm1Object {
                    class: "Function prototype".to_string(),
                    ..Default::default()
                })));
            }
            // AVM1 function objects have no `length` property.
            // Function.prototype only defines call/apply in Ruffle;
            // toString/valueOf etc. fall through to Object.prototype
            // via the `__proto__` data property on fn_proto.
            match name {
                "call" => Value::Builtin("Function.call".to_string()),
                "apply" => Value::Builtin("Function.apply".to_string()),
                "toString" | "valueOf" | "hasOwnProperty" | "addProperty" | "removeProperty" => {
                    Value::Builtin(format!("Object.{name}"))
                }
                _ => Value::Undefined,
            }
        }
        _ => Value::Undefined,
    }
}

/// Write an own property. Returns whether the write was handled.
/// Ruffle `parse_array_index`: parse a name as a `Wrapping<i32>`
/// (digit-by-digit wrapping accumulation, so arbitrarily large
/// integers wrap instead of failing). `None` for non-integers.
fn parse_array_index_i32(name: &str) -> Option<i32> {
    let digits = name.trim_start_matches(|c: char| c.is_ascii_whitespace());
    let (neg, digits) = match digits.strip_prefix('-') {
        Some(d) => (true, d),
        None => (false, digits),
    };
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    // Reject non-canonical spellings such as "01".
    if digits.len() > 1 && digits.starts_with('0') {
        return None;
    }
    let mut acc: i32 = 0;
    for b in digits.bytes() {
        acc = acc.wrapping_mul(10).wrapping_add((b - b'0') as i32);
    }
    Some(if neg { acc.wrapping_neg() } else { acc })
}

/// Record `key` in an array's first-insertion `key_order` (no-op if
/// already present, like `IndexMap` insertion of an existing key).
fn arr_key_insert(a: &mut Avm1Array, key: &str) {
    if !a.key_order.iter().any(|k| k == key) {
        a.key_order.push(key.to_string());
    }
}

/// Remove `key` from an array's `key_order` (`shift_remove`), along
/// with its attribute marks: Ruffle's delete+set creates a fresh
/// property with default attributes.
fn arr_key_remove(a: &mut Avm1Array, key: &str) {
    if a.dontdel.contains(key) {
        return;
    }
    a.key_order.retain(|k| k != key);
    a.nonenum.remove(key);
    a.readonly.remove(key);
}

/// Set an array element (Ruffle `set_data`): a no-op when the key
/// is read-only (`is_overwritable` is false).
fn arr_set_ro(a: &mut Avm1Array, idx: i64, v: Value) {
    if a.readonly.contains(&idx.to_string()) {
        return;
    }
    a.elems.insert(idx, v);
    arr_key_insert(a, &idx.to_string());
}

/// Delete an array element (Ruffle `delete_element`): a no-op when
/// the key is marked non-deletable. Returns the removed value.
fn arr_del(a: &mut Avm1Array, idx: i64) -> Option<Value> {
    let key = idx.to_string();
    if a.dontdel.contains(&key) {
        return None;
    }
    let removed = a.elems.remove(&idx);
    arr_key_remove(a, &key);
    removed
}

fn raw_set_prop(state: &mut AvmState, obj: &Value, name: &str, value: Value) -> bool {
    match obj {
        Value::Array(a) => {
            let mut a = a.borrow_mut();
            if name == "length" {
                let new_len = value.to_num() as i64;
                if new_len < 0 {
                    a.length = 0;
                } else {
                    a.elems.retain(|k, _| *k < new_len);
                    a.key_order.retain(|k| array_index_of(k).map(|i| i < new_len).unwrap_or(true));
                    a.length = new_len;
                }
                true
            } else if let Some(idx) = array_index_of(name) {
                if a.readonly.contains(name) {
                    return true;
                }
                a.elems.insert(idx, value);
                arr_key_insert(&mut a, name);
                // Ruffle `set_element`: if (index as i32) >= length
                // (as i32), length = index.wrapping_add(1).
                let idx_i32 = idx as i32;
                if idx_i32 >= a.length as i32 {
                    let old_len = a.length as i32;
                    let new_len = idx_i32.wrapping_add(1);
                    // Ruffle `set_length` deletes elements in
                    // [max(0, new_len), old_len) only.
                    let lo = new_len.max(0);
                    a.elems.retain(|k, _| {
                        let ki = *k as i32;
                        !(lo <= ki && ki < old_len)
                    });
                    a.key_order.retain(|k| {
                        array_index_of(k).map(|i| {
                            let ki = i as i32;
                            !(lo <= ki && ki < old_len)
                        }).unwrap_or(true)
                    });
                    a.length = new_len as i64;
                }
                true
            } else if a.readonly.contains(name) {
                true
            } else {
                if !a.props.contains_key(name) {
                    a.order.push(name.to_string());
                }
                arr_key_insert(&mut a, name);
                a.props.insert(name.to_string(), value);
                // An integer key too large for the i64 element map
                // still updates `length` via the wrapped i32 index.
                if array_index_of(name).is_none() {
                    if let Some(idx_i32) = parse_array_index_i32(name) {
                        if idx_i32 >= a.length as i32 {
                            let old_len = a.length as i32;
                            let new_len = idx_i32.wrapping_add(1);
                            let lo = new_len.max(0);
                            a.elems.retain(|k, _| {
                                let ki = *k as i32;
                                !(lo <= ki && ki < old_len)
                            });
                            a.key_order.retain(|k| {
                                array_index_of(k).map(|i| {
                                    let ki = i as i32;
                                    !(lo <= ki && ki < old_len)
                                }).unwrap_or(true)
                            });
                            a.length = new_len as i64;
                        }
                    }
                }
                true
            }
        }
        Value::Generic(o) => {
            let mut o = o.borrow_mut();
            if name == "__proto__" {
                o.proto = match value {
                    v @ (Value::Generic(_) | Value::Array(_)) => Some(v),
                    _ => None,
                };
                true
            } else if o.is_array && name == "length" {
                // Native-array length semantics on an upgraded
                // plain object.
                let new_len = value.to_num() as i64;
                if new_len < 0 {
                    o.props.insert("length".to_string(), Value::Num(0.0));
                } else {
                    o.props.retain(|k, _| array_index_of(k).map(|i| i < new_len).unwrap_or(true));
                    o.order.retain(|k| array_index_of(k).map(|i| i < new_len).unwrap_or(true));
                    o.props.insert("length".to_string(), Value::Num(new_len as f64));
                }
                true
            } else if o.is_array && array_index_of(name).is_some() {
                let idx = array_index_of(name).unwrap();
                if !o.props.contains_key(name) {
                    o.order.push(name.to_string());
                }
                o.props.insert(name.to_string(), value);
                let cur = o.props.get("length").and_then(|v| if let Value::Num(n) = v { Some(*n as i64) } else { None }).unwrap_or(0);
                if (idx as i32) >= (cur as i32) {
                    let new_len = (idx as i32).wrapping_add(1) as i64;
                    o.props.insert("length".to_string(), Value::Num(new_len as f64));
                }
                true
            } else if o.readonly.contains(name) {
                true
            } else {
                if o.class == "Global" {
                    state.globals.insert(name.to_string(), value.clone());
                }
                if !o.props.contains_key(name) {
                    o.order.push(name.to_string());
                }
                o.props.insert(name.to_string(), value);
                true
            }
        }
        Value::Object(idx) => {
            set_object_member(state, *idx, name, value);
            true
        }
        _ => false,
    }
}

impl<'a> Interp<'a> {
    fn jump(&mut self, offset: i16) {
        let next = (self.pc as isize) + (offset as isize);
        if next >= 0 {
            self.pc = next as usize;
        }
    }

    fn current_target(&self) -> Option<String> {
        self.target_stack.last().cloned().flatten()
    }

    /// Run a nested action block (With / Try bodies) sharing display and
    /// state. Returns (return value, thrown value, resulting locals).
    fn run_sub(&mut self, code: &[u8], extra_scope: Option<Value>) -> (Option<Value>, Option<Value>, HashMap<String, Value>) {
        let mut with_scope = self.with_scope.clone();
        if let Some(scope) = extra_scope {
            with_scope.push(scope);
        }
        let mut child = Interp {
            display: self.display,
            state: &mut *self.state,
            tid: self.tid,
            code,
            pc: 0,
            stack: Vec::new(),
            constants: self.constants.clone(),
            regs: self.regs.clone(),
            target_stack: self.target_stack.clone(),
            with_scope,
            locals: self.locals.clone(),
            this_value: self.this_value.clone(),
            callee: self.callee.clone(),
            in_function: self.in_function,
            base_clip: self.base_clip,
            method_call: self.method_call,
            next_call_depth: 0,
            next_is_new: false,
            thrown: None,
            thrown_uncatchable: false,
            rng_state: self.rng_state,
            frames: Vec::new(),
            frame_time: self.frame_time,
            guard: 0,
            return_value: None,
        };
        let _ = child.run();
        let ret = child.return_value.take();
        let mut thrown = child.thrown.take();
        let locals = std::mem::take(&mut child.locals);
        let rng_state = child.rng_state;
        let uncatchable = child.thrown_uncatchable;
        drop(child);
        if uncatchable {
            self.state.recursion_error = true;
        }
        // A nested call on the final opcode may have set
        // `pending_throw` after the loop exited.
        if thrown.is_none() {
            thrown = self.state.pending_throw.take();
        }
        self.rng_state = rng_state;
        (ret, thrown, locals)
    }

    fn swf_version(&self) -> u8 {
        self.state.swf_version
    }

    fn function_proto(&mut self, function: &Rc<Avm1Function>) -> Rc<RefCell<Avm1Object>> {
        let key = Rc::as_ptr(function) as usize;
        if let Some(p) = self.state.function_prototypes.get(&key) {
            return Rc::clone(p);
        }
        let proto = Rc::new(RefCell::new(Avm1Object {
            class: "Function prototype".to_string(),
            ..Default::default()
        }));
        self.state.function_prototypes.insert(key, Rc::clone(&proto));
        proto
    }

    /// Property read with `addProperty` accessors and `prototype`
    /// handling for functions/constructors.
    /// Own-property read (Ruffle `get_local_stored`): no prototype
    /// walk, and accessors are NOT invoked (their stored data is
    /// undefined). Used by `sortOn`.
    fn get_own_prop(&mut self, obj: &Value, name: &str) -> Value {
        match obj {
            Value::Generic(o) => {
                let o = o.borrow();
                if let Some(w) = o.wrapped.clone() {
                    drop(o);
                    return raw_get_prop(&*self.state, &w, name);
                }
                o.props.get(name).cloned().unwrap_or(Value::Undefined)
            }
            Value::Array(a) => {
                let a = a.borrow();
                if let Some(idx) = array_index_of(name) {
                    return a.elems.get(&idx).cloned().unwrap_or(Value::Undefined);
                }
                a.props.get(name).cloned().unwrap_or(Value::Undefined)
            }
            Value::Object(idx) => self.state.object_props.get(idx).and_then(|m| m.get(name)).cloned().unwrap_or(Value::Undefined),
            Value::Date(ms) => self.state.date_props.get(&(Rc::as_ptr(ms) as usize)).and_then(|m| m.get(name)).cloned().unwrap_or(Value::Undefined),
            _ => Value::Undefined,
        }
    }

    fn get_prop(&mut self, obj: &Value, name: &str) -> Value {
        // Accessors first (own object only).
        let getter: Option<Value> = match obj {
            Value::Function(f) => f.accessors.borrow().get(name).and_then(|(g, _)| g.clone()),
            Value::Generic(o) => o.borrow().accessors.get(name).and_then(|(g, _)| g.clone()),
            Value::Array(a) => a.borrow().accessors.get(name).and_then(|(g, _)| g.clone()),
            Value::Object(idx) => self.state.object_accessors.get(idx).and_then(|m| m.get(name)).and_then(|(g, _)| g.clone()),
            Value::Builtin(id) => self.state.builtin_accessors.get(id).and_then(|m| m.get(name)).and_then(|(g, _)| g.clone()),
            _ => None,
        };
        if let Some(getter) = getter {
            if self.enter_prop_recursion(name) {
                let r = self.call_value(&getter, obj.clone(), Vec::new());
                self.leave_prop_recursion(name);
                return r;
            }
            // Property recursion limit: fall through to plain lookup.
        }
        // XML / XMLNode tree properties.
        if let Some(v) = self.xml_get_prop(obj, name) {
            return v;
        }
        // Display-object native properties (MovieClip).
        if let Value::Object(idx) = obj {
            if let Some(o) = self.display.objects.get(*idx) {
                let tid_of = o.thread;
                let thread_of = |t: usize| self.display.threads.get(t).and_then(|x| x.as_ref());
                match name {
                    "_currentframe" => {
                        if let Some(tid) = tid_of {
                            return Value::Num((thread_of(tid).map(|t| t.cur_frame).unwrap_or(-1) + 1) as f64);
                        }
                    }
                    "_totalframes" => {
                        if let Some(tid) = tid_of {
                            return Value::Num(thread_of(tid).map(|t| t.num_frames).unwrap_or(0) as f64);
                        }
                    }
                    "_x" => return Value::Num(o.xform.mat.tx as f64 / 20.0),
                    "_y" => return Value::Num(o.xform.mat.ty as f64 / 20.0),
                    "_xscale" => return Value::Num(o.xform.mat.a as f64 / 65536.0 * 100.0),
                    "_yscale" => return Value::Num(o.xform.mat.d as f64 / 65536.0 * 100.0),
                    "_rotation" => {
                        let (a, c) = (o.xform.mat.a as f64 / 65536.0, o.xform.mat.c as f64 / 65536.0);
                        return Value::Num(c.atan2(a).to_degrees());
                    }
                    "_alpha" => return Value::Num(o.xform.cxform.aa as f64 / 256.0 * 100.0),
                    "_visible" => return Value::Bool(o.visible),
                    "_name" => return Value::Str(o.name.clone().unwrap_or_default()),
                    "_parent" => {
                        if let Some(p) = o.parent {
                            if p == self.display.root {
                                if let Some(rtid) = root_thread_id(self.display) {
                                    if let Some(r) = thread_of(rtid).and_then(|t| t.root_object) {
                                        return Value::Object(r);
                                    }
                                }
                            }
                            return Value::Object(p);
                        }
                    }
                    "_root" => {
                        if let Some(rtid) = root_thread_id(self.display) {
                            if let Some(r) = thread_of(rtid).and_then(|t| t.root_object) {
                                return Value::Object(r);
                            }
                        }
                    }
                    "_target" => return Value::Str(object_path(self.display, *idx)),
                    "_width" => return Value::Num((o.dev_bounds.xmax - o.dev_bounds.xmin) as f64 / 20.0),
                    "_height" => return Value::Num((o.dev_bounds.ymax - o.dev_bounds.ymin) as f64 / 20.0),
                    "_framesloaded" => {
                        if let Some(tid) = tid_of {
                            return Value::Num((thread_of(tid).map(|t| t.cur_frame).unwrap_or(-1) + 1) as f64);
                        }
                    }
                    _ => {}
                }
            }
        }
        // `_global.foo` (via member access) reads from the global table.
        if let Value::Generic(o) = obj {
            if o.borrow().class == "Global" {
                if let Some(v) = self.state.globals.get(name) {
                    let hidden = prop_version_hidden(self.state.swf_version, o.borrow().version_flags.get(name).copied().unwrap_or(0));
                    if !hidden {
                        return v.clone();
                    }
                }
            }
        }
        if name == "prototype" {
            if let Value::Function(f) = obj {
                if let Some(p) = self.state.function_prototype_overrides.get(&(Rc::as_ptr(f) as usize)) {
                    return p.clone();
                }
                return Value::Generic(self.function_proto(f));
            }
            if let Value::Builtin(id) = obj {
                if is_array_ctor_name(id)
                    || matches!(id.as_str(), "String" | "Number" | "Boolean" | "Object" | "Function" | "Date" | "Error" | "EvalError" | "RangeError" | "ReferenceError" | "SyntaxError" | "TypeError" | "URIError" | "SharedObject" | "LocalConnection" | "LoadVars" | "Sound" | "XML" | "XMLNode" | "XMLSocket" | "NetConnection" | "NetStream" | "System" | "Key" | "Mouse" | "Stage" | "Selection" | "TextField" | "TextFormat" | "Color" | "MovieClip" | "Button" | "Sprite" | "Video" | "flash.geom.Matrix" | "flash.geom.Point" | "flash.filters.BlurFilter" | "flash.external.ExternalInterface")
                {
                    return Value::Generic(self.state.proto_for(id));
                }
                return Value::Undefined;
            }
        }
        let v = raw_get_prop(&*self.state, obj, name);
        if matches!(v, Value::Undefined) {
            // Display objects resolve bare member names through their
            // thread variables, then the global table (Ruffle scope
            // chain), e.g. `this.Array` inside a CallFunction preload.
            if let Value::Object(idx) = obj {
                if let Some(child) = find_child_named(self.display, *idx, name) {
                    return Value::Object(child);
                }
                if let Some(otid) = self.display.objects.get(*idx).and_then(|o| o.thread.or(o.owner_thread)) {
                    if let Some(v) = self.state.thread_vars.get(&otid).and_then(|m| m.get(name)) {
                        return v.clone();
                    }
                }
                if let Some(v) = self.state.globals.get(name) {
                    return v.clone();
                }
            }
        }
        v
    }

    fn set_prop(&mut self, obj: &Value, name: &str, value: Value) -> bool {
        if let Some(r) = self.xml_set_prop(obj, name, value.clone()) {
            return r;
        }
        if name == "prototype" {
            if let Value::Function(f) = obj {
                self.state
                    .function_prototype_overrides
                    .insert(Rc::as_ptr(f) as usize, value);
                return true;
            }
            if let Value::Builtin(id) = obj {
                self.state.builtin_prototype_overrides.insert(id.clone(), value);
                return true;
            }
        }
        let setter: Option<Value> = match obj {
            Value::Function(f) => f.accessors.borrow().get(name).and_then(|(_, s)| s.clone()),
            Value::Generic(o) => o.borrow().accessors.get(name).and_then(|(_, s)| s.clone()),
            Value::Array(a) => a.borrow().accessors.get(name).and_then(|(_, s)| s.clone()),
            Value::Object(idx) => self.state.object_accessors.get(idx).and_then(|m| m.get(name)).and_then(|(_, s)| s.clone()),
            Value::Builtin(id) => self.state.builtin_accessors.get(id).and_then(|m| m.get(name)).and_then(|(_, s)| s.clone()),
            _ => None,
        };
        if let Value::Function(f) = obj {
            f.props.borrow_mut().insert(name.to_string(), value);
            return true;
        }
        if let Some(setter) = setter {
            if self.enter_prop_recursion(name) {
                self.call_value(&setter, obj.clone(), vec![value]);
                self.leave_prop_recursion(name);
                return true;
            }
            // Property recursion limit: fall through to plain store.
        }
        if let Value::Date(ms) = obj {
            self.state.date_props.entry(Rc::as_ptr(ms) as usize).or_default().insert(name.to_string(), value);
            return true;
        }
        raw_set_prop(&mut *self.state, obj, name, value)
    }

    fn delete_prop(&mut self, obj: &Value, name: &str) -> bool {
        match obj {
            Value::Generic(o) => {
                let is_global = o.borrow().class == "Global";
                let mut o = o.borrow_mut();
                if o.dontdel.contains(name) {
                    return false;
                }
                let removed = o.props.remove(name).is_some() || o.accessors.remove(name).is_some();
                drop(o);
                if is_global {
                    self.state.globals.remove(name);
                }
                removed
            }
            Value::Array(a) => {
                let mut a = a.borrow_mut();
                if a.dontdel.contains(name) {
                    return false;
                }
                if let Some(idx) = array_index_of(name) {
                    let removed = a.elems.remove(&idx).is_some();
                    arr_key_remove(&mut a, name);
                    removed
                } else {
                    let removed = a.props.remove(name).is_some() || a.accessors.remove(name).is_some();
                    if removed {
                        arr_key_remove(&mut a, name);
                    }
                    removed
                }
            }
            Value::Object(idx) => {
                if let Some(props) = self.state.object_props.get_mut(idx) {
                    props.remove(name).is_some()
                } else {
                    false
                }
            }
            Value::Function(f) => f.props.borrow_mut().remove(name).is_some(),
            _ => false,
        }
    }

    /// Get a variable honoring locals and `with` scopes first.
    fn interp_get_var(&mut self, name: &str) -> Value {
        // Locals include function params and Try catch bindings;
        // at top level they are normally empty except for catch.
        if let Some(v) = self.locals.get(name) {
            return v.clone();
        }
        if name == "this" {
            if self.in_function {
                return self.this_value.clone();
            }
            // Top-level `this` is the executing clip.
            if let Some(root) = self.display.threads.get(self.tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object) {
                return Value::Object(root);
            }
        }
        let scopes: Vec<Value> = self.with_scope.clone();
        for scope in scopes.iter().rev() {
            let v = self.get_prop(scope, name);
            if !matches!(v, Value::Undefined) {
                return v;
            }
        }
        // Base-clip scope (Ruffle): only the defining clip itself,
        // and only while it is still on stage. When it is alive the
        // scope chain is [base_clip] only, so caller thread vars are
        // skipped; when removed, fall through to the caller's chain.
        let mut skip_thread_vars = false;
        if let Some(clip) = self.base_clip {
            if self.display.objects.get(clip).map(|o| o.alive).unwrap_or(false) {
                let v = self.get_prop(&Value::Object(clip), name);
                if !matches!(v, Value::Undefined) {
                    return v;
                }
                skip_thread_vars = true;
            }
        }
        // A CallMethod receiver (display object) enters the scope
        // chain once the base clip is gone.
        if self.method_call {
            if let Value::Object(idx) = &self.this_value {
                let v = self.get_prop(&Value::Object(*idx), name);
                if !matches!(v, Value::Undefined) {
                    return v;
                }
            }
        }
        if !skip_thread_vars {
            let v = get_var(self.display, &*self.state, self.tid, name);
            if !matches!(v, Value::Undefined) {
                return v;
            }
        }
        // Bare names fall back to the global object's prototype chain
        // (e.g. `hasOwnProperty`, `toString` via Object.prototype).
        if let Some(global) = self.state.global_object.as_ref().cloned() {
            let v = self.get_prop(&Value::Generic(global), name);
            if !matches!(v, Value::Undefined) {
                return v;
            }
        }
        Value::Undefined
    }

    fn interp_set_var(&mut self, name: &str, value: Value) {
        if self.in_function && self.locals.contains_key(name) {
            self.locals.insert(name.to_string(), value);
            return;
        }
        if let Some(scope) = self.with_scope.last().cloned() {
            if matches!(scope, Value::Generic(_) | Value::Array(_) | Value::Object(_)) {
                // Only redirect when the scope actually has the name;
                // otherwise fall through to thread variables.
                let exists = !matches!(self.get_prop(&scope, name), Value::Undefined);
                if exists || !self.in_function {
                    let _ = self.set_prop(&scope, name, value);
                    return;
                }
            }
        }
        // A plain variable write resolves through the scope chain:
        // an accessor on the thread's root clip (e.g. installed by
        // `addProperty`) invokes its setter instead of a plain store.
        if let Some(root_obj) = self.display.threads.get(self.tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object) {
            if let Some((_, setter)) = self.state.object_accessors.get(&root_obj).and_then(|m| m.get(name)).cloned() {
                if let Some(setter) = setter {
                    if self.enter_prop_recursion(name) {
                        self.call_value(&setter, Value::Object(root_obj), vec![value]);
                        self.leave_prop_recursion(name);
                        return;
                    }
                    // Property recursion limit: fall through to plain store.
                }
            }
        }
        set_var(self.display, &mut *self.state, self.tid, name, value);
    }

    /// Prototype depth at which `name` is found on `object`
    /// (0 = own property); used for Ruffle `call_method`'s
    /// `depth.max(1)` passed to the callee's `super`.
    fn proto_depth_of(&self, object: &Value, name: &str) -> u8 {
        let mut cur = object.clone();
        let mut depth = 0u8;
        loop {
            let found = match &cur {
                Value::Generic(o) => o.borrow().props.contains_key(name),
                Value::Array(a) => a.borrow().props.contains_key(name),
                _ => false,
            };
            if found { return depth; }
            cur = match &cur {
                Value::Generic(o) => o.borrow().proto.clone().unwrap_or(Value::Undefined),
                Value::Array(a) => a.borrow().proto.clone().unwrap_or(Value::Undefined),
                _ => return 0,
            };
            if matches!(cur, Value::Undefined) { return 0; }
            depth = depth.saturating_add(1);
            if depth > 32 { return depth; }
        }
    }

    /// Enter an accessor invocation for `name`; returns false when
    /// the per-property recursion limit (65) is reached.
    fn enter_prop_recursion(&mut self, name: &str) -> bool {
        let e = self.state.prop_recursion.entry(name.to_string()).or_insert(0);
        if *e >= 65 {
            return false;
        }
        *e += 1;
        true
    }

    fn leave_prop_recursion(&mut self, name: &str) {
        if let Some(e) = self.state.prop_recursion.get_mut(name) {
            *e = e.saturating_sub(1);
        }
    }

    fn primitive_as_number(&self, v: &Value) -> f64 {
        match v {
            Value::Undefined => if self.swf_version() < 7 { 0.0 } else { f64::NAN },
            Value::Null => if self.swf_version() < 7 { 0.0 } else { f64::NAN },
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            Value::Num(n) => *n,
            Value::Str(s) => parse_avm1_number(s, self.swf_version()),
            _ => f64::NAN,
        }
    }

    /// Unwrap a native primitive wrapper (`Object('x')` etc.) to
    /// its primitive; other values pass through unchanged.
    fn unwrap_wrapped(&self, v: &Value) -> Value {
        if let Value::Generic(o) = v {
            if let Some(w) = o.borrow().wrapped.clone() {
                return w;
            }
        }
        v.clone()
    }

    fn to_num(&mut self, v: &Value) -> f64 {
        let v = self.unwrap_wrapped(v);
        if v.is_primitive() {
            return self.primitive_as_number(&v);
        }
        if self.state.call_depth >= 32 {
            return f64::NAN;
        }
        // Objects: valueOf only (number hint), then primitive conversion.
        let vo = self.get_prop(&v, "valueOf");
        if matches!(vo, Value::Function(_) | Value::Builtin(_)) {
            let prim = self.call_value(&vo, v.clone(), Vec::new());
            if prim.is_primitive() {
                return self.primitive_as_number(&prim);
            }
        }
        f64::NAN
    }

    fn coerce_string(&mut self, v: &Value) -> String {
        let v = self.unwrap_wrapped(v);
        // Ruffle's global object has no usable `toString`.
        if let Value::Generic(o) = &v {
            if o.borrow().class == "Global" {
                return "[type Object]".to_string();
            }
        }
        match &v {
            Value::Undefined => {
                if self.swf_version() < 7 {
                    String::new()
                } else {
                    "undefined".to_string()
                }
            }
            Value::Null => "null".to_string(),
            // SWF < 5 prints booleans as 1/0 at top level, but
            // inside functions as true/false (observed in
            // `swf4_function_calls`).
            Value::Bool(b) if self.swf_version() < 5 && !self.in_function => {
                (if *b { "1" } else { "0" }).to_string()
            }
            Value::Bool(b) => (if *b { "true" } else { "false" }).to_string(),
            Value::Num(n) => format_avm1_number(*n, self.swf_version()),
            Value::Str(s) => s.clone(),
            Value::Object(idx) => object_path(self.display, *idx),
            _ => {
                if self.state.call_depth >= 32 {
                    return "[type Object]".to_string();
                }
                let ts = self.get_prop(&v, "toString");
                if matches!(ts, Value::Function(_) | Value::Builtin(_)) {
                    let prim = self.call_value(&ts, v.clone(), Vec::new());

                    if let Value::Str(s) = prim {
                        return s;
                    }
                    // Non-string toString results fall back to the
                    // type tag (Ruffle `coerce_to_string`).
                }
                if matches!(v, Value::Function(_) | Value::Builtin(_)) {
                    "[type Function]".to_string()
                } else {
                    "[type Object]".to_string()
                }
            }
        }
    }

    fn to_bool(&self, v: &Value) -> bool {
        let v = self.unwrap_wrapped(v);
        match &v {
            Value::Bool(b) => *b,
            Value::Num(n) => !n.is_nan() && *n != 0.0,
            Value::Str(s) => {
                if self.swf_version() >= 7 {
                    !s.is_empty()
                } else {
                    let num = parse_avm1_number(s, self.swf_version());
                    !num.is_nan() && num != 0.0
                }
            }
            Value::Undefined | Value::Null => false,
            _ => true,
        }
    }

    fn to_int32(&mut self, v: &Value) -> i32 {
        let n = self.to_num(v);
        if n.is_nan() || n.is_infinite() {
            return 0;
        }
        let n = n.trunc();
        // Wrap modulo 2^32 into the signed range.
        let m = ((n % 4294967296.0) + 4294967296.0) % 4294967296.0;
        if m >= 2147483648.0 {
            (m - 4294967296.0) as i32
        } else {
            m as i32
        }
    }

    /// ToPrimitive with number hint: valueOf only (Ruffle
    /// `to_primitive_num`). Returns the original value if valueOf
    /// yields a non-primitive.
    fn to_primitive_num(&mut self, v: &Value) -> Value {
        let v = self.unwrap_wrapped(v);
        if v.is_primitive() {
            return v;
        }
        if self.state.call_depth >= 32 {
            return v.clone();
        }
        let f = self.get_prop(&v, "valueOf");
        // Ruffle `call_method` yields Undefined when the stored
        // value is not a function (or is a non-function object).
        if matches!(f, Value::Function(_) | Value::Builtin(_)) {
            return self.call_value(&f, v.clone(), Vec::new());
        }
        Value::Undefined
    }

    /// ECMA-262 Abstract Relational Comparison (Ruffle
    /// `abstract_lt`): valueOf both operands; object results are
    /// false; both strings compare lexicographically; otherwise
    /// numeric, with NaN yielding Undefined.
    fn abstract_lt(&mut self, a: &Value, b: &Value) -> Value {
        let pa = self.to_primitive_num(a);
        if matches!(pa, Value::Generic(_) | Value::Array(_) | Value::Date(_)) {
            return Value::Bool(false);
        }
        let pb = self.to_primitive_num(b);
        if matches!(pb, Value::Generic(_) | Value::Array(_) | Value::Date(_)) {
            return Value::Bool(false);
        }
        match (&pa, &pb) {
            (Value::Str(x), Value::Str(y)) => Value::Bool(x < y),
            _ => {
                let (na, nb) = (self.to_num(&pa), self.to_num(&pb));
                if na.is_nan() || nb.is_nan() {
                    Value::Undefined
                } else {
                    Value::Bool(na < nb)
                }
            }
        }
    }

    /// ToPrimitive with no hint (Add2): valueOf first, Date uses
    /// toString in SWF > 5. Returns the original object if the
    /// coercion does not yield a primitive.
    fn to_primitive(&mut self, v: &Value) -> Value {
        let v = self.unwrap_wrapped(v);
        if v.is_primitive() {
            return v;
        }
        if self.state.call_depth >= 32 {
            return v.clone();
        }
        let method = if matches!(v, Value::Date(_)) && self.swf_version() > 5 {
            "toString"
        } else {
            "valueOf"
        };
        let f = self.get_prop(&v, method);
        // Ruffle `call_method` yields Undefined when the stored
        // value is not a function (e.g. explicitly undefined, or
        // a plain object); Undefined is a primitive, so it is
        // returned rather than falling back to the object.
        if matches!(f, Value::Function(_) | Value::Builtin(_)) {
            let prim = self.call_value(&f, v.clone(), Vec::new());
            if prim.is_primitive() {
                return prim;
            }
            if matches!(v, Value::Object(_)) && matches!(prim, Value::Undefined) {
                // MovieClip: a valueOf yielding Undefined falls
                // back to the clip's path string.
                return Value::Str(self.coerce_string(&v));
            }
        } else if matches!(v, Value::Object(_)) {
            // Display objects have no `valueOf` in the property
            // table; their primitive form is the path string.
            return Value::Str(self.coerce_string(&v));
        } else {
            return Value::Undefined;
        }
        v.clone()
    }

    fn call_value(&mut self, func: &Value, this: Value, args: Vec<Value>) -> Value {
        match func {
            Value::Function(f) => {
                let f = Rc::clone(f);
                let ft = self.frame_time;
                let mc = self.method_call;
                let proto_depth = std::mem::take(&mut self.next_call_depth);
                let is_new = std::mem::take(&mut self.next_is_new);
                // Top-level `this` is the executing clip.
                let caller_this = if matches!(self.this_value, Value::Undefined) && !self.in_function {
                    self.display.threads.get(self.tid).and_then(|t| t.as_ref()).and_then(|t| t.root_object).map(Value::Object).unwrap_or(Value::Undefined)
                } else {
                    self.this_value.clone()
                };
                call_avm1_function(self.display, &mut *self.state, self.tid, f, args, ft, this, mc, caller_this, proto_depth, is_new)
            }
            Value::Builtin(id) => {
                if self.state.call_depth >= 64 {
                    return Value::Undefined;
                }
                self.state.call_depth += 1;
                let id = id.clone();
                let result = self.call_builtin(&id, this, args);
                self.state.call_depth -= 1;
                result
            }
            _ => Value::Undefined,
        }
    }

    fn construct_value(&mut self, ctor: &Value, args: Vec<Value>) -> Value {
        self.construct_value_is_new(ctor, args, true)
    }

    fn construct_value_is_new(&mut self, ctor: &Value, args: Vec<Value>, is_new: bool) -> Value {
        match ctor {
            Value::Builtin(id) => {
                let id = id.clone();
                match id.as_str() {
                    "Array" => {
                        // `new` binds to the invoked constructor;
                        // a plain call uses the current global Array.
                        let arr = if is_new {
                            make_array_for(&mut *self.state, Some(ctor.clone()), false)
                        } else {
                            make_array(&mut *self.state)
                        };
                        if args.len() == 1 {
                            // Only a Number argument sets the length
                            // (clamped to i32, negatives included);
                            // any other single argument is an element.
                            if let Value::Num(n) = &args[0] {
                                let clamped = if n.is_nan() || n.is_infinite() { 0 } else if *n > i32::MAX as f64 { i32::MAX } else if *n < i32::MIN as f64 { i32::MIN } else { n.trunc() as i32 };
                                arr.borrow_mut().length = clamped as i64;
                            } else {
                                arr.borrow_mut().elems.insert(0, args[0].clone());
                                arr_key_insert(&mut arr.borrow_mut(), "0");
                                arr.borrow_mut().length = 1;
                            }
                        } else {
                            let mut a = arr.borrow_mut();
                            for (i, v) in args.iter().enumerate() {
                                arr_key_insert(&mut a, &(i as i64).to_string());
                                a.elems.insert(i as i64, v.clone());
                            }
                            a.length = args.len() as i64;
                        }
                        Value::Array(arr)
                    }
                    "String" => {
                        let s = if args.is_empty() {
                            String::new()
                        } else {
                            self.coerce_string(&args[0])
                        };
                        if is_new {
                            // `new String()` yields a String
                            // object (own `length`), plain
                            // `String()` a primitive.
                            let mut w = make_generic(&mut *self.state, "String");
                            w.borrow_mut().wrapped = Some(Value::Str(s));
                            Value::Generic(w)
                        } else {
                            Value::Str(s)
                        }
                    }
                    "Number" => Value::Num(if args.is_empty() {
                        0.0
                    } else {
                        self.to_num(&args[0])
                    }),
                    "Boolean" => Value::Bool(if args.is_empty() {
                        false
                    } else {
                        self.to_bool(&args[0])
                    }),
                    "Object" => {
                        if let Some(first) = args.first() {
                            if matches!(first, Value::Generic(_) | Value::Array(_) | Value::Date(_) | Value::Object(_) | Value::Function(_) | Value::Builtin(_)) {
                                return first.clone();
                            }
                            // Primitive wrappers: `Object('x')`,
                            // `Object(1)`, `Object(true)`.
                            if matches!(first, Value::Str(_) | Value::Num(_) | Value::Bool(_)) {
                                let proto_name = match first {
                                    Value::Str(_) => "String",
                                    Value::Num(_) => "Number",
                                    _ => "Boolean",
                                };
                                let mut w = make_generic(&mut *self.state, proto_name);
                                w.borrow_mut().wrapped = Some(first.clone());
                                return Value::Generic(w);
                            }
                        }
                        if !is_new && args.first().map(|a| matches!(a, Value::Undefined | Value::Null)).unwrap_or(true) {
                            // Plain `Object()` / `Object(undefined)` /
                            // `Object(null)`: prototypeless bare object.
                            return Value::Generic(Rc::new(RefCell::new(Avm1Object {
                                proto: None,
                                ..Default::default()
                            })));
                        }
                        Value::Generic(make_generic(&mut *self.state, "Object"))
                    }
                    "Date" => Value::Date(Rc::new(self.date_from_args(&args))),
                    "Function" => {
                        // Ruffle `constructor`: `Function(arg)` returns
                        // `arg` if present, else the constructor itself.
                        // Plain `Function()` instead returns a bare
                        // prototypeless object (Ruffle `function`).
                        if let Some(first) = args.first() {
                            first.clone()
                        } else if is_new {
                            Value::Builtin("Function".to_string())
                        } else {
                            Value::Generic(Rc::new(RefCell::new(Avm1Object {
                                proto: None,
                                ..Default::default()
                            })))
                        }
                    }
                    _ if is_array_ctor_name(&id) => Value::Generic(make_generic(&mut *self.state, &id)),
                    "flash.geom.Matrix" => {
                        let inst = Value::Generic(Rc::new(RefCell::new(Avm1Object {
                            proto: Some(Value::Generic(self.state.proto_for("flash.geom.Matrix"))),
                            class: "flash.geom.Matrix".to_string(),
                            ..Default::default()
                        })));
                        self.matrix_ctor(&inst, &args);
                        inst
                    }
                    "flash.geom.Point" => {
                        let inst = Value::Generic(Rc::new(RefCell::new(Avm1Object {
                            proto: Some(Value::Generic(self.state.proto_for("flash.geom.Point"))),
                            class: "flash.geom.Point".to_string(),
                            ..Default::default()
                        })));
                        self.point_ctor(&inst, &args);
                        inst
                    }
                    "flash.filters.BlurFilter" => {
                        // Ruffle `BlurFilter.as`: defaults blurX=4,
                        // blurY=4, strength=8; numeric args fill
                        // blurX, blurY, strength in order.
                        let inst = Value::Generic(Rc::new(RefCell::new(Avm1Object {
                            proto: Some(Value::Generic(self.state.proto_for("flash.filters.BlurFilter"))),
                            class: "flash.filters.BlurFilter".to_string(),
                            ..Default::default()
                        })));
                        if let Value::Generic(o) = &inst {
                            let mut o = o.borrow_mut();
                            for (i, (key, def)) in [("blurX", 4.0), ("blurY", 4.0), ("strength", 8.0)].iter().enumerate() {
                                let v = args.get(i).map(|a| self.to_num(a)).unwrap_or(*def);
                                o.props.insert(key.to_string(), Value::Num(v));
                                o.order.push(key.to_string());
                            }
                        }
                        inst
                    }
                    "LoadVars" => Value::Generic(make_generic(&mut *self.state, "LoadVars")),
                    "LocalConnection" => Value::Generic(make_generic(&mut *self.state, "LocalConnection")),
                    "SharedObject" => Value::Generic(make_generic(&mut *self.state, "SharedObject")),
                    "XML" => {
                        let proto = match self.state.builtin_prototype_overrides.get("XML") {
                            Some(p) if matches!(p, Value::Generic(_) | Value::Array(_)) => p.clone(),
                            _ => Value::Generic(self.state.proto_for("XML")),
                        };
                        let o = Rc::new(RefCell::new(Avm1Object {
                            proto: Some(proto),
                            class: "XML".to_string(),
                            ..Default::default()
                        }));
                        {
                            let mut o = o.borrow_mut();
                            o.props.insert("_xml_initialized".to_string(), Value::Bool(true));
                            o.order.push("_xml_initialized".to_string());
                        }
                        if let Some(first) = args.first() {
                            let s = self.coerce_string(first);
                            {
                                let mut o = o.borrow_mut();
                                o.props.insert("_xml_string".to_string(), Value::Str(s.clone()));
                                o.order.push("_xml_string".to_string());
                            }
                            let ignore_white = self.xml_ignore_white(&Value::Generic(o.clone()));
                            let (root, doc_children, status, xml_decl, doctype) = self.xml_parse(&s, ignore_white);
                            self.xml_attach_doc(&Value::Generic(o.clone()), root, doc_children, status, xml_decl, doctype);
                        }
                        self.xml_install_lazy(&Value::Generic(o.clone()));
                        Value::Generic(o)
                    }
                    "XMLNode" => {
                        // Ruffle: new XMLNode(type, value); with fewer
                        // than 2 args, a text node with empty value.
                        let (typ, value) = if args.len() >= 2 {
                            let t = self.to_num(&args[0]) as i64 & 0xFF;
                            (t, self.coerce_string(&args[1]))
                        } else {
                            (3, String::new())
                        };
                        let node = self.xml_new_node(typ, "", &value);
                        // Element nodes use the value as the tag name.
                        if typ == 1 {
                            Self::xml_set_field(&node, "_xml_name", Value::Str(value.clone()));
                        }
                        node
                    }
                    _ => Value::Undefined,
                }
            }
            Value::Function(f) => {
                let proto = match self.state.function_prototype_overrides.get(&(Rc::as_ptr(&f) as usize)) {
                    Some(p) if matches!(p, Value::Generic(_) | Value::Array(_)) => p.clone(),
                    _ => Value::Generic(self.function_proto(f)),
                };
                let obj = Rc::new(RefCell::new(Avm1Object {
                    proto: Some(proto),
                    class: "Function".to_string(),
                    ..Default::default()
                }));
                // Ruffle `define_constructor_props`: hidden
                // `__constructor__` (DONT_ENUM) on the instance,
                // used for AMF0 TypedObject naming.
                {
                    let mut o = obj.borrow_mut();
                    o.props.insert("__constructor__".to_string(), ctor.clone());
                    o.order.push("__constructor__".to_string());
                    o.nonenum.insert("__constructor__".to_string());
                }
                let this = Value::Generic(Rc::clone(&obj));
                self.next_is_new = true;
                // Ruffle `construct` invokes the constructor with
                // proto depth 1 (so `super` walks one step to the
                // prototype and finds its `__constructor__`).
                self.next_call_depth = 1;
                let ret = self.call_value(ctor, this.clone(), args);
                if matches!(ret, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_)) {
                    ret
                } else {
                    this
                }
            }
            _ => Value::Undefined,
        }
    }

    /// Own stored keys in insertion order, for AMF0 serialization
    /// (own properties only; accessors serialize as Undefined).
    fn amf_own_keys(&self, obj: &Value) -> Vec<String> {
        match obj {
            Value::Generic(o) => {
                let o = o.borrow();
                o.order.iter()
                    .filter(|k| o.props.contains_key(*k) || o.accessors.contains_key(*k))
                    .cloned()
                    .collect()
            }
            Value::Array(a) => a.borrow().key_order.clone(),
            Value::Date(ms) => self
                .state
                .date_props
                .get(&(Rc::as_ptr(ms) as usize))
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default(),
            Value::Object(idx) => self
                .state
                .object_props
                .get(idx)
                .map(|m| m.keys().cloned().collect())
                .unwrap_or_default(),
            _ => Vec::new(),
        }
    }

    /// Stored property lookup walking the prototype chain
    /// (Ruffle `get_stored_property`): the first own data property
    /// wins; an accessor yields Undefined without walking further.
    fn amf_get_stored(&mut self, obj: &Value, name: &str) -> Value {
        self.amf_get_stored_depth(obj, name, 32)
    }

    /// Uncapped variant for AMF0 serialization: Ruffle's
    /// `get_keys` walks the whole prototype chain, so a
    /// property 255 levels deep must still serialize.
    fn amf_get_stored_uncapped(&mut self, obj: &Value, name: &str) -> Value {
        self.amf_get_stored_depth(obj, name, 1000)
    }

    fn amf_get_stored_depth(&mut self, obj: &Value, name: &str, max_depth: usize) -> Value {
        let mut cur = Some(obj.clone());
        for _ in 0..max_depth {
            let Some(c) = cur else { break };
            match &c {
                Value::Generic(o) => {
                    let (found, proto) = {
                        let o = o.borrow();
                        (o.props.get(name).cloned(), o.proto.clone())
                    };
                    if let Some(v) = found {
                        return v;
                    }
                    let is_accessor = o.borrow().accessors.contains_key(name);
                    if is_accessor {
                        return Value::Undefined;
                    }
                    cur = proto;
                }
                Value::Array(a) => {
                    let (found, proto) = {
                        let a = a.borrow();
                        let f = if let Some(idx) = array_index_of(name) {
                            a.elems.get(&idx).cloned()
                        } else {
                            a.props.get(name).cloned()
                        };
                        (f, a.proto.clone())
                    };
                    if let Some(v) = found {
                        return v;
                    }
                    let is_accessor = a.borrow().accessors.contains_key(name);
                    if is_accessor {
                        return Value::Undefined;
                    }
                    cur = proto;
                }
                _ => return self.get_own_prop(&c, name),
            }
        }
        Value::Undefined
    }

    /// AMF0 class name for a TypedObject: a mutated own
    /// `constructor` wins, else the inherited `__constructor__`
    /// (Ruffle `object_class_name`). `None` means a plain Object.
    fn amf_class_name(&mut self, obj: &Value) -> Option<String> {
        let ctor = match obj {
            Value::Generic(o) => {
                let o = o.borrow();
                if o.props.contains_key("constructor") && !o.accessors.contains_key("constructor") {
                    o.props.get("constructor")?.clone()
                } else {
                    drop(o);
                    self.amf_get_stored(obj, "__constructor__")
                }
            }
            Value::Array(a) => {
                let a = a.borrow();
                if a.props.contains_key("constructor") && !a.accessors.contains_key("constructor") {
                    a.props.get("constructor")?.clone()
                } else {
                    drop(a);
                    self.amf_get_stored(obj, "__constructor__")
                }
            }
            _ => return None,
        };
        let ptr = match &ctor {
            Value::Function(f) => Rc::as_ptr(f) as usize,
            _ => return None,
        };
        self.state.class_registrations.get(&ptr).cloned()
    }

    fn amf_deserialize_date(&mut self, ms: f64) -> Value {
        // Resolve the global Date binding (accessor-aware, like
        // Ruffle's `from_deferred_amf0`). AMF0 dates are built by
        // zero-argument construction; a native Date gets the
        // timestamp afterwards. Non-callable bindings yield
        // Undefined.
        let binding = match &self.state.global_object {
            Some(g) => self.get_prop(&Value::Generic(Rc::clone(g)), "Date"),
            None => self.state.globals.get("Date").cloned().unwrap_or(Value::Undefined),
        };
        match binding {
            Value::Builtin(id) if id == "Date" => Value::Date(Rc::new(ms)),
            Value::Builtin(_) => {
                // Native constructor (e.g. `flash.filters.BlurFilter`):
                // run eagerly; the timestamp is not applied.
                let r = self.call_value(&binding, Value::Undefined, Vec::new());
                match r {
                    Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_) => r,
                    _ => Value::Undefined,
                }
            }
            Value::Function(f) => {
                if self.state.amf_defer_dates {
                    // Script constructor: create the instance now
                    // (prototype lookups work inside the callback)
                    // but defer the constructor body until after
                    // the callback (see `resolve_deferred_dates`).
                    let proto = match self.state.function_prototype_overrides.get(&(Rc::as_ptr(&f) as usize)) {
                        Some(p) if matches!(p, Value::Generic(_) | Value::Array(_)) => p.clone(),
                        _ => Value::Generic(self.function_proto(&f)),
                    };
                    let o = Rc::new(RefCell::new(Avm1Object {
                        proto: Some(proto),
                        class: "Function".to_string(),
                        ..Default::default()
                    }));
                    {
                        let mut o = o.borrow_mut();
                        o.props.insert("_amf_deferred_ctor".to_string(), Value::Function(Rc::clone(&f)));
                        o.order.push("_amf_deferred_ctor".to_string());
                        o.nonenum.insert("_amf_deferred_ctor".to_string());
                        o.props.insert("_amf_deferred_ms".to_string(), Value::Num(ms));
                        o.order.push("_amf_deferred_ms".to_string());
                        o.nonenum.insert("_amf_deferred_ms".to_string());
                    }
                    Value::Generic(o)
                } else {
                    let r = self.construct_value_is_new(&Value::Function(Rc::clone(&f)), Vec::new(), true);
                    match r {
                        Value::Date(_) => Value::Date(Rc::new(ms)),
                        Value::Generic(_) | Value::Array(_) | Value::Object(_) => r,
                        _ => Value::Undefined,
                    }
                }
            }
            _ => Value::Undefined,
        }
    }

    fn amf_make_plain(&mut self, class: &str) -> Rc<RefCell<Avm1Object>> {
        let proto = Value::Generic(self.state.proto_for("Object"));
        Rc::new(RefCell::new(Avm1Object {
            proto: Some(proto),
            class: class.to_string(),
            ..Default::default()
        }))
    }

    fn amf_make_xml(&mut self, s: String) -> Rc<RefCell<Avm1Object>> {
        // Ruffle `from_amf0`: use the current global XML
        // binding's prototype without invoking the constructor;
        // a missing/undefined binding yields a prototype-less
        // object.
        let ctor = self.interp_get_var("XML");
        let proto = match &ctor {
            Value::Builtin(id) => match self.state.builtin_prototype_overrides.get(id) {
                Some(p) => Some(p.clone()),
                None => Some(Value::Generic(self.state.proto_for(id))),
            },
            Value::Function(_) => match raw_get_prop(&self.state, &ctor, "prototype") {
                Value::Generic(_) | Value::Array(_) => Some(raw_get_prop(&self.state, &ctor, "prototype")),
                _ => None,
            },
            _ => None,
        };
        let o = Rc::new(RefCell::new(Avm1Object {
            proto,
            class: "XML".to_string(),
            ..Default::default()
        }));
        {
            let mut o = o.borrow_mut();
            o.props.insert("_xml_string".to_string(), Value::Str(s.clone()));
            o.order.push("_xml_string".to_string());
        }
        let (root, doc_children, status, xml_decl, doctype) = self.xml_parse(&s, false);
        self.xml_attach_doc(&Value::Generic(o.clone()), root, doc_children, status, xml_decl, doctype);
        o
    }

    // ---- XML / XMLNode tree ----

    fn xml_is_tree_obj(obj: &Value) -> bool {
        matches!(obj, Value::Generic(o) if o.borrow().class == "XML" || o.borrow().class == "XMLNode")
    }

    /// Resolve the *current* `XMLNode.prototype` (scripts may
    /// replace it; Ruffle uses `resolve_prototype` at parse time).
    fn xmlnode_proto(&mut self) -> Value {
        let ctor = self.interp_get_var("XMLNode");
        match raw_get_prop(&self.state, &ctor, "prototype") {
            Value::Generic(_) | Value::Array(_) => raw_get_prop(&self.state, &ctor, "prototype"),
            _ => Value::Generic(self.state.proto_for("XMLNode")),
        }
    }

    fn xml_new_node(&mut self, typ: i64, name: &str, value: &str) -> Value {
        let o = Rc::new(RefCell::new(Avm1Object {
            proto: Some(self.xmlnode_proto()),
            class: "XMLNode".to_string(),
            ..Default::default()
        }));
        {
            let mut o = o.borrow_mut();
            o.props.insert("_xml_type".into(), Value::Num(typ as f64));
            o.props.insert("_xml_name".into(), Value::Str(name.to_string()));
            // Elements have no nodeValue (Ruffle returns Null); text
            // nodes store their text.
            o.props.insert("_xml_value".into(), if typ == 1 { Value::Null } else { Value::Str(value.to_string()) });
            o.props.insert("_xml_parent".into(), Value::Undefined);
            let attrs = Rc::new(RefCell::new(Avm1Object {
                proto: Some(Value::Generic(self.state.proto_for("Object"))),
                ..Default::default()
            }));
            o.props.insert("_xml_attrs".into(), Value::Generic(attrs));
            let children = Rc::new(RefCell::new(Avm1Array::default()));
            o.props.insert("_xml_children".into(), Value::Array(children));
        }
        Value::Generic(o)
    }

    fn xml_field(obj: &Value, key: &str) -> Option<Value> {
        if let Value::Generic(o) = obj {
            o.borrow().props.get(key).cloned()
        } else {
            None
        }
    }

    fn xml_set_field(obj: &Value, key: &str, v: Value) {
        if let Value::Generic(o) = obj {
            o.borrow_mut().props.insert(key.to_string(), v);
        }
    }

    fn xml_children_of(obj: &Value) -> Vec<Value> {
        let mut out = Vec::new();
        if let Some(Value::Array(a)) = Self::xml_field(obj, "_xml_children") {
            let a = a.borrow();
            let mut idxs: Vec<i64> = a.elems.keys().cloned().collect();
            idxs.sort_unstable();
            for i in idxs {
                if let Some(v) = a.elems.get(&i) { out.push(v.clone()); }
            }
        }
        out
    }

    fn xml_refresh_child_array(arr: &Rc<RefCell<Avm1Array>>, parent: &Value) {
        let kids = Self::xml_children_of(parent);
        let mut a = arr.borrow_mut();
        a.elems.clear();
        a.length = kids.len() as i64;
        for (i, c) in kids.into_iter().enumerate() {
            a.elems.insert(i as i64, c);
        }
    }

    fn xml_set_children(obj: &Value, children: Vec<Value>) {
        if !matches!(Self::xml_field(obj, "_xml_children"), Some(Value::Array(_))) {
            let arr = Rc::new(RefCell::new(Avm1Array::default()));
            Self::xml_set_field(obj, "_xml_children", Value::Array(arr));
        }
        if let Some(Value::Array(a)) = Self::xml_field(obj, "_xml_children") {
            let mut a = a.borrow_mut();
            a.elems.clear();
            a.length = children.len() as i64;
            for (i, c) in children.into_iter().enumerate() {
                a.elems.insert(i as i64, c);
            }
        }
    }

    /// Ruffle `lookup_namespace_uri`: walk ancestors in order;
    /// any attribute starting with "xmlns" whose suffix (after
    /// an optional ':') matches `prefix` (empty prefix matches
    /// any xmlns* attribute) yields its value.
    fn xml_lookup_namespace_uri(obj: &Value, prefix: &str) -> Option<Value> {
        let mut cur = obj.clone();
        for _ in 0..32 {
            if let Some(Value::Generic(attrs)) = Self::xml_field(&cur, "_xml_attrs") {
                // `order` is insertion order; parse stored
                // attributes reversed so definition order is the
                // reverse of `order`.
                for k in attrs.borrow().order.iter().rev().cloned().collect::<Vec<_>>() {
                    if let Some(rest) = k.strip_prefix("xmlns") {
                        if prefix.is_empty() || rest.strip_prefix(':') == Some(prefix) {
                            if let Some(v) = attrs.borrow().props.get(&k).cloned() { return Some(v); }
                        }
                    }
                }
            }
            match Self::xml_field(&cur, "_xml_parent") {
                Some(p) if !matches!(p, Value::Undefined) => cur = p,
                _ => return None,
            }
        }
        None
    }

    fn xml_attr_value(obj: &Value, name: &str) -> Option<Value> {
        if let Some(Value::Generic(attrs)) = Self::xml_field(obj, "_xml_attrs") {
            attrs.borrow().props.get(name).cloned()
        } else {
            None
        }
    }

    fn xml_set_attr(obj: &Value, name: &str, v: Value) {
        if let Some(Value::Generic(attrs)) = Self::xml_field(obj, "_xml_attrs") {
            let mut attrs = attrs.borrow_mut();
            if !attrs.props.contains_key(name) { attrs.order.push(name.to_string()); }
            attrs.props.insert(name.to_string(), v);
        }
    }

    fn xml_unescape(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        let mut rest = s;
        while let Some(pos) = rest.find('&') {
            out.push_str(&rest[..pos]);
            let after = &rest[pos + 1..];
            match after.find(';') {
                Some(end) => {
                    let ent = &after[..end];
                    let decoded: Option<char> = match ent {
                        "amp" => Some('&'),
                        "lt" => Some('<'),
                        "gt" => Some('>'),
                        "apos" => Some('\''),
                        "quot" => Some('"'),
                        _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                            u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
                        }
                        _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
                        _ => None,
                    };
                    match decoded {
                        Some(c) => { out.push(c); rest = &after[end + 1..]; }
                        // Invalid entity: keep the '&' and rescan
                        // from the following character (so
                        // `&&amp;` decodes to `&&`).
                        None => { out.push('&'); rest = after; }
                    }
                }
                None => { out.push('&'); rest = after; }
            }
        }
        out.push_str(rest);
        out
    }

    fn xml_escape(s: &str) -> String {
        let mut out = String::with_capacity(s.len());
        for c in s.chars() {
            match c {
                '<' => out.push_str("&lt;"),
                '>' => out.push_str("&gt;"),
                '&' => out.push_str("&amp;"),
                '\'' => out.push_str("&apos;"),
                '"' => out.push_str("&quot;"),
                _ => out.push(c),
            }
        }
        out
    }

    fn xml_parse(&mut self, s: &str, ignore_white: bool) -> (Option<Value>, Vec<Value>, f64, Option<String>, Option<String>) {
        let mut stack: Vec<Value> = Vec::new();
        let mut root: Option<Value> = None;
        let mut doc_children: Vec<Value> = Vec::new();
        let mut status: f64 = 0.0;
        let mut xml_decl: Option<String> = None;
        let mut doctype: Option<String> = None;
        let bytes = s.as_bytes();
        let mut i = 0usize;
        while i < bytes.len() {
            if bytes[i] == b'<' {
                if s[i..].starts_with("<!--") {
                    match s[i + 4..].find("-->") {
                        Some(end) => i += 4 + end + 3,
                        None => break,
                    }
                } else if s[i..].starts_with("<?") {
                    match s[i + 2..].find("?>") {
                        Some(end) => {
                            let inner = &s[i + 2..i + 2 + end];
                            if inner.trim_start().starts_with("xml") {
                                xml_decl = Some(format!("<?{inner}?>", inner = inner));
                            }
                            i += 2 + end + 2;
                        }
                        None => break,
                    }
                } else if s[i..].starts_with("<![CDATA[") {
                    match s[i + 9..].find("]]>") {
                        Some(end) => {
                            let text = &s[i + 9..i + 9 + end];
                            i += 9 + end + 3;
                            let whitespace_only = text.chars().all(|c| matches!(c, '\t' | '\n' | '\r' | ' '));
                            if !text.is_empty() && !(ignore_white && whitespace_only) {
                                let node = self.xml_new_node(3, "", text);
                                if let Some(parent) = stack.last().cloned() {
                                    let mut kids = Self::xml_children_of(&parent);
                                    kids.push(node.clone());
                                    Self::xml_set_children(&parent, kids);
                                    Self::xml_set_field(&node, "_xml_parent", parent);
                                } else {
                                    doc_children.push(node);
                                }
                            }
                        }
                        None => break,
                    }
                } else if s[i..].starts_with("<!") {
                    match s[i + 2..].find('>') {
                        Some(end) => {
                            let inner = &s[i + 2..i + 2 + end];
                            if inner.trim_start().to_ascii_uppercase().starts_with("DOCTYPE") {
                                doctype = Some(format!("<!{inner}>", inner = inner));
                            }
                            i += 2 + end + 1;
                        }
                        None => break,
                    }
                } else if s[i..].starts_with("</") {
                    match s[i + 2..].find('>') {
                        Some(end) => {
                            let end_name = s[i + 2..i + 2 + end].trim().to_string();
                            i += 2 + end + 1;
                            let top_name = stack.last().and_then(|top| Self::xml_field(top, "_xml_name").and_then(|v| if let Value::Str(n) = v { Some(n) } else { None })).unwrap_or_default();
                            if !stack.is_empty() && top_name == end_name {
                                stack.pop();
                            } else if stack.len() >= 2 {
                                // quick-xml aborts the whole parse on
                                // a mismatched end tag; -9 only when
                                // the found tag is the element
                                // directly above the top.
                                let above_name = Self::xml_field(&stack[stack.len() - 2], "_xml_name").and_then(|v| if let Value::Str(n) = v { Some(n) } else { None }).unwrap_or_default();
                                if above_name == end_name && status == 0.0 { status = -9.0; } else if status == 0.0 { status = -10.0; }
                                break;
                            } else {
                                if status == 0.0 { status = -10.0; }
                                break;
                            }
                        }
                        None => break,
                    }
                } else {
                    // Start tag: find `>` respecting quotes.
                    let mut j = i + 1;
                    let mut quote: Option<u8> = None;
                    while j < bytes.len() {
                        match (quote, bytes[j]) {
                            (None, b'"') | (None, b'\'') => quote = Some(bytes[j]),
                            (Some(q), b) if b == q => quote = None,
                            (None, b'>') => break,
                            _ => {}
                        }
                        j += 1;
                    }
                    if j >= bytes.len() { break; }
                    let inner = &s[i + 1..j];
                    i = j + 1;
                    let self_closing = inner.trim_end().ends_with('/');
                    let inner = inner.trim_end().trim_end_matches('/').trim();
                    // Split name and attributes.
                    let (name, attr_str) = match inner.find(|c: char| c.is_whitespace()) {
                        Some(pos) => (&inner[..pos], &inner[pos..]),
                        None => (inner, ""),
                    };
                    if name.is_empty() { continue; }
                    let node = self.xml_new_node(1, name, name);
                    if !attr_str.trim().is_empty() {
                        self.xml_parse_attrs(&node, attr_str);
                    }
                    let parent = stack.last().cloned();
                    match &parent {
                        Some(p) => {
                            let mut kids = Self::xml_children_of(p);
                            kids.push(node.clone());
                            Self::xml_set_children(p, kids);
                            Self::xml_set_field(&node, "_xml_parent", p.clone());
                        }
                        None => {
                            doc_children.push(node.clone());
                            if root.is_none() { root = Some(node.clone()); }
                        }
                    }
                    if !self_closing {
                        stack.push(node);
                    }
                }
            } else {
                // Text run.
                let end = s[i..].find('<').map(|e| i + e).unwrap_or(bytes.len());
                let text = Self::xml_unescape(&s[i..end]);
                i = end;
                let whitespace_only = text.chars().all(|c| matches!(c, '\t' | '\n' | '\r' | ' '));
                if !text.is_empty() && !(ignore_white && whitespace_only) {
                    let node = self.xml_new_node(3, "", &text);
                    if let Some(parent) = stack.last().cloned() {
                        let mut kids = Self::xml_children_of(&parent);
                        kids.push(node.clone());
                        Self::xml_set_children(&parent, kids);
                        Self::xml_set_field(&node, "_xml_parent", parent);
                    } else {
                        doc_children.push(node);
                    }
                }
            }
        }
        if !stack.is_empty() && status == 0.0 { status = -9.0; }
        (root, doc_children, status, xml_decl, doctype)
    }

    fn xml_attach_doc(&mut self, xml: &Value, root: Option<Value>, doc_children: Vec<Value>, status: f64, xml_decl: Option<String>, doctype: Option<String>) {
        if let Some(root) = root {
            Self::xml_set_field(xml, "_xml_root", root);
        }
        if !doc_children.is_empty() {
            let arr = Rc::new(RefCell::new(Avm1Array::default()));
            let len = doc_children.len() as i64;
            for (i, c) in doc_children.iter().enumerate() {
                Self::xml_set_field(c, "_xml_parent", xml.clone());
            }
            {
                let mut a = arr.borrow_mut();
                for (i, c) in doc_children.into_iter().enumerate() { a.elems.insert(i as i64, c); }
                a.length = len;
            }
            Self::xml_set_field(xml, "_xml_children", Value::Array(arr));
        }
        Self::xml_set_field(xml, "_xml_status", Value::Num(status));
        if let Some(d) = xml_decl { Self::xml_set_field(xml, "_xml_decl", Value::Str(d)); }
        if let Some(d) = doctype { Self::xml_set_field(xml, "_xml_doctype", Value::Str(d)); }
        // Merge `id` attributes into the persistent idMap (Ruffle
        // never clears it on parseXML; existing keys keep position).
        let idmap = match Self::xml_field(xml, "_xml_idmap") {
            Some(Value::Generic(m)) => m,
            _ => {
                let m = Rc::new(RefCell::new(Avm1Object {
                    proto: Some(Value::Generic(self.state.proto_for("Object"))),
                    ..Default::default()
                }));
                Self::xml_set_field(xml, "_xml_idmap", Value::Generic(Rc::clone(&m)));
                m
            }
        };
        fn walk(node: &Value, idmap: &Rc<RefCell<Avm1Object>>) {
            if let Some(Value::Str(id)) = Interp::xml_attr_value(node, "id") {
                let mut m = idmap.borrow_mut();
                if !m.props.contains_key(&id) { m.order.push(id.clone()); }
                m.props.insert(id, node.clone());
            }
            for c in Interp::xml_children_of(node) {
                walk(&c, idmap);
            }
        }
        for c in Self::xml_children_of(xml) {
            walk(&c, &idmap);
        }
        Self::xml_set_field(xml, "_xml_idmap", Value::Generic(idmap));
    }

    fn xml_ignore_white(&mut self, xml: &Value) -> bool {
        if matches!(Self::xml_field(xml, "_xml_ignore_white"), Some(Value::Bool(true))) { return true; }
        // Ruffle `get_stored`: walk the proto chain reading only
        // stored data properties; an accessor shadows (its stored
        // data is Undefined) and stops the walk without invoking
        // the getter.
        let mut cur = xml.clone();
        for _ in 0..32 {
            let next = match &cur {
                Value::Generic(o) => {
                    let o = o.borrow();
                    if o.accessors.contains_key("ignoreWhite") { return false; }
                    if let Some(v) = o.props.get("ignoreWhite") {
                        return matches!(v, Value::Bool(true));
                    }
                    o.proto.clone()
                }
                _ => return false,
            };
            match next {
                Some(p) => cur = p,
                None => return false,
            }
        }
        false
    }

    fn xml_parse_attrs(&mut self, node: &Value, attr_str: &str) {
        // Collect in document order, then insert reversed: Ruffle
        // does the same so that rev-iteration yields definition
        // order when enumerating `attributes`.
        let mut pairs: Vec<(String, String)> = Vec::new();
        let mut rest = attr_str;
        loop {
            rest = rest.trim_start();
            if rest.is_empty() { break; }
            let eq = match rest.find('=') { Some(e) => e, None => break };
            let aname = rest[..eq].trim().to_string();
            let vpart = rest[eq + 1..].trim_start();
            if vpart.is_empty() { break; }
            let (aval, consumed) = if vpart.starts_with('"') || vpart.starts_with('\'') {
                let q = vpart.as_bytes()[0] as char;
                match vpart[1..].find(q) {
                    Some(end) => (Self::xml_unescape(&vpart[1..1 + end]), 1 + end + 1),
                    None => break,
                }
            } else {
                let end = vpart.find(|c: char| c.is_whitespace()).unwrap_or(vpart.len());
                (Self::xml_unescape(&vpart[..end]), end)
            };
            if !aname.is_empty() { pairs.push((aname, aval)); }
            rest = &vpart[consumed..];
        }
        for (aname, aval) in pairs.into_iter().rev() {
            Self::xml_set_attr(node, &aname, Value::Str(aval));
        }
    }

    /// Attribute conversion after a deferred XML error: primitives
    /// and native (Builtin) toString implementations keep normal
    /// conversions; script-defined or non-callable toString
    /// properties fall back to the AVM1 type tag.
    fn coerce_string_without_script_functions(&mut self, v: &Value) -> String {
        match v {
            Value::Str(s) => s.clone(),
            Value::Num(n) => format_avm1_number(*n, self.swf_version()),
            Value::Bool(b) => (if *b { "true" } else { "false" }).to_string(),
            Value::Null => "null".to_string(),
            Value::Undefined => "undefined".to_string(),
            Value::Function(_) | Value::Builtin(_) => "[type Function]".to_string(),
            Value::Date(_) => self.coerce_string(v),
            _ => {
                let ts = self.get_prop(v, "toString");
                if matches!(ts, Value::Builtin(_)) {
                    let prim = self.call_value(&ts, v.clone(), Vec::new());
                    if let Value::Str(s) = prim { return s; }
                    "[type Object]".to_string()
                } else {
                    "[type Object]".to_string()
                }
            }
        }
    }

    fn xml_serialize_node(&mut self, node: &Value, out: &mut String) {
        self.xml_serialize_node_depth(node, out, 0)
    }

    fn xml_serialize_node_depth(&mut self, node: &Value, out: &mut String, depth: usize) {
        if depth > 200 { return; }
        let typ = Self::xml_field(node, "_xml_type").and_then(|v| if let Value::Num(n) = v { Some(n) } else { None }).unwrap_or(1.0);
        let name = Self::xml_field(node, "_xml_name").and_then(|v| if let Value::Str(s) = v { Some(s) } else { None }).unwrap_or_default();
        let children = Self::xml_children_of(node);
        if typ == 3.0 {
            let value = Self::xml_field(node, "_xml_value").and_then(|v| if let Value::Str(s) = v { Some(s) } else { None }).unwrap_or_default();
            out.push_str(&Self::xml_escape(&value));
            return;
        }
        if name.is_empty() {
            for c in &children { self.xml_serialize_node_depth(c, out, depth + 1); }
            return;
        }
        out.push('<');
        out.push_str(&name);
        if let Some(Value::Generic(attrs)) = Self::xml_field(node, "_xml_attrs") {
            let attrs = attrs.borrow();
            let keys = attrs.order.clone();
            let vals: Vec<Value> = keys.iter().filter_map(|k| attrs.props.get(k).cloned()).collect();
            drop(attrs);
            for (key, v) in keys.iter().zip(vals.iter()) {
                let sv = if self.state.amf_serializing && self.state.amf_deferred_error.is_some() {
                    self.coerce_string_without_script_functions(v)
                } else {
                    let sv = self.coerce_string(v);
                    if let Some(err) = self.state.pending_throw.take() {
                        if self.state.amf_serializing {
                            if self.state.amf_deferred_error.is_none() {
                                self.state.amf_deferred_error = Some(err);
                            }
                            "[type Object]".to_string()
                        } else {
                            // Plain `toString()`: let the error
                            // propagate through the run loop.
                            self.state.pending_throw = Some(err);
                            String::new()
                        }
                    } else {
                        sv
                    }
                };
                out.push(' ');
                out.push_str(key);
                out.push_str("=\"");
                out.push_str(&Self::xml_escape(&sv));
                out.push('"');
            }
        }
        if children.is_empty() {
            out.push_str(" />");
        } else {
            out.push('>');
            for c in &children { self.xml_serialize_node_depth(c, out, depth + 1); }
            out.push_str("</");
            out.push_str(&name);
            out.push('>');
        }
    }

    fn xml_to_string_of(&mut self, obj: &Value) -> String {
        // An XML document serializes all of its top-level children;
        // a `nodeName` set on the document wraps them.
        if matches!(Self::xml_field(obj, "_xml_children"), Some(Value::Array(_))) {
            let mut s = String::new();
            for c in Self::xml_children_of(obj) {
                self.xml_serialize_node(&c, &mut s);
            }
            if let Some(Value::Str(wrap)) = Self::xml_field(obj, "_xml_doc_name") {
                return format!("<{wrap}>{s}</{wrap}>");
            }
            s
        } else if let Some(Value::Generic(o)) = Self::xml_field(obj, "_xml_root") {
            let mut s = String::new();
            self.xml_serialize_node(&Value::Generic(o), &mut s);
            s
        } else if let Some(Value::Str(s)) = Self::xml_field(obj, "_xml_string") {
            s
        } else {
            String::new()
        }
    }

    /// True when `anc` is `node` itself or one of its ancestors.
    fn xml_is_ancestor(anc: &Value, mut node: Value) -> bool {
        let mut guard = 0;
        loop {
            if node.ptr_eq(anc) { return true; }
            guard += 1;
            if guard > 1000 { return true; }
            match Self::xml_field(&node, "_xml_parent") {
                Some(p) if !matches!(p, Value::Undefined) => node = p,
                _ => return false,
            }
        }
    }

    /// Refresh cached `childNodes` arrays owned by `parent` after
    /// a tree mutation (Ruffle refreshes cached child nodes).
    fn xml_refresh_views(&mut self, parent: &Value) {
        let targets: Vec<Rc<RefCell<Avm1Array>>> = self
            .state
            .xml_child_arrays
            .values()
            .filter(|(_, p)| p.ptr_eq(parent))
            .map(|(arr, _)| Rc::clone(arr))
            .collect();
        for arr in targets {
            Self::xml_refresh_child_array(&arr, parent);
        }
    }

    fn xml_detach(&mut self, child: &Value) {
        if let Some(parent) = Self::xml_field(child, "_xml_parent") {
            if !matches!(parent, Value::Undefined) {
                let kids = Self::xml_children_of(&parent);
                if let Some(pos) = kids.iter().position(|k| k.ptr_eq(child)) {
                    let mut kids = kids;
                    kids.remove(pos);
                    Self::xml_set_children(&parent, kids);
                    self.xml_refresh_views(&parent);
                }
                Self::xml_set_field(child, "_xml_parent", Value::Undefined);
            }
        }
    }

    fn xml_recompute_root(xml: &Value) {
        let first_elem = Self::xml_children_of(xml).into_iter().find(|c| {
            Self::xml_field(c, "_xml_type").and_then(|v| if let Value::Num(n) = v { Some(n) } else { None }) == Some(1.0)
        });
        Self::xml_set_field(xml, "_xml_root", first_elem.unwrap_or(Value::Undefined));
    }

    /// Children of an XML document are its top-level nodes; children
    /// of an XMLNode are its own children.
    fn xml_doc_children(obj: &Value) -> Vec<Value> {
        if matches!(Self::xml_field(obj, "_xml_children"), Some(Value::Array(_))) {
            Self::xml_children_of(obj)
        } else if let Some(root) = Self::xml_field(obj, "_xml_root") {
            Self::xml_children_of(&root)
        } else {
            Vec::new()
        }
    }

    /// Install Ruffle's LAZY_PROTO_DECLS on the XML prototype the
    /// first time an XML is constructed (shadowing script-assigned
    /// values such as `XML.prototype.loaded = 5`).
    fn xml_install_lazy(&mut self, xml: &Value) {
        if let Value::Generic(o) = xml {
            let proto = o.borrow().proto.clone();
            if let Some(Value::Generic(p)) = proto {
                if p.borrow().props.contains_key("_xml_lazy_installed") { return; }
                let mut p = p.borrow_mut();
                p.props.insert("_xml_lazy_installed".to_string(), Value::Bool(true));
                // Installed in reverse: `enum_keys` iterates
                // `order` in reverse, yielding xmlDecl, status,
                // loaded, ignoreWhite, docTypeDecl, contentType.
                for (n, v) in [
                    ("contentType", Value::Str("application/x-www-form-urlencoded".to_string())),
                    ("docTypeDecl", Value::Builtin("XML.__lazy__docTypeDecl".to_string())),
                    ("ignoreWhite", Value::Builtin("XML.__lazy__ignoreWhite".to_string())),
                    ("loaded", Value::Builtin("XML.__lazy__loaded".to_string())),
                    ("status", Value::Builtin("XML.__lazy__status".to_string())),
                    ("xmlDecl", Value::Builtin("XML.__lazy__xmlDecl".to_string())),
                ] {
                    p.props.insert(n.to_string(), v);
                    if !p.order.contains(&n.to_string()) { p.order.push(n.to_string()); }
                }
                p.readonly.insert("contentType".to_string());
            }
        }
    }

    /// Whether the lazy XML `loaded` getter is reachable through
    /// `obj`'s prototype chain.
    fn xml_lazy_loaded_reachable(obj: &Value) -> bool {
        let mut cur = match obj { Value::Generic(o) => o.borrow().proto.clone(), _ => None };
        for _ in 0..32 {
            match cur {
                Some(Value::Generic(p)) => {
                    let p = p.borrow();
                    if p.class == "XML prototype" && p.props.contains_key("loaded") { return true; }
                    cur = p.proto.clone();
                }
                _ => return false,
            }
        }
        false
    }

    fn xml_lazy_loaded(obj: &Value) -> Option<Value> {
        if !Self::xml_lazy_loaded_reachable(obj) { return None; }
        if let Value::Generic(o) = obj {
            if let Some(v) = o.borrow().props.get("loaded").cloned() { return Some(v); }
            // Native state = the XML constructor ran on this
            // receiver (`_xml_initialized` was set).
            if o.borrow().props.contains_key("_xml_initialized") {
                return Some(Self::xml_field(obj, "_xml_loaded").unwrap_or(Value::Undefined));
            }
        }
        Some(Value::Undefined)
    }

    fn xml_get_prop(&mut self, obj: &Value, name: &str) -> Option<Value> {
        // Lazy prototype properties installed on XML.prototype by
        // the first `new XML()`: getters with no instance state.
        if matches!(obj, Value::Generic(o) if o.borrow().props.contains_key("_xml_lazy_installed")) {
            return match name {
                "contentType" => Some(Value::Str("application/x-www-form-urlencoded".to_string())),
                "ignoreWhite" => Some(Value::Bool(false)),
                "docTypeDecl" | "status" | "xmlDecl" | "loaded" => Some(Value::Undefined),
                _ => None,
            };
        }
        // `loaded` via the lazy XML prototype getter applies to
        // any receiver whose chain reaches it (e.g. subclasses).
        if name == "loaded" {
            if let Some(v) = Self::xml_lazy_loaded(obj) { return Some(v); }
        }
        if !Self::xml_is_tree_obj(obj) { return None; }
        // Without an XML/XMLNode prototype in the chain (e.g. an
        // AMF0 XML value deserialized while the global XML
        // binding was removed), the XML getters are unreachable.
        let mut has_xml_proto = false;
        let mut cur = match obj { Value::Generic(o) => o.borrow().proto.clone(), _ => None };
        for _ in 0..32 {
            match cur {
                Some(Value::Generic(p)) => {
                    if p.borrow().class.starts_with("XML") && p.borrow().class.ends_with(" prototype") { has_xml_proto = true; break; }
                    cur = p.borrow().proto.clone();
                }
                _ => break,
            }
        }
        if !has_xml_proto { return None; }
        let is_xml = matches!(obj, Value::Generic(o) if o.borrow().class == "XML");
        let typ = Self::xml_field(obj, "_xml_type").and_then(|v| if let Value::Num(n) = v { Some(n) } else { None });
        let node_name = Self::xml_field(obj, "_xml_name").and_then(|v| if let Value::Str(s) = v { Some(s) } else { None });
        match name {
            "root" if is_xml => Some(Self::xml_field(obj, "_xml_root").unwrap_or(Value::Null)),
            "firstChild" | "firstchild" => {
                let kids = if is_xml { Self::xml_doc_children(obj) } else { Self::xml_children_of(obj) };
                Some(kids.into_iter().next().unwrap_or(Value::Null))
            }
            "lastChild" => {
                let kids = if is_xml { Self::xml_doc_children(obj) } else { Self::xml_children_of(obj) };
                Some(kids.into_iter().last().unwrap_or(Value::Null))
            }
            "childNodes" | "children" => {
                let kids = if is_xml { Self::xml_doc_children(obj) } else { Self::xml_children_of(obj) };
                let len = kids.len() as i64;
                let arr = Rc::new(RefCell::new(Avm1Array::default()));
                {
                    let mut a = arr.borrow_mut();
                    for (i, c) in kids.into_iter().enumerate() { a.elems.insert(i as i64, c); }
                    a.length = len;
                }
                self.state.xml_child_arrays.insert(Rc::as_ptr(&arr) as usize, (Rc::clone(&arr), obj.clone()));
                Some(Value::Array(arr))
            }
            "nodeName" => Some(match typ {
                Some(1.0) => node_name.map(Value::Str).unwrap_or(Value::Null),
                _ => Value::Null,
            }),
            "nodeValue" => Some(match typ {
                Some(3.0) | Some(4.0) => Self::xml_field(obj, "_xml_value").and_then(|v| if let Value::Str(s) = v { Some(Value::Str(s)) } else { None }).unwrap_or(Value::Null),
                _ => Value::Null,
            }),
            "nodeType" => Some(match typ {
                Some(n) => Value::Num(n),
                None if is_xml => Value::Num(1.0),
                None => Value::Undefined,
            }),
            "localName" => Some(match typ {
                Some(1.0) => node_name.map(|n| Value::Str(n.split(':').last().unwrap_or("").to_string())).unwrap_or(Value::Null),
                _ => Value::Null,
            }),
            "prefix" => Some(match typ {
                Some(1.0) => Value::Str(node_name.and_then(|n| n.split_once(':').map(|(p, _)| p.to_string())).unwrap_or_default()),
                _ => Value::Null,
            }),
            "namespaceURI" => {
                // Elements: lookup by prefix (empty when no colon),
                // falling back to ""; non-elements: Null.
                if typ == Some(1.0) {
                    let prefix = node_name.and_then(|n| n.split_once(':').map(|(p, _)| p.to_string())).unwrap_or_default();
                    Some(Self::xml_lookup_namespace_uri(obj, &prefix).unwrap_or_else(|| Value::Str(String::new())))
                } else {
                    Some(Value::Null)
                }
            }
            "parentNode" => Some(match Self::xml_field(obj, "_xml_parent") {
                Some(p) if !matches!(p, Value::Undefined) => p,
                _ => Value::Null,
            }),
            "nextSibling" | "previousSibling" => {
                let parent = Self::xml_field(obj, "_xml_parent");
                let siblings = parent.map(|p| Self::xml_children_of(&p)).unwrap_or_default();
                let pos = siblings.iter().position(|s| s.ptr_eq(obj));
                Some(match (pos, name == "nextSibling") {
                    (Some(i), true) => siblings.get(i + 1).cloned().unwrap_or(Value::Null),
                    (Some(i), false) => if i > 0 { siblings[i - 1].clone() } else { Value::Null },
                    _ => Value::Null,
                })
            }
            "attributes" => Some(match Self::xml_field(obj, "_xml_attrs") {
                Some(v) => v,
                None if is_xml => {
                    let attrs = Rc::new(RefCell::new(Avm1Object {
                        proto: Some(Value::Generic(self.state.proto_for("Object"))),
                        ..Default::default()
                    }));
                    Value::Generic(attrs)
                }
                None => Value::Undefined,
            }),
            "ignoreWhite" if is_xml => Some(Value::Bool(matches!(Self::xml_field(obj, "_xml_ignore_white"), Some(Value::Bool(true))))),
            "preserveWhite" => Some(Value::Bool(matches!(Self::xml_field(obj, "_xml_preserve_white"), Some(Value::Bool(true))))),
            "status" if is_xml => Some(Self::xml_field(obj, "_xml_status").unwrap_or(Value::Num(0.0))),
            "loaded" if is_xml || matches!(obj, Value::Generic(o) if o.borrow().class.ends_with(" prototype")) => {
                if let Some(v) = Self::xml_lazy_loaded(obj) { return Some(v); }
                None
            }
            "xmlDecl" if is_xml => Some(Self::xml_field(obj, "_xml_decl").unwrap_or(Value::Undefined)),
            "docTypeDecl" if is_xml => Some(Self::xml_field(obj, "_xml_doctype").unwrap_or(Value::Undefined)),
            "idMap" if is_xml => Some(Self::xml_field(obj, "_xml_idmap").unwrap_or_else(|| {
                let m = Rc::new(RefCell::new(Avm1Object {
                    proto: Some(Value::Generic(self.state.proto_for("Object"))),
                    ..Default::default()
                }));
                Value::Generic(m)
            })),
            _ => None,
        }
    }

    fn xml_set_prop(&mut self, obj: &Value, name: &str, value: Value) -> Option<bool> {
        // Lazy `loaded` setter: real XML instances store
        // `_xml_loaded`; other receivers with the getter reachable
        // are a no-op.
        if name == "loaded" && Self::xml_lazy_loaded_reachable(obj)
            && !matches!(obj, Value::Generic(o) if o.borrow().accessors.contains_key("loaded")) {
            // Store native state only when the XML constructor
            // ran on this receiver (`_xml_initialized` set).
            if matches!(obj, Value::Generic(o) if o.borrow().props.contains_key("_xml_initialized")) {
                if !matches!(value, Value::Undefined) {
                    Self::xml_set_field(obj, "_xml_loaded", Value::Bool(self.to_bool(&value)));
                }
                return Some(true);
            }
            return Some(true);
        }
        if !Self::xml_is_tree_obj(obj) { return None; }
        match name {
            "nodeName" | "nodeValue" => {
                // Ruffle: both setters store into node_value (the
                // node's text); Undefined is a no-op.
                if matches!(value, Value::Undefined) { return Some(true); }
                if let Value::Str(s) = &value {
                    Self::xml_set_field(obj, "_xml_value", Value::Str(s.clone()));
                    if name == "nodeName" {
                        Self::xml_set_field(obj, "_xml_name", Value::Str(s.clone()));
                        if matches!(obj, Value::Generic(o) if o.borrow().class == "XML") {
                            Self::xml_set_field(obj, "_xml_doc_name", Value::Str(s.clone()));
                        }
                    }
                    return Some(true);
                }
                Some(false)
            }
            "root" => {
                Self::xml_set_field(obj, "_xml_root", value);
                Some(true)
            }
            "ignoreWhite" if matches!(obj, Value::Generic(o) if o.borrow().class == "XML") => {
                Self::xml_set_field(obj, "_xml_ignore_white", Value::Bool(self.to_bool(&value)));
                Some(true)
            }
            "preserveWhite" => {
                Self::xml_set_field(obj, "_xml_preserve_white", Value::Bool(self.to_bool(&value)));
                Some(true)
            }
            _ => None,
        }
    }

    fn xml_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.rsplit('.').next().unwrap_or("");
        // Plain `XML(...)` call on an object `this` (e.g. via
        // `super()`): initialize native XML state on `this`.
        if name == "XML" && matches!(&this, Value::Generic(_)) {
            if let Value::Generic(o) = &this {
                o.borrow_mut().class = "XML".to_string();
            }
            Self::xml_set_field(&this, "_xml_initialized", Value::Bool(true));
            if let Some(first) = args.first() {
                let s = self.coerce_string(first);
                Self::xml_set_field(&this, "_xml_string", Value::Str(s.clone()));
                let ignore_white = self.xml_ignore_white(&this);
                let (root, doc_children, status, xml_decl, doctype) = self.xml_parse(&s, ignore_white);
                self.xml_attach_doc(&this, root, doc_children, status, xml_decl, doctype);
            }
            return this;
        }
        match name {
            "toString" => {
                if matches!(&this, Value::Generic(o) if o.borrow().class == "XML") {
                    Value::Str(self.xml_to_string_of(&this))
                } else {
                    let mut s = String::new();
                    self.xml_serialize_node(&this, &mut s);
                    Value::Str(s)
                }
            }
            "parseXML" => {
                if let Some(first) = args.first() {
                    let s = self.coerce_string(first);
                    let ignore_white = self.xml_ignore_white(&this);
                    // Ruffle removes existing children first, which
                    // clears their parent links.
                    for old in Self::xml_children_of(&this) {
                        Self::xml_set_field(&old, "_xml_parent", Value::Undefined);
                    }
                    let (root, doc_children, status, xml_decl, doctype) = self.xml_parse(&s, ignore_white);
                    Self::xml_set_field(&this, "_xml_string", Value::Str(s));
                    self.xml_attach_doc(&this, root, doc_children, status, xml_decl, doctype);
                }
                Value::Undefined
            }
            "load" => {
                Self::xml_set_field(&this, "_bytesLoaded", Value::Num(0.0));
                Value::Bool(true)
            }
            "getBytesLoaded" => Self::xml_field(&this, "_bytesLoaded").unwrap_or(Value::Undefined),
            "getBytesTotal" => Self::xml_field(&this, "_bytesTotal").unwrap_or(Value::Undefined),
            "createElement" => {
                let n = self.coerce_string(&args.first().cloned().unwrap_or(Value::Undefined));
                self.xml_new_node(1, &n, &n)
            }
            "createTextNode" => {
                let v = self.coerce_string(&args.first().cloned().unwrap_or(Value::Undefined));
                self.xml_new_node(3, "", &v)
            }
            "appendChild" => {
                let child = args.first().cloned().unwrap_or(Value::Undefined);
                if Self::xml_is_tree_obj(&this) && Self::xml_is_tree_obj(&child) && !Self::xml_is_ancestor(&child, this.clone()) {
                    let kids = Self::xml_children_of(&this);
                    if !kids.iter().any(|k| k.ptr_eq(&child)) {
                        self.xml_detach(&child);
                        let mut kids = Self::xml_children_of(&this);
                        kids.push(child.clone());
                        Self::xml_set_children(&this, kids);
                        Self::xml_set_field(&child, "_xml_parent", this.clone());
                        if matches!(&this, Value::Generic(o) if o.borrow().class == "XML") {
                            Self::xml_recompute_root(&this);
                        }
                        self.xml_refresh_views(&this);
                    }
                }
                Value::Undefined
            }
            "insertBefore" => {
                let child = args.first().cloned().unwrap_or(Value::Undefined);
                let ref_node = args.get(1).cloned().unwrap_or(Value::Undefined);
                if Self::xml_is_tree_obj(&this) && Self::xml_is_tree_obj(&child) && Self::xml_is_tree_obj(&ref_node) && !Self::xml_is_ancestor(&child, this.clone()) {
                    let kids = Self::xml_children_of(&this);
                    if !kids.iter().any(|k| k.ptr_eq(&child)) {
                        if let Some(pos) = kids.iter().position(|k| k.ptr_eq(&ref_node)) {
                            self.xml_detach(&child);
                            let mut kids = Self::xml_children_of(&this);
                            if let Some(pos) = kids.iter().position(|k| k.ptr_eq(&ref_node)) {
                                kids.insert(pos, child.clone());
                                Self::xml_set_children(&this, kids);
                                Self::xml_set_field(&child, "_xml_parent", this.clone());
                                if matches!(&this, Value::Generic(o) if o.borrow().class == "XML") {
                                    Self::xml_recompute_root(&this);
                                }
                                self.xml_refresh_views(&this);
                            }
                        }
                    }
                }
                Value::Undefined
            }
            "removeNode" => {
                if Self::xml_is_tree_obj(&this) {
                    self.xml_detach(&this);
                }
                Value::Undefined
            }
            "removeChild" => {
                let child = args.first().cloned().unwrap_or(Value::Undefined);
                if Self::xml_is_tree_obj(&child) {
                    self.xml_detach(&child);
                    if matches!(&this, Value::Generic(o) if o.borrow().class == "XML") {
                        Self::xml_recompute_root(&this);
                    }
                }
                Value::Undefined
            }
            "replaceChild" => {
                let new_child = args.first().cloned().unwrap_or(Value::Undefined);
                let old_child = args.get(1).cloned().unwrap_or(Value::Undefined);
                if Self::xml_is_tree_obj(&new_child) && Self::xml_is_tree_obj(&old_child) && !Self::xml_is_ancestor(&new_child, this.clone()) {
                    let kids = Self::xml_children_of(&this);
                    if kids.iter().any(|k| k.ptr_eq(&old_child)) {
                        self.xml_detach(&new_child);
                        let mut kids = Self::xml_children_of(&this);
                        if let Some(pos) = kids.iter().position(|k| k.ptr_eq(&old_child)) {
                            kids[pos] = new_child.clone();
                            Self::xml_set_children(&this, kids);
                            Self::xml_set_field(&new_child, "_xml_parent", this.clone());
                            Self::xml_set_field(&old_child, "_xml_parent", Value::Undefined);
                            self.xml_refresh_views(&this);
                            if matches!(&this, Value::Generic(o) if o.borrow().class == "XML") {
                                Self::xml_recompute_root(&this);
                            }
                        }
                    }
                }
                Value::Undefined
            }
            "cloneNode" => {
                let deep = args.first().map(|a| self.to_bool(a)).unwrap_or(false);
                self.xml_clone(&this, deep)
            }
            "setAttribute" => {
                let n = self.coerce_string(&args.first().cloned().unwrap_or(Value::Undefined));
                let v = args.get(1).cloned().unwrap_or(Value::Undefined);
                Self::xml_set_attr(&this, &n, v);
                Value::Undefined
            }
            "getAttribute" => {
                let n = self.coerce_string(&args.first().cloned().unwrap_or(Value::Undefined));
                Self::xml_attr_value(&this, &n).unwrap_or(Value::Undefined)
            }
            "removeAttribute" => {
                let n = self.coerce_string(&args.first().cloned().unwrap_or(Value::Undefined));
                if let Some(Value::Generic(attrs)) = Self::xml_field(&this, "_xml_attrs") {
                    let mut attrs = attrs.borrow_mut();
                    attrs.props.remove(&n);
                    attrs.order.retain(|k| k != &n);
                }
                Value::Undefined
            }
            "hasChildNodes" => Value::Bool(!Self::xml_children_of(&this).is_empty()),
            "hasAttributes" => {
                let n = match Self::xml_field(&this, "_xml_attrs") { Some(Value::Generic(a)) => a.borrow().props.len(), _ => 0 };
                Value::Bool(n > 0)
            }
            "getNamespaceForPrefix" => {
                let prefix = args.first().map(|a| self.coerce_string(a)).unwrap_or_default();
                Self::xml_lookup_namespace_uri(&this, &prefix).unwrap_or(Value::Null)
            }
            "getPrefixForNamespace" => {
                let uri = args.first().map(|a| self.coerce_string(a)).unwrap_or_default();
                let mut cur = this.clone();
                for _ in 0..32 {
                    if let Some(Value::Generic(attrs)) = Self::xml_field(&cur, "_xml_attrs") {
                        for k in attrs.borrow().order.iter().rev().cloned().collect::<Vec<_>>() {
                            if let Some(rest) = k.strip_prefix("xmlns") {
                                if attrs.borrow().props.get(&k).map(|v| self.coerce_string(v)) == Some(uri.clone()) {
                                    return Value::Str(rest.strip_prefix(':').unwrap_or("").to_string());
                                }
                            }
                        }
                    }
                    match Self::xml_field(&cur, "_xml_parent") {
                        Some(p) if !matches!(p, Value::Undefined) => cur = p,
                        _ => break,
                    }
                }
                Value::Null
            }
            "namespaceURI" => {
                let nm = Self::xml_field(&this, "_xml_name").and_then(|v| if let Value::Str(s) = v { Some(s) } else { None });
                match nm.and_then(|n| n.split_once(':').map(|(p, _)| p.to_string())) {
                    Some(p) => {
                        let mut cur = this.clone();
                        for _ in 0..32 {
                            if let Some(v) = Self::xml_attr_value(&cur, &format!("xmlns:{p}")) { return v; }
                            match Self::xml_field(&cur, "_xml_parent") {
                                Some(pp) if !matches!(pp, Value::Undefined) => cur = pp,
                                _ => break,
                            }
                        }
                        Value::Null
                    }
                    None => Value::Null,
                }
            }
            _ => Value::Undefined,
        }
    }

    fn xml_clone(&mut self, node: &Value, deep: bool) -> Value {
        let typ = Self::xml_field(node, "_xml_type").and_then(|v| if let Value::Num(n) = v { Some(n as i64) } else { None }).unwrap_or(1);
        let name = Self::xml_field(node, "_xml_name").and_then(|v| if let Value::Str(s) = v { Some(s) } else { None }).unwrap_or_default();
        let value = Self::xml_field(node, "_xml_value").and_then(|v| if let Value::Str(s) = v { Some(s) } else { None }).unwrap_or_default();
        let clone = self.xml_new_node(typ, &name, &value);
        if let Some(Value::Generic(attrs)) = Self::xml_field(node, "_xml_attrs") {
            let attrs = attrs.borrow();
            for key in &attrs.order {
                if let Some(v) = attrs.props.get(key) { Self::xml_set_attr(&clone, key, v.clone()); }
            }
        }
        if deep {
            let mut kids = Vec::new();
            for c in Self::xml_children_of(node) {
                let cc = self.xml_clone(&c, true);
                Self::xml_set_field(&cc, "_xml_parent", clone.clone());
                kids.push(cc);
            }
            Self::xml_set_children(&clone, kids);
        }
        clone
    }

    fn amf_ctor_by_ptr(&self, ptr: usize) -> Option<Value> {
        self.state.registered_ctors.get(&ptr).cloned()
    }

    /// Store a deserialized property directly (no accessors).
    fn amf_set_deserialized(&mut self, obj: &Value, name: &str, v: Value) {
        match obj {
            Value::Generic(o) => {
                let mut o = o.borrow_mut();
                if !o.order.contains(&name.to_string()) {
                    o.order.push(name.to_string());
                }
                o.props.insert(name.to_string(), v);
            }
            Value::Array(a) => {
                let mut a = a.borrow_mut();
                if let Some(idx) = parse_canonical_index(name) {
                    a.elems.insert(idx, v);
                    if !a.key_order.contains(&name.to_string()) {
                        a.key_order.push(name.to_string());
                    }
                    if idx >= a.length {
                        a.length = idx + 1;
                    }
                } else {
                    a.props.insert(name.to_string(), v);
                    if !a.key_order.contains(&name.to_string()) {
                        a.key_order.push(name.to_string());
                    }
                }
            }
            Value::Date(ms) => {
                self.state
                    .date_props
                    .entry(Rc::as_ptr(ms) as usize)
                    .or_default()
                    .insert(name.to_string(), v);
            }
            Value::Object(idx) => {
                self.state.object_props.entry(*idx).or_default().insert(name.to_string(), v);
            }
            _ => {}
        }
    }

    /// Serialize `data` (a SharedObject's data object) into LSO
    /// bytes: `TCSO` header + `(name, value, padding)` body.
    fn amf_write_lso(&mut self, data: &Value, full_name: &str) -> Vec<u8> {
        self.state.amf_deferred_error = None;
        self.state.amf_serializing = true;
        let result = self.amf_write_lso_inner(data, full_name);
        self.state.amf_serializing = false;
        result
    }

    fn amf_write_lso_inner(&mut self, data: &Value, full_name: &str) -> Vec<u8> {
        let name = full_name.rsplit('/').next().unwrap_or(full_name);
        let mut w = Amf0Writer::new();
        w.reserve_ref(); // root data object occupies handle 0
        for key in self.amf_own_keys(data) {
            let v = self.get_own_prop(data, &key);
            if matches!(v, Value::Function(_) | Value::Builtin(_)) {
                continue;
            }
            w.write_named(self, &key, &v, AmfContext::SharedObject);
            w.out.push(0x00); // padding after each element
        }
        let body = w.out;
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&[0x00, 0xBF]);
        let total = 2 + 4 + 10 + (2 + name.len()) + 3 + 1 + body.len();
        bytes.extend_from_slice(&(total as u32).to_le_bytes());
        bytes.extend_from_slice(b"TCSO\0\x04\0\0\0\0");
        bytes.extend_from_slice(&(name.len() as u16).to_be_bytes());
        bytes.extend_from_slice(name.as_bytes());
        bytes.extend_from_slice(&[0x00, 0x00, 0x00, 0x00]); // padding + format
        bytes.extend_from_slice(&body);
        bytes
    }

    /// Deserialize an LSO file into a fresh data object.
    fn amf_read_lso(&mut self, bytes: &[u8]) -> Option<Value> {
        if bytes.len() < 16 || bytes[0] != 0x00 || bytes[1] != 0xBF {
            return None;
        }
        let name_len = u16::from_be_bytes([*bytes.get(16)?, *bytes.get(17)?]) as usize;
        let body_start = 16 + 2 + name_len + 4;
        let mut reader = Amf0Reader::new(bytes.get(body_start..)?.to_vec(), AmfContext::SharedObject);
        let data = Rc::new(RefCell::new(Avm1Object {
            proto: Some(Value::Generic(self.state.proto_for("Object"))),
            class: "Object".to_string(),
            ..Default::default()
        }));
        reader.cache.push(Value::Generic(data.clone()));
        while reader.pos < reader.data.len() {
            let name = match reader.read_string() {
                Some(n) => n,
                None => return None,
            };
            let v = match reader.read_value(self) {
                Some(v) => v,
                None => return None,
            };
            self.amf_set_deserialized(&Value::Generic(data.clone()), &name, v);
            let _ = reader.byte(); // element padding
        }
        Some(Value::Generic(data))
    }

    /// Serialize LocalConnection arguments last-to-first into one
    /// byte string (shared reference table across arguments).
    fn amf_serialize_args(&mut self, args: &[Value]) -> Vec<u8> {
        self.state.amf_deferred_error = None;
        self.state.amf_serializing = true;
        let result = self.amf_serialize_args_inner(args);
        self.state.amf_serializing = false;
        result
    }

    fn amf_serialize_args_inner(&mut self, args: &[Value]) -> Vec<u8> {
        let mut w = Amf0Writer::new();
        let mut chunks: Vec<Vec<u8>> = Vec::new();
        for arg in args.iter().rev() {
            let start = w.out.len();
            w.write_value(self, arg, AmfContext::LocalConnection);
            chunks.push(w.out[start..].to_vec());
            w.out.truncate(start);
        }
        // Wire order stays last-to-first (references point
        // backwards); the reader reverses the value list.
        chunks.concat()
    }

    fn amf_deserialize_args(&mut self, bytes: &[u8]) -> Vec<Value> {
        self.state.amf_defer_dates = true;
        let mut reader = Amf0Reader::new(bytes.to_vec(), AmfContext::LocalConnection);
        let mut out = Vec::new();
        while reader.pos < reader.data.len() {
            match reader.read_value(self) {
                Some(v) => out.push(v),
                None => break,
            }
        }
        self.state.amf_defer_dates = false;
        out.reverse();
        out
    }

    /// Collect Deferred Date instances in a delivered LC
    /// payload (object keys in insertion order, array indices
    /// ascending), then initialize their script constructors
    /// in reverse collection order (Ruffle
    /// `deferred_dates.into_iter().rev()`). Construction errors
    /// abort remaining resolutions and propagate via
    /// `pending_throw`.
    fn resolve_deferred_dates(&mut self, v: &mut Value, visited: &mut std::collections::HashSet<usize>, pending: &mut Vec<(Rc<RefCell<Avm1Object>>, Rc<Avm1Function>)>) {
        if let Value::Generic(o) = v {
            let ptr = Rc::as_ptr(o) as usize;
            if !visited.insert(ptr) {
                return;
            }
            if let Some(Value::Function(f)) = o.borrow().props.get("_amf_deferred_ctor").cloned() {
                pending.push((Rc::clone(&o), f));
                return;
            }
            let keys: Vec<String> = o.borrow().order.clone();
            for k in keys {
                let slot_opt = o.borrow().props.get(&k).cloned();
                if let Some(mut slot) = slot_opt {
                    self.resolve_deferred_dates(&mut slot, visited, pending);
                    o.borrow_mut().props.insert(k, slot);
                }
            }
            return;
        }
        if let Value::Array(a) = v {
            let ptr = Rc::as_ptr(a) as usize;
            if !visited.insert(ptr) {
                return;
            }
            let mut indices: Vec<i64> = a.borrow().elems.keys().cloned().collect();
            indices.sort_unstable();
            for idx in indices {
                let slot_opt = a.borrow().elems.get(&idx).cloned();
                if let Some(mut slot) = slot_opt {
                    self.resolve_deferred_dates(&mut slot, visited, pending);
                    a.borrow_mut().elems.insert(idx, slot);
                }
            }
            let keys: Vec<String> = a.borrow().key_order.clone();
            for k in keys {
                let slot_opt = a.borrow().props.get(&k).cloned();
                if let Some(mut slot) = slot_opt {
                    self.resolve_deferred_dates(&mut slot, visited, pending);
                    a.borrow_mut().props.insert(k, slot);
                }
            }
        }
    }

    /// Enumerable own keys (numeric indices ascending, then named
    /// properties in insertion-independent order). Ruffle's hash-map
    /// order is not reproducible; this is deterministic.
    /// Ruffle `get_keys`: prototype keys first (each level in
    /// most-recently-added-first order), then own keys in
    /// most-recently-added-first order.
    fn enum_keys(&self, value: &Value) -> Vec<String> {
        self.enum_keys_depth(value, 0)
    }

    /// Uncapped enumeration for AMF0 serialization only:
    /// Ruffle's `get_keys` walks the whole prototype chain.
    fn enum_keys_uncapped(&self, value: &Value) -> Vec<String> {
        self.enum_keys_depth_cap(value, 0, 1000)
    }

    fn enum_keys_depth(&self, value: &Value, depth: usize) -> Vec<String> {
        self.enum_keys_depth_cap(value, depth, 32)
    }

    fn enum_keys_depth_cap(&self, value: &Value, depth: usize, cap: usize) -> Vec<String> {
        let mut out: Vec<String> = Vec::new();
        let proto = match value {
            Value::Generic(o) => o.borrow().proto.clone(),
            Value::Array(a) => a.borrow().proto.clone(),
            _ => None,
        };
        if depth < cap {
            if let Some(proto) = proto {
                let own: std::collections::HashSet<String> = match value {
                    Value::Generic(o) => {
                        let o = o.borrow();
                        o.props.keys().chain(o.accessors.keys()).cloned().collect()
                    }
                    Value::Array(a) => a.borrow().key_order.iter().cloned().collect(),
                    _ => std::collections::HashSet::new(),
                };
                out.extend(self.enum_keys_depth_cap(&proto, depth + 1, cap).into_iter().filter(|k| !own.contains(k)));
            }
        }
        match value {
            Value::Array(a) => {
                let a = a.borrow();
                out.extend(a.key_order.iter().filter(|k| !a.nonenum.contains(*k)).cloned().rev());
            }
            Value::Generic(o) => {
                let o = o.borrow();
                out.extend(o.order.iter().filter(|k| !o.nonenum.contains(*k)).cloned().rev());
            }
            Value::Object(idx) => {
                out.extend(self.state.object_props.get(idx).map(|m| m.keys().cloned().collect::<Vec<String>>()).unwrap_or_default());
            }
            _ => {}
        }
        out
    }

    fn instance_of(&mut self, obj: &Value, ctor: &Value) -> bool {
        let target_proto = self.get_prop(ctor, "prototype");
        if !matches!(target_proto, Value::Generic(_) | Value::Array(_)) {
            return false;
        }
        // Walk obj's prototype chain looking for target_proto.
        let mut cur = match obj {
            Value::Generic(o) => o.borrow().proto.clone(),
            Value::Array(a) => a.borrow().proto.clone(),
            Value::Date(_) => Some(Value::Generic(self.state.proto_for("Date"))),
            Value::Function(_) => Some(Value::Generic(self.state.proto_for("Function"))),
            Value::Builtin(id) => Some(Value::Generic(self.state.proto_for(id))),
            _ => return false,
        };
        for _ in 0..64 {
            let Some(p) = cur else { return false };
            if p.ptr_eq(&target_proto) {
                return true;
            }
            cur = match &p {
                Value::Generic(o) => o.borrow().proto.clone(),
                Value::Array(a) => a.borrow().proto.clone(),
                _ => None,
            };
        }
        false
    }

    fn abstract_equals(&mut self, a: &Value, b: &Value) -> bool {
        if a.ptr_eq(b) || matches!((a, b), (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null)) {
            return true;
        }
        if matches!((a, b), (Value::Undefined, Value::Null) | (Value::Null, Value::Undefined)) {
            return true;
        }
        // Number vs String
        if matches!((a, b), (Value::Num(_), Value::Str(_)) | (Value::Str(_), Value::Num(_))) {
            return self.to_num(a) == self.to_num(b);
        }
        // Boolean vs anything else: convert the boolean first.
        if matches!(a, Value::Bool(_)) && !matches!(b, Value::Bool(_)) {
            let na = self.to_num(a);
            return self.abstract_equals(&Value::Num(na), b);
        }
        if matches!(b, Value::Bool(_)) && !matches!(a, Value::Bool(_)) {
            let nb = self.to_num(b);
            return self.abstract_equals(a, &Value::Num(nb));
        }
        // Object vs primitive: ToPrimitive (valueOf) then retry, but
        // only if the coercion actually produced a primitive.
        if !a.is_primitive() && b.is_primitive() {
            let prim = self.to_primitive(a);
            if prim.is_primitive() {
                return self.abstract_equals(&prim, b);
            }
            return false;
        }
        if !b.is_primitive() && a.is_primitive() {
            let prim = self.to_primitive(b);
            if prim.is_primitive() {
                return self.abstract_equals(a, &prim);
            }
            return false;
        }
        match (a, b) {
            (Value::Num(x), Value::Num(y)) => x == y,
            (Value::Str(x), Value::Str(y)) => x == y,
            (Value::Bool(x), Value::Bool(y)) => x == y,
            _ => false,
        }
    }

    fn date_from_args(&mut self, args: &[Value]) -> f64 {
        if args.is_empty() {
            return std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_millis() as f64)
                .unwrap_or(0.0);
        }
        if args.len() == 1 {
            return self.to_num(&args[0]);
        }
        let mut get = |i: usize| -> i64 { self.to_num(&args[i]) as i64 };
        let year = get(0);
        let month = get(1).max(0) as u32;
        let day = if args.len() > 2 { get(2) } else { 1 };
        let hour = if args.len() > 3 { get(3) } else { 0 };
        let minute = if args.len() > 4 { get(4) } else { 0 };
        let second = if args.len() > 5 { get(5) } else { 0 };
        let ms = if args.len() > 6 { get(6) } else { 0 };
        let days = days_from_civil(year, month as i64 + 1, day);
        let local_offset_ms = local_timezone_offset_ms();
        (days as f64 * 86400000.0 + (hour * 3600 + minute * 60 + second) as f64 * 1000.0 + ms as f64 - local_offset_ms as f64)
    }

    fn arg_num(&mut self, args: &[Value], i: usize, default: f64) -> f64 {
        args.get(i).map(|v| self.to_num(v)).unwrap_or(default)
    }

    fn arg_str(&mut self, args: &[Value], i: usize) -> String {
        args.get(i).map(|v| self.coerce_string(v)).unwrap_or_default()
    }

    fn this_array(&self, this: &Value) -> Option<Rc<RefCell<Avm1Array>>> {
        match this {
            Value::Array(a) => Some(Rc::clone(a)),
            _ => None,
        }
    }

    fn this_string(&mut self, this: &Value) -> String {
        self.coerce_string(this)
    }

    fn call_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        // Constructors invoked as plain functions.
        if !id.contains('.') && matches!(id, "Array" | "String" | "Number" | "Boolean" | "Object" | "Date" | "Function") {
            // `super()` on a subclass: upgrade the existing
            // `this` object in place instead of building a
            // fresh array (Ruffle `ArrayBuilder::init_with_length`).
            if id == "Array" && matches!(this, Value::Generic(_)) {
                return self.array_builtin(id, this, args);
            }
            if id == "Date" {
                let ms = if args.is_empty() {
                    std::time::SystemTime::now()
                        .duration_since(std::time::UNIX_EPOCH)
                        .map(|d| d.as_millis() as f64)
                        .unwrap_or(0.0)
                } else if args.len() == 1 {
                    self.to_num(&args[0])
                } else {
                    self.date_from_args(&args)
                };
                return Value::Str(format_date_string(ms, false));
            }
            return self.construct_value_is_new(&Value::Builtin(id.to_string()), args, false);
        }
        match id {
            // Bare `addProperty`/`removeProperty`/`hasOwnProperty`
            // globals act on the current target (Ruffle resolves
            // them via the Object.prototype methods with `this`
            // = target).
            "addProperty" | "removeProperty" | "hasOwnProperty" => {
                self.object_builtin(&format!("Object.{id}"), this, args)
            }
            "MovieClip.getBytesLoaded" | "MovieClip.getBytesTotal" => {
                Value::Num(self.state.bytes_total as f64)
            }
            "Selection.addListener" => {
                if let Some(listener) = args.first() {
                    if !matches!(listener, Value::Undefined | Value::Null) && !self.state.selection_listeners.iter().any(|l| l.ptr_eq(listener)) {
                        self.state.selection_listeners.push(listener.clone());
                    }
                }
                Value::Undefined
            }
            "Selection.removeListener" => {
                if let Some(listener) = args.first() {
                    self.state.selection_listeners.retain(|l| !l.ptr_eq(listener));
                }
                Value::Undefined
            }
            "MovieClip.removeMovieClip" => {
                if let Value::Object(idx) = &this {
                    let (parent, depth) = (
                        self.display.objects[*idx].parent,
                        self.display.objects[*idx].depth,
                    );
                    if let Some(parent) = parent {
                        self.display.remove_object(parent, depth);
                    }
                }
                Value::Undefined
            }
            // ---- globals ----
            "trace" => {
                if let Some(first) = args.first() {
                    let line = if matches!(first, Value::Undefined) {
                        "undefined".to_string()
                    } else {
                        self.coerce_string(first)
                    };
                    self.state.logs.push(line);
                }
                Value::Undefined
            }
            "parseInt" => {
                let s = self.arg_str(&args, 0);
                let radix = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    self.to_int32(&args[1]) as u32
                } else {
                    0
                };
                Value::Num(parse_int_js(&s, radix))
            }
            "parseFloat" => {
                let s = self.arg_str(&args, 0);
                Value::Num(parse_float_js(&s))
            }
            "length" | "mblength" => {
                let s = if args.is_empty() { String::new() } else { self.coerce_string(&args[0]) };
                Value::Num(s.encode_utf16().count() as f64)
            }
            "ord" => {
                let s = if args.is_empty() { String::new() } else { self.coerce_string(&args[0]) };
                Value::Num(match s.encode_utf16().next() {
                    Some(u) if (0xD800..0xE000).contains(&u) => 0xFFFD as f64,
                    Some(u) => u as f64,
                    None => f64::NAN,
                })
            }
            "chr" => {
                let code = if args.is_empty() { 0 } else { self.to_int32(&args[0]) };
                Value::Str(String::from_utf16_lossy(&[code as u16]))
            }
            "isNaN" => Value::Bool(if args.is_empty() { true } else { self.to_num(&args[0]).is_nan() }),
            "isFinite" => Value::Bool(if args.is_empty() { false } else { let n = self.to_num(&args[0]); n.is_finite() }),
            "eval" => Value::Undefined,
            "escape" => Value::Str(escape_js(&self.arg_str(&args, 0))),
            "unescape" => Value::Str(unescape_js(&self.arg_str(&args, 0))),
            "ASSetPropFlags" => {
                if args.len() >= 3 {
                    let name = self.arg_str(&args, 1);
                    let flags = self.to_int32(&args[2]) as u32;
                    let clear = args.get(3).map(|v| self.to_int32(v) as u32).unwrap_or(0);
                    // Attribute bits: 1=DONT_ENUM, 2=DONT_DELETE,
                    // 4=READ_ONLY (Ruffle `property.rs`).
                    let set_nonenum = flags & 1 != 0;
                    let set_dd = flags & 2 != 0;
                    let set_ro = flags & 4 != 0;
                    let clr_nonenum = clear & 1 != 0;
                    let clr_dd = clear & 2 != 0;
                    let clr_ro = clear & 4 != 0;
                    let all_props = matches!(args.get(1), Some(Value::Null) | Some(Value::Undefined));
                    let clear_version = clear & 128 != 0;
                    // Version bits (Ruffle `VERSION_MASK` region).
                    let set_ver = (flags & 0xFFF8) as u16;
                    let clr_ver = (clear & 0xFFF8) as u16;
                    match &args[0] {
                        Value::Generic(o) => {
                            let mut o = o.borrow_mut();
                            if set_nonenum { o.nonenum.insert(name.clone()); }
                            if set_dd { o.dontdel.insert(name.clone()); }
                            if set_ro { o.readonly.insert(name.clone()); }
                            if clr_nonenum { o.nonenum.remove(&name); }
                            if clr_dd { o.dontdel.remove(&name); }
                            if clr_ro { o.readonly.remove(&name); }
                            if set_ver != 0 {
                                let e = o.version_flags.entry(name.clone()).or_insert(0);
                                *e |= set_ver;
                            }
                            if clr_ver != 0 {
                                if let Some(v) = o.version_flags.get_mut(&name) {
                                    *v &= !clr_ver;
                                }
                            }
                            if all_props && clear_version && o.class == "SharedObject prototype" {
                                for m in ["connect", "send", "flush", "close", "getSize", "setFps", "clear"] {
                                    o.version_ungated.insert(m.to_string());
                                }
                            }
                        }
                        Value::Array(a) => {
                            let mut a = a.borrow_mut();
                            if set_nonenum { a.nonenum.insert(name.clone()); }
                            if set_dd { a.dontdel.insert(name.clone()); }
                            if set_ro { a.readonly.insert(name.clone()); }
                            if clr_nonenum { a.nonenum.remove(&name); }
                            if clr_dd { a.dontdel.remove(&name); }
                            if clr_ro { a.readonly.remove(&name); }
                            if set_ver != 0 {
                                let e = a.version_flags.entry(name.clone()).or_insert(0);
                                *e |= set_ver;
                            }
                            if clr_ver != 0 {
                                if let Some(v) = a.version_flags.get_mut(&name) {
                                    *v &= !clr_ver;
                                }
                            }
                        }
                        _ => {}
                    }
                }
                Value::Undefined
            }
            "fscommand" | "loadMovie" | "loadMovieNum" | "unloadMovie" | "unloadMovieNum"
            | "XMLNode" | "XMLSocket" | "LocalConnection" | "Sound" | "SharedObject"
            | "System" | "Key" | "Mouse" | "Stage" | "Selection" | "TextField" | "TextFormat"
            | "Color" | "MovieClip" | "Button" | "Sprite" | "Video" | "NetStream"
            | "NetConnection" | "LoadVars" => {
                if is_array_ctor_name(id) {
                    Value::Generic(make_generic(&mut *self.state, id))
                } else {
                    Value::Undefined
                }
            }
            _ => self.call_class_builtin(id, this, args),
        }
    }

    fn call_class_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        match id.split('.').next().unwrap_or("") {
            "Math" => self.math_builtin(id, args),
            "Array" => self.array_builtin(id, this, args),
            "String" => self.string_builtin(id, this, args),
            "Number" => self.number_builtin(id, this, args),
            "Boolean" => self.boolean_builtin(id, this, args),
            "Object" => self.object_builtin(id, this, args),
            "Date" => self.date_builtin(id, this, args),
            "Function" => self.function_builtin(id, this, args),
            "LoadVars" => self.loadvars_builtin(id, this, args),
            "LocalConnection" => self.local_connection_builtin(id, this, args),
            "SharedObject" => self.shared_object_builtin(id, this, args),
            "XML" | "XMLNode" => self.xml_builtin(id, this, args),
            "flash" => self.flash_geom_builtin(id, this, args),
            _ => Value::Undefined,
        }
    }

    fn geom_num(&mut self, this: &Value, name: &str) -> f64 {
        let v = self.get_prop(this, name);
        self.to_num(&v)
    }

    fn geom_set(&mut self, this: &Value, name: &str, v: Value) {
        self.set_prop(this, name, v);
    }

    fn matrix_ctor(&mut self, this: &Value, args: &[Value]) {
        if args.is_empty() {
            self.matrix_identity(this);
            return;
        }
        for (i, name) in ["a", "b", "c", "d", "tx", "ty"].iter().enumerate() {
            self.geom_set(this, name, args.get(i).cloned().unwrap_or(Value::Undefined));
        }
    }

    fn matrix_identity(&mut self, this: &Value) {
        // Assignment order affects enumeration (Ruffle Matrix.as).
        self.geom_set(this, "d", Value::Num(1.0));
        self.geom_set(this, "a", Value::Num(1.0));
        self.geom_set(this, "c", Value::Num(0.0));
        self.geom_set(this, "b", Value::Num(0.0));
        self.geom_set(this, "ty", Value::Num(0.0));
        self.geom_set(this, "tx", Value::Num(0.0));
    }

    fn point_ctor(&mut self, this: &Value, args: &[Value]) {
        if args.is_empty() {
            self.geom_set(this, "y", Value::Num(0.0));
            self.geom_set(this, "x", Value::Num(0.0));
            return;
        }
        self.geom_set(this, "x", args.first().cloned().unwrap_or(Value::Undefined));
        self.geom_set(this, "y", args.get(1).cloned().unwrap_or(Value::Undefined));
    }

    fn make_point(&mut self, x: f64, y: f64) -> Value {
        let inst = Value::Generic(Rc::new(RefCell::new(Avm1Object {
            proto: Some(Value::Generic(self.state.proto_for("flash.geom.Point"))),
            class: "flash.geom.Point".to_string(),
            ..Default::default()
        })));
        self.geom_set(&inst, "x", Value::Num(x));
        self.geom_set(&inst, "y", Value::Num(y));
        inst
    }

    fn flash_geom_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let parts: Vec<&str> = id.split('.').collect();
        if parts.len() >= 2 && parts[1] == "external" {
            return self.external_interface_builtin(id, this, args);
        }
        // parts: ["flash", "geom", <Class>, <method>?]
        if parts.len() == 3 {
            // Plain-call constructor (e.g. via `.call(this, ...)`):
            // set properties on an object `this`, else build one.
            let target = if matches!(this, Value::Generic(_) | Value::Array(_) | Value::Object(_)) {
                this
            } else {
                return self.construct_value_is_new(&Value::Builtin(id.to_string()), args, true);
            };
            match parts[2] {
                "Matrix" => self.matrix_ctor(&target, &args),
                "Point" => self.point_ctor(&target, &args),
                "BlurFilter" => {
                    let mut o = match &target {
                        Value::Generic(o) => o.borrow_mut(),
                        _ => return Value::Undefined,
                    };
                    for (i, (key, def)) in [("blurX", 4.0), ("blurY", 4.0), ("strength", 8.0)].iter().enumerate() {
                        let v = args.get(i).map(|a| self.to_num(a)).unwrap_or(*def);
                        if !o.props.contains_key(*key) {
                            o.order.push(key.to_string());
                        }
                        o.props.insert(key.to_string(), Value::Num(v));
                    }
                }
                _ => {}
            }
            return Value::Undefined;
        }
        if parts.len() != 4 {
            return Value::Undefined;
        }
        match (parts[2], parts[3]) {
            ("Matrix", "concat") => {
                let m = args.first().cloned().unwrap_or(Value::Undefined);
                let (a, b, c, d, tx, ty) = (self.geom_num(&this, "a"), self.geom_num(&this, "b"), self.geom_num(&this, "c"), self.geom_num(&this, "d"), self.geom_num(&this, "tx"), self.geom_num(&this, "ty"));
                let (ma, mb, mc, md, mtx, mty) = (self.geom_num(&m, "a"), self.geom_num(&m, "b"), self.geom_num(&m, "c"), self.geom_num(&m, "d"), self.geom_num(&m, "tx"), self.geom_num(&m, "ty"));
                let mut na = a * ma;
                let mut nd = d * md;
                let mut nb = 0.0;
                let mut nc = 0.0;
                let mut ntx = tx * ma + mtx;
                let mut nty = ty * md + mty;
                if b != 0.0 || c != 0.0 || mb != 0.0 || mc != 0.0 {
                    na += b * mc;
                    nd += c * mb;
                    nb += a * mb + b * md;
                    nc += c * ma + d * mc;
                    ntx += ty * mc;
                    nty += tx * mb;
                }
                self.geom_set(&this, "a", Value::Num(na));
                self.geom_set(&this, "b", Value::Num(nb));
                self.geom_set(&this, "c", Value::Num(nc));
                self.geom_set(&this, "d", Value::Num(nd));
                self.geom_set(&this, "tx", Value::Num(ntx));
                self.geom_set(&this, "ty", Value::Num(nty));
                Value::Undefined
            }
            ("Matrix", "identity") => { self.matrix_identity(&this); Value::Undefined }
            ("Matrix", "invert") => {
                let (a, b, c, d) = (self.geom_num(&this, "a"), self.geom_num(&this, "b"), self.geom_num(&this, "c"), self.geom_num(&this, "d"));
                if b == 0.0 && c == 0.0 {
                    let na = 1.0 / a;
                    let nd = 1.0 / d;
                    self.geom_set(&this, "a", Value::Num(na));
                    self.geom_set(&this, "d", Value::Num(nd));
                    self.geom_set(&this, "c", Value::Num(0.0));
                    self.geom_set(&this, "b", Value::Num(0.0));
                    let ntx = -na * self.geom_num(&this, "tx");
                    let nty = -nd * self.geom_num(&this, "ty");
                    self.geom_set(&this, "tx", Value::Num(ntx));
                    self.geom_set(&this, "ty", Value::Num(nty));
                    return Value::Undefined;
                }
                let det = a * d - b * c;
                if det == 0.0 {
                    self.matrix_identity(&this);
                    return Value::Undefined;
                }
                let inv = 1.0 / det;
                self.geom_set(&this, "a", Value::Num(d * inv));
                self.geom_set(&this, "b", Value::Num(-b * inv));
                self.geom_set(&this, "c", Value::Num(-c * inv));
                self.geom_set(&this, "d", Value::Num(a * inv));
                let (ty, tx) = (self.geom_num(&this, "ty"), self.geom_num(&this, "tx"));
                let pt = self.make_point(tx, ty);
                let pt = self.delta_transform_point(&this, &pt);
                let (px, py) = (self.geom_num(&pt, "x"), self.geom_num(&pt, "y"));
                self.geom_set(&this, "tx", Value::Num(-px));
                self.geom_set(&this, "ty", Value::Num(-py));
                Value::Undefined
            }
            ("Matrix", "rotate") => {
                let angle = self.to_num(&args.first().cloned().unwrap_or(Value::Undefined));
                let (cos, sin) = (angle.cos(), angle.sin());
                let m = self.construct_value_is_new(&Value::Builtin("flash.geom.Matrix".into()), vec![Value::Num(cos), Value::Num(sin), Value::Num(-sin), Value::Num(cos), Value::Num(0.0), Value::Num(0.0)], true);
                let concat = self.get_prop(&this, "concat");
                self.call_value(&concat, this, vec![m])
            }
            ("Matrix", "scale") => {
                let (sx, sy) = (self.to_num(&args.first().cloned().unwrap_or(Value::Undefined)), self.to_num(&args.get(1).cloned().unwrap_or(Value::Undefined)));
                let m = self.construct_value_is_new(&Value::Builtin("flash.geom.Matrix".into()), vec![Value::Num(sx), Value::Num(0.0), Value::Num(0.0), Value::Num(sy), Value::Num(0.0), Value::Num(0.0)], true);
                let concat = self.get_prop(&this, "concat");
                self.call_value(&concat, this, vec![m])
            }
            ("Matrix", "translate") => {
                let tx = self.to_num(&args.first().cloned().unwrap_or(Value::Undefined));
                let ty = self.to_num(&args.get(1).cloned().unwrap_or(Value::Undefined));
                let ntx = self.geom_num(&this, "tx") + tx;
                let nty = self.geom_num(&this, "ty") + ty;
                self.geom_set(&this, "tx", Value::Num(ntx));
                self.geom_set(&this, "ty", Value::Num(nty));
                Value::Undefined
            }
            ("Matrix", "clone") => {
                let (a, b, c, d, tx, ty) = (self.geom_num(&this, "a"), self.geom_num(&this, "b"), self.geom_num(&this, "c"), self.geom_num(&this, "d"), self.geom_num(&this, "tx"), self.geom_num(&this, "ty"));
                self.construct_value_is_new(&Value::Builtin("flash.geom.Matrix".into()), vec![Value::Num(a), Value::Num(b), Value::Num(c), Value::Num(d), Value::Num(tx), Value::Num(ty)], true)
            }
            ("Matrix", "createBox") => {
                let (scale_x, scale_y) = (self.to_num(&args.first().cloned().unwrap_or(Value::Undefined)), self.to_num(&args.get(1).cloned().unwrap_or(Value::Undefined)));
                let rotation = args.get(2).cloned().unwrap_or(Value::Undefined);
                let tx = if args.len() < 4 { Value::Num(0.0) } else { args[3].clone() };
                let ty = if args.len() < 5 { Value::Num(0.0) } else { args[4].clone() };
                let ident = self.get_prop(&this, "identity");
                self.call_value(&ident, this.clone(), Vec::new());
                let rot = self.get_prop(&this, "rotate");
                self.call_value(&rot, this.clone(), vec![rotation]);
                let sc = self.get_prop(&this, "scale");
                self.call_value(&sc, this.clone(), vec![Value::Num(scale_x), Value::Num(scale_y)]);
                self.geom_set(&this, "tx", tx);
                self.geom_set(&this, "ty", ty);
                Value::Undefined
            }
            ("Matrix", "createGradientBox") => {
                let (w, h) = (self.to_num(&args.first().cloned().unwrap_or(Value::Undefined)), self.to_num(&args.get(1).cloned().unwrap_or(Value::Undefined)));
                let rotation = if args.len() < 3 { Value::Num(0.0) } else { args[2].clone() };
                let tx = if args.len() < 4 { Value::Num(0.0) } else { args[3].clone() };
                let ty = if args.len() < 5 { Value::Num(0.0) } else { args[4].clone() };
                let sum_y = self.add_values(&ty, &Value::Num(h / 2.0));
                let box_y = self.to_num(&sum_y);
                let sum_x = self.add_values(&tx, &Value::Num(w / 2.0));
                let box_x = self.to_num(&sum_x);
                let cb = self.get_prop(&this, "createBox");
                self.call_value(&cb, this, vec![Value::Num(w / 1638.4), Value::Num(h / 1638.4), rotation, Value::Num(box_x), Value::Num(box_y)])
            }
            ("Matrix", "deltaTransformPoint") => {
                let pt = args.first().cloned().unwrap_or(Value::Undefined);
                self.delta_transform_point(&this, &pt)
            }
            ("Matrix", "transformPoint") => {
                let pt = args.first().cloned().unwrap_or(Value::Undefined);
                let (x, y) = (self.geom_num(&this, "a") * self.geom_num(&pt, "x") + self.geom_num(&this, "c") * self.geom_num(&pt, "y"), self.geom_num(&this, "d") * self.geom_num(&pt, "y") + self.geom_num(&this, "b") * self.geom_num(&pt, "x"));
                let (tx, ty) = (self.geom_num(&this, "tx"), self.geom_num(&this, "ty"));
                self.make_point(x + tx, y + ty)
            }
            ("Matrix", "toString") => {
                let vals: Vec<String> = ["a", "b", "c", "d", "tx", "ty"].iter().map(|n| { let v = self.get_prop(&this, n); self.coerce_string(&v) }).collect();
                Value::Str(format!("(a={}, b={}, c={}, d={}, tx={}, ty={})", vals[0], vals[1], vals[2], vals[3], vals[4], vals[5]))
            }
            ("Point", "add") => {
                let pt = args.first().cloned().unwrap_or(Value::Undefined);
                let (x, y) = (self.geom_num(&this, "x") + self.geom_num(&pt, "x"), self.geom_num(&this, "y") + self.geom_num(&pt, "y"));
                self.make_point(x, y)
            }
            ("Point", "subtract") => {
                let pt = args.first().cloned().unwrap_or(Value::Undefined);
                let (x, y) = (self.geom_num(&this, "x") - self.geom_num(&pt, "x"), self.geom_num(&this, "y") - self.geom_num(&pt, "y"));
                self.make_point(x, y)
            }
            ("Point", "equals") => {
                let pt = args.first().cloned().unwrap_or(Value::Undefined);
                Value::Bool(self.geom_num(&this, "x") == self.geom_num(&pt, "x") && self.geom_num(&this, "y") == self.geom_num(&pt, "y"))
            }
            ("Point", "clone") => {
                let (x, y) = (self.geom_num(&this, "x"), self.geom_num(&this, "y"));
                self.make_point(x, y)
            }
            ("Point", "toString") => {
                let x = self.get_prop(&this, "x");
                let xs = self.coerce_string(&x);
                let y = self.get_prop(&this, "y");
                let ys = self.coerce_string(&y);
                Value::Str(format!("({}, {})", xs, ys))
            }
            _ => Value::Undefined,
        }
    }

    fn ei_length(&mut self, v: &Value) -> i64 {
        let len = self.get_prop(v, "length");
        self.to_num(&len) as i64
    }

    fn ei_array_to_xml(&mut self, v: &Value) -> String {
        let mut out = String::from("<array>");
        let len = self.ei_length(v);
        for i in 0..len {
            let el = self.get_prop(v, &i.to_string());
            out.push_str(&format!("<property id=\"{}\">{}</property>", i, self.ei_to_xml(&el)));
        }
        out.push_str("</array>");
        out
    }

    fn ei_to_xml(&mut self, value: &Value) -> String {
        match value {
            Value::Undefined => return "<undefined/>".to_string(),
            Value::Null => return "<null/>".to_string(),
            Value::Bool(true) => return "<true/>".to_string(),
            Value::Bool(false) => return "<false/>".to_string(),
            Value::Num(_) => return format!("<number>{}</number>", self.coerce_string(value)),
            Value::Str(_) => {
                let s = self.coerce_string(value);
                let esc = s.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&apos;").replace('<', "&lt;").replace('>', "&gt;");
                // `_escapeXML("")` returns Null, and AS `+` renders
                // Null as "null".
                let esc = if esc.is_empty() { "null".to_string() } else { esc };
                return format!("<string>{}</string>", esc);
            }
            _ => {}
        }
        // `hasOwnProperty("length")` -> array form.
        let hop = self.get_prop(value, "hasOwnProperty");
        let has_len = if matches!(hop, Value::Builtin(_) | Value::Function(_)) {
            let r = self.call_value(&hop, value.clone(), vec![Value::Str("length".to_string())]);
            self.to_bool(&r)
        } else {
            false
        };
        if has_len {
            return self.ei_array_to_xml(value);
        }
        if matches!(value, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_) | Value::Builtin(_)) {
            return self.ei_object_to_xml(value);
        }
        "<null/>".to_string()
    }

    fn ei_object_to_xml(&mut self, v: &Value) -> String {
        let mut out = String::from("<object>");
        for prop in self.enum_keys(v) {
            let el = self.get_prop(v, &prop);
            out.push_str(&format!("<property id=\"{}\">{}</property>", prop, self.ei_to_xml(&el)));
        }
        out.push_str("</object>");
        out
    }

    fn external_interface_builtin(&mut self, id: &str, _this: Value, args: Vec<Value>) -> Value {
        match id.rsplit('.').next().unwrap_or("") {
            "_escapeXML" | "escapeXML" => {
                let Some(arg) = args.first().cloned() else { return Value::Null };
                let s = self.coerce_string(&arg);
                let out = s.replace('&', "&amp;").replace('"', "&quot;").replace('\'', "&apos;").replace('<', "&lt;").replace('>', "&gt;");
                if out.is_empty() { Value::Null } else { Value::Str(out) }
            }
            "_unescapeXML" | "unescapeXML" => {
                let Some(arg) = args.first().cloned() else { return Value::Null };
                let s = self.coerce_string(&arg);
                let out = s.replace("&gt;", ">").replace("&lt;", "<").replace("&apos;", "'").replace("&quot;", "\"").replace("&amp;", "&");
                if out.is_empty() { Value::Null } else { Value::Str(out) }
            }
            "_toXML" => Value::Str(self.ei_to_xml(&args.first().cloned().unwrap_or(Value::Undefined))),
            "_arrayToXML" => {
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                Value::Str(self.ei_array_to_xml(&v))
            }
            "_argumentsToXML" => {
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                let mut out = String::from("<arguments>");
                let len = self.ei_length(&v);
                for i in 1..len {
                    let el = self.get_prop(&v, &i.to_string());
                    out.push_str(&self.ei_to_xml(&el));
                }
                out.push_str("</arguments>");
                Value::Str(out)
            }
            "_objectToXML" => {
                let v = args.first().cloned().unwrap_or(Value::Undefined);
                Value::Str(self.ei_object_to_xml(&v))
            }
            "_arrayToAS" | "_argumentsToAS" => Value::Array(make_array(&mut *self.state)),
            "_objectToAS" => Value::Generic(make_generic(&mut *self.state, "Object")),
            "_toAS" => {
                let node = args.first().cloned().unwrap_or(Value::Undefined);
                let nn = self.get_prop(&node, "nodeName");
                // Ruffle AS: `type == "null"` (valueOf-only).
                if self.abstract_equals(&nn, &Value::Str("null".into())) { Value::Null }
                else if self.abstract_equals(&nn, &Value::Str("true".into())) { Value::Bool(true) }
                else if self.abstract_equals(&nn, &Value::Str("false".into())) { Value::Bool(false) }
                else if self.abstract_equals(&nn, &Value::Str("string".into())) {
                    let fc = self.get_prop(&node, "firstChild");
                    Value::Str(self.coerce_string(&fc))
                }
                else if self.abstract_equals(&nn, &Value::Str("number".into())) {
                    let fc = self.get_prop(&node, "firstChild");
                    let cs = self.coerce_string(&fc);
                    // Ruffle AS `Number(x)` trims leading only.
                    Value::Num(parse_float_strict(cs.trim_start()).unwrap_or(f64::NAN))
                }
                else if self.abstract_equals(&nn, &Value::Str("array".into())) { Value::Array(make_array(&mut *self.state)) }
                else if self.abstract_equals(&nn, &Value::Str("object".into())) { Value::Generic(make_generic(&mut *self.state, "Object")) }
                else if self.abstract_equals(&nn, &Value::Str("arguments".into())) { Value::Array(make_array(&mut *self.state)) }
                else { Value::Undefined }
            }
            "_arrayToJS" | "_objectToJS" | "_toJS" | "_evalJS" | "_callOut" | "_initJS" | "_useSetReturnValueHack" | "_objectID" | "_callIn" => Value::Undefined,
            "_addCallback" => Value::Bool(true),
            "call" => Value::Null,
            "addCallback" => Value::Bool(true),
            "jsQuoteString" | "_jsQuoteString" => {
                // Ruffle: missing/null/undefined arg -> Null;
                // escape `\\`, `"`, LF, CR; empty result -> Null.
                let Some(arg) = args.first().cloned() else {
                    return Value::Null;
                };
                let s = self.coerce_string(&arg);
                let mut out = String::with_capacity(s.len());
                for ch in s.chars() {
                    match ch {
                        '"' => out.push_str("\\\""),
                        '\n' => out.push_str("\\n"),
                        '\r' => out.push_str("\\r"),
                        _ => out.push(ch),
                    }
                }
                if out.is_empty() { Value::Null } else { Value::Str(out) }
            }
            _ => Value::Undefined,
        }
    }

    fn delta_transform_point(&mut self, this: &Value, pt: &Value) -> Value {
        let y = self.geom_num(this, "d") * self.geom_num(pt, "y") + self.geom_num(this, "b") * self.geom_num(pt, "x");
        let x = self.geom_num(this, "a") * self.geom_num(pt, "x") + self.geom_num(this, "c") * self.geom_num(pt, "y");
        self.make_point(x, y)
    }

    /// `+` semantics for the createGradientBox box offsets.
    fn add_values(&mut self, a: &Value, b: &Value) -> Value {
        if matches!(self.to_primitive(a), Value::Str(_)) || matches!(self.to_primitive(b), Value::Str(_)) {
            Value::Str(format!("{}{}", self.coerce_string(a), self.coerce_string(b)))
        } else {
            Value::Num(self.to_num(a) + self.to_num(b))
        }
    }

    /// LocalConnection registry key: `_`-prefixed names are used
    /// as-is (lowercased); others get the superdomain prefix.
    fn lc_key(name: &str) -> String {
        let lower = name.to_ascii_lowercase();
        if lower.starts_with('_') {
            lower
        } else {
            format!("localhost:{lower}")
        }
    }

    fn local_connection_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        match name {
            "connect" => {
                let Some(Value::Str(s)) = args.first() else {
                    return Value::Bool(false);
                };
                if s.is_empty() || s.contains(':') {
                    return Value::Bool(false);
                }
                let key = Self::lc_key(s);
                if self.state.local_connections.contains_key(&key) {
                    return Value::Bool(false);
                }
                let Value::Generic(o) = &this else {
                    return Value::Bool(false);
                };
                let ptr = Rc::as_ptr(o) as usize;
                if self.state.lc_keys.contains_key(&ptr) {
                    return Value::Bool(false);
                }
                self.state.local_connections.insert(key.clone(), this.clone());
                self.state.lc_keys.insert(ptr, key);
                Value::Bool(true)
            }
            "close" => {
                if let Value::Generic(o) = &this {
                    let ptr = Rc::as_ptr(o) as usize;
                    if let Some(key) = self.state.lc_keys.remove(&ptr) {
                        self.state.local_connections.remove(&key);
                    }
                }
                Value::Undefined
            }
            "domain" => Value::Str("localhost".to_string()),
            "isPerUser" => Value::Undefined,
            "send" => self.lc_send(this, args),
            _ => Value::Undefined,
        }
    }

    fn lc_send(&mut self, sender: Value, args: Vec<Value>) -> Value {
        let Some(Value::Str(target)) = args.first().cloned() else {
            return Value::Bool(false);
        };
        let Some(Value::Str(method)) = args.get(1).cloned() else {
            return Value::Bool(false);
        };
        if target.is_empty() || method.is_empty() {
            return Value::Bool(false);
        }
        if matches!(
            method.as_str(),
            "send" | "connect" | "close" | "allowDomain" | "allowInsecureDomain" | "domain"
        ) {
            return Value::Bool(false);
        }
        let key = Self::lc_key(&target);
        let call_args = args.into_iter().skip(2).collect::<Vec<_>>();
        let bytes = self.amf_serialize_args(&call_args);
        let deferred = self.state.amf_deferred_error.take();
        if self.state.local_connections.contains_key(&key) {
            let target = self.state.local_connections.get(&key).cloned().unwrap_or(Value::Undefined);
            self.state.lc_queue.push(QueuedLcMessage {
                target,
                method,
                args: Vec::new(),
                bytes,
                is_status: false,
            });
        } else {
            let event = self.lc_status_event("failed");
            self.state.lc_queue.push(QueuedLcMessage {
                target: sender,
                method: String::new(),
                args: vec![Value::Generic(event)],
                bytes: Vec::new(),
                is_status: true,
            });
        }
        // The message was still delivered; the deferred XML
        // attribute conversion error now throws from `send`.
        if let Some(err) = deferred {
            self.state.pending_throw = Some(err);
        }
        Value::Bool(true)
    }

    fn lc_status_event(&mut self, level: &str) -> Rc<RefCell<Avm1Object>> {
        let o = Rc::new(RefCell::new(Avm1Object {
            proto: Some(Value::Generic(self.state.proto_for("Object"))),
            class: "Object".to_string(),
            ..Default::default()
        }));
        {
            let mut o = o.borrow_mut();
            o.props.insert("level".to_string(), Value::Str(level.to_string()));
            o.order.push("level".to_string());
        }
        o
    }

    /// Deliver queued LocalConnection messages (method calls and
    /// `onStatus` failures), mirroring Ruffle's
    /// `update_connections` after each frame.
    fn deliver_lc_queue(&mut self) {
        if self.state.lc_queue.is_empty() {
            return;
        }
        let messages = std::mem::take(&mut self.state.lc_queue);
        for msg in messages {
            if msg.is_status {
                let handler = raw_get_prop(&*self.state, &msg.target, "onStatus");
                if matches!(handler, Value::Function(_) | Value::Builtin(_)) {
                    self.call_value(&handler, msg.target.clone(), msg.args);
                }
            } else {
                let handler = raw_get_prop(&*self.state, &msg.target, &msg.method);
                if matches!(handler, Value::Function(_) | Value::Builtin(_)) {
                    let args = if msg.bytes.is_empty() {
                        msg.args
                    } else {
                        self.amf_deserialize_args(&msg.bytes)
                    };
                    let mut args = args;
                    self.call_value(&handler, msg.target, args.clone());
                    // A throwing callback skips deferred
                    // initialization (Ruffle `callback_result` Err).
                    if self.state.pending_throw.is_some() {
                        continue;
                    }
                    // Ruffle resolves Deferred AMF0 values (Date
                    // construction) only after the callback returns,
                    // in reverse deserialization order.
                    // Ruffle deserializes arguments in wire order
                    // (the reverse of call order), collecting
                    // deferred dates in that order, then initializes
                    // them `.rev()`. Object keys are visited in
                    // `order`, which deserialization already filled
                    // in wire order.
                    let mut visited = std::collections::HashSet::new();
                    let mut pending: Vec<(Rc<RefCell<Avm1Object>>, Rc<Avm1Function>)> = Vec::new();
                    for a in args.iter_mut().rev() {
                        self.resolve_deferred_dates(a, &mut visited, &mut pending);
                    }
                    for (o, f) in pending.into_iter().rev() {
                        if self.state.pending_throw.is_some() {
                            break;
                        }
                        {
                            let mut o = o.borrow_mut();
                            o.props.remove("_amf_deferred_ctor");
                            o.props.remove("_amf_deferred_ms");
                            o.order.retain(|k| k != "_amf_deferred_ctor" && k != "_amf_deferred_ms");
                            o.nonenum.remove("_amf_deferred_ctor");
                            o.nonenum.remove("_amf_deferred_ms");
                        }
                        let this = Value::Generic(Rc::clone(&o));
                        let ft = self.frame_time;
                        let _ = call_avm1_function(self.display, &mut *self.state, self.tid, f, Vec::new(), ft, this.clone(), false, this, 1, true);
                        // Ruffle `handle_deferred_date_constructor_error`:
                        // thrown values are surfaced as `undefined`.
                        if self.state.pending_throw.is_some() {
                            self.state.pending_throw = Some(Value::Undefined);
                        }
                    }
                }
            }
        }
    }

    fn shared_object_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        match name {
            "getLocal" => {
                let Some(Value::Str(n)) = args.first().cloned() else {
                    return Value::Undefined;
                };
                // Only the boolean `true` is secure (no
                // coercion); secure SOs return null here.
                if matches!(args.get(2), Some(Value::Bool(true))) {
                    return Value::Null;
                }
                self.so_get_local(&n)
            }
            "getRemote" => Value::Undefined,
            "deleteAll" => Value::Bool(false),
            "getDiskUsage" => Value::Num(0.0),
            "connect" | "send" => Value::Bool(false),
            "close" => Value::Undefined,
            "setFps" => Value::Undefined,
            "clear" => {
                if let Value::Generic(o) = &this {
                    let ptr = Rc::as_ptr(o) as usize;
                    if let Some(full) = self.state.so_names.get(&ptr).cloned() {
                        self.state.shared_object_storage.remove(&full);
                    }
                    let mut o = o.borrow_mut();
                    if let Some(Value::Generic(data)) = o.props.get("data").cloned() {
                        let mut data = data.borrow_mut();
                        data.props.clear();
                        data.order.clear();
                    }
                }
                Value::Undefined
            }
            "flush" => self.so_flush(this),
            "getSize" => {
                if let Value::Generic(o) = &this {
                    let ptr = Rc::as_ptr(o) as usize;
                    if let Some(full) = self.state.so_names.get(&ptr).cloned() {
                        let data = o.borrow().props.get("data").cloned().unwrap_or(Value::Undefined);
                        if !matches!(data, Value::Undefined) && !self.amf_own_keys(&data).is_empty() {
                            return Value::Num(self.amf_write_lso(&data, &full).len() as f64);
                        }
                    }
                }
                Value::Num(0.0)
            }
            _ => Value::Undefined,
        }
    }

    fn so_get_local(&mut self, name: &str) -> Value {
        if let Some(v) = self.state.shared_objects.get(name).cloned() {
            return v;
        }
        let o = Rc::new(RefCell::new(Avm1Object {
            proto: Some(Value::Generic(self.state.proto_for("SharedObject"))),
            class: "SharedObject".to_string(),
            ..Default::default()
        }));
        let ptr = Rc::as_ptr(&o) as usize;
        self.state.so_names.insert(ptr, name.to_string());
        let data = if let Some(bytes) = self.state.shared_object_storage.get(name).cloned() {
            self.amf_read_lso(&bytes)
                .unwrap_or_else(|| Value::Generic(self.amf_make_plain("Object")))
        } else {
            Value::Generic(self.amf_make_plain("Object"))
        };
        {
            let mut o = o.borrow_mut();
            o.props.insert("data".to_string(), data);
            o.order.push("data".to_string());
        }
        let v = Value::Generic(o);
        self.state.shared_objects.insert(name.to_string(), v.clone());
        v
    }

    fn so_flush(&mut self, this: Value) -> Value {
        let Value::Generic(o) = &this else {
            return Value::Bool(false);
        };
        let ptr = Rc::as_ptr(o) as usize;
        let Some(full) = self.state.so_names.get(&ptr).cloned() else {
            return Value::Bool(false);
        };
        let data = o.borrow().props.get("data").cloned().unwrap_or(Value::Undefined);
        if matches!(data, Value::Undefined) {
            return Value::Bool(false);
        }
        if self.amf_own_keys(&data).is_empty() {
            self.state.shared_object_storage.remove(&full);
        } else {
            let bytes = self.amf_write_lso(&data, &full);
            if let Some(err) = self.state.amf_deferred_error.take() {
                self.state.pending_throw = Some(err);
            }
            self.state.shared_object_storage.insert(full, bytes);
        }
        Value::Bool(true)
    }

    fn loadvars_builtin(&mut self, id: &str, this: Value, _args: Vec<Value>) -> Value {
        if id.ends_with(".toString") {
            // Ruffle `LoadVars.toString`: enumerable keys in
            // enumeration order, `escape(key)=escape(value)` joined
            // by `&`; coercion errors propagate.
            let keys = self.enum_keys(&this);
            let mut out = String::new();
            for (i, k) in keys.iter().enumerate() {
                if i > 0 {
                    out.push('&');
                }
                let v = self.get_prop(&this, k);
                out.push_str(&escape_js(k));
                out.push('=');
                out.push_str(&escape_js(&self.coerce_string(&v)));
            }
            return Value::Str(out);
        }
        Value::Undefined
    }

    fn math_builtin(&mut self, id: &str, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        let a = self.arg_num(&args, 0, f64::NAN);
        let b = self.arg_num(&args, 1, f64::NAN);
        let num = match name {
            "abs" => a.abs(),
            "acos" => a.acos(),
            "asin" => a.asin(),
            "atan" => a.atan(),
            "atan2" => a.atan2(b),
            "ceil" => a.ceil(),
            "cos" => a.cos(),
            "exp" => a.exp(),
            "floor" => a.floor(),
            "log" => a.ln(),
            "max" | "min" => {
                let nums: Vec<f64> = args.iter().map(|v| self.to_num(v)).collect();
                if nums.iter().any(|n| n.is_nan()) {
                    f64::NAN
                } else if name == "max" {
                    nums.into_iter().fold(f64::NEG_INFINITY, f64::max)
                } else {
                    nums.into_iter().fold(f64::INFINITY, f64::min)
                }
            }
            "pow" => a.powf(b),
            "random" => {
                self.rng_state = self
                    .rng_state
                    .wrapping_mul(6364136223846793005)
                    .wrapping_add(1442695040888963407);
                ((self.rng_state >> 11) as f64) / ((1u64 << 53) as f64)
            }
            "round" => {
                if a.is_nan() || a.is_infinite() {
                    a
                } else if a >= 0.0 {
                    a.floor() + if a.fract() >= 0.5 { 1.0 } else { 0.0 }
                } else {
                    a.ceil() - if (-a).fract() >= 0.5 { 1.0 } else { 0.0 }
                }
            }
            "sin" => a.sin(),
            "sqrt" => a.sqrt(),
            "tan" => a.tan(),
            _ => f64::NAN,
        };
        Value::Num(num)
    }

    /// Standard `sort_compare` for given option bits (Ruffle
    /// `sort_compare`): NUMERIC only for two numbers (NaN last),
    /// otherwise string comparison with optional SWF case fold.
    fn sort_compare_value(&mut self, a: &Value, b: &Value, options: i32) -> std::cmp::Ordering {
        let ord = if options & 16 != 0 && matches!(a, Value::Num(_)) && matches!(b, Value::Num(_)) {
            let (Value::Num(x), Value::Num(y)) = (a, b) else { unreachable!() };
            if x.is_nan() && y.is_nan() {
                std::cmp::Ordering::Equal
            } else if x.is_nan() {
                std::cmp::Ordering::Greater
            } else if y.is_nan() {
                std::cmp::Ordering::Less
            } else {
                x.partial_cmp(y).unwrap_or(std::cmp::Ordering::Equal)
            }
        } else {
            let (sx, sy) = (self.sort_key(a), self.sort_key(b));
            if options & 1 != 0 {
                sx.encode_utf16()
                    .map(|u| swf_case_unit(u, LOWERCASE_TABLE_RUNS))
                    .cmp(sy.encode_utf16().map(|u| swf_case_unit(u, LOWERCASE_TABLE_RUNS)))
            } else {
                sx.cmp(&sy)
            }
        };
        if options & 2 != 0 { ord.reverse() } else { ord }
    }

    /// Ruffle's `qsort`: leftmost pivot, explicit partition stack.
    fn qsort_entries(&mut self, entries: &mut [(i64, Value)], compare: &mut dyn FnMut(&mut Self, &Value, &Value) -> std::cmp::Ordering) {
        if entries.len() < 2 {
            return;
        }
        let mut stack: Vec<(usize, usize)> = vec![(0, entries.len() - 1)];
        while let Some((low, high)) = stack.pop() {
            if low >= high {
                continue;
            }
            let pivot = entries[low].1.clone();
            let mut left = low + 1;
            let mut right = high;
            loop {
                while left < right {
                    if compare(self, &pivot, &entries[left].1).is_le() {
                        break;
                    }
                    left += 1;
                }
                while right > low {
                    if compare(self, &pivot, &entries[right].1).is_gt() {
                        break;
                    }
                    right -= 1;
                }
                if left >= right {
                    break;
                }
                entries.swap(left, right);
            }
            entries.swap(low, right);
            stack.push((right + 1, high));
            if right > 0 {
                stack.push((low, right - 1));
            }
        }
    }

    fn array_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        // Plain `Array(...)` call on an existing object (the
        // `super()` path): upgrade `this` in place, Ruffle
        // `ArrayBuilder::init_with_length`.
        if name.is_empty() {
            if let Value::Generic(o) = &this {
                let mut o = o.borrow_mut();
                o.is_array = true;
                o.proto = Some(Value::Generic(self.state.proto_for("Array")));
                let new_len: i64 = if args.len() == 1 {
                    if let Value::Num(n) = &args[0] {
                        if n.is_nan() || n.is_infinite() { 0 } else if *n > i32::MAX as f64 { i32::MAX as i64 } else if *n < i32::MIN as f64 { i32::MIN as i64 } else { n.trunc() as i64 }
                    } else {
                        o.props.insert("0".to_string(), args[0].clone());
                        if !o.order.contains(&"0".to_string()) { o.order.push("0".to_string()); }
                        1
                    }
                } else {
                    for (i, v) in args.iter().enumerate() {
                        let k = i.to_string();
                        if !o.order.contains(&k) { o.order.push(k.clone()); }
                        o.props.insert(k, v.clone());
                    }
                    args.len() as i64
                };
                o.props.insert("length".to_string(), Value::Num(new_len as f64));
                o.nonenum.insert("length".to_string());
                o.dontdel.insert("length".to_string());
                drop(o);
                return this;
            }
            return Value::Undefined;
        }


        if name == "toString" || name == "toLocaleString" {
            if matches!(this, Value::Array(_)) {
                let parts: Vec<String> = (0..this_array_length(&this))
                    .map(|idx| {
                        let v = this_array_elem(&this, idx);
                        match v {
                            Some(Value::Undefined) | None => "undefined".to_string(),
                            Some(v) => self.coerce_string(&v),
                        }
                    })
                    .collect();
                return Value::Str(parts.join(","));
            }
            // An object whose prototype is an array (e.g. via
            // __proto__) joins its own indexed members instead of
            // recursing through coerce_string.
            if matches!(this, Value::Generic(_)) {
                // Own indexed properties only (Ruffle's `get_element`
                // reads own data, not the prototype chain).
                let len_val = self.get_prop(&this, "length");
                let len = self.to_num(&len_val);
                let mut parts = Vec::new();
                let mut idx = 0i64;
                while idx < len as i64 && idx < 100000 {
                    // Own data properties only: `get_data` does not
                    // invoke accessors (Ruffle `get_element`).
                    let v = if let Value::Generic(o) = &this {
                        o.borrow().props.get(&idx.to_string()).cloned().unwrap_or(Value::Undefined)
                    } else {
                        Value::Undefined
                    };
                    parts.push(if matches!(v, Value::Undefined) {
                        "undefined".to_string()
                    } else {
                        self.coerce_string(&v)
                    });
                    idx += 1;
                }
                return Value::Str(parts.join(","));
            }
            return Value::Str(self.coerce_string(&this));
        }
        if name == "valueOf" {
            return this;
        }
        let Some(arr) = self.this_array(&this) else {
            return Value::Undefined;
        };
        match name {
            "push" => {
                // childNodes arrays are refreshed from the tree at
                // entry; push only mutates the snapshot array.
                let mut a = arr.borrow_mut();
                for v in args {
                    let len = a.length;
                    a.elems.insert(len, v);
                    arr_key_insert(&mut a, &len.to_string());
                    a.length += 1;
                }
                Value::Num(a.length as f64)
            }
            "pop" => {
                let mut a = arr.borrow_mut();
                if a.length <= 0 {
                    return Value::Undefined;
                }
                a.length -= 1;
                let last = a.length;
                arr_del(&mut a, last).unwrap_or(Value::Undefined)
            }
            "shift" => {
                let mut a = arr.borrow_mut();
                let len = a.length;
                if len <= 0 {
                    return Value::Undefined;
                }
                // Ruffle: delete+set each index 0..len-1 (holes
                // materialized as explicit `undefined`); then the
                // trailing index is dropped by the length reduction.
                let first = a.elems.get(&0).cloned().unwrap_or(Value::Undefined);
                for i in 1..len {
                    let v = a.elems.get(&i).cloned().unwrap_or(Value::Undefined);
                    arr_del(&mut a, i - 1);
                    arr_set_ro(&mut a, i - 1, v);
                }
                arr_del(&mut a, len - 1);
                a.length -= 1;
                first
            }
            "unshift" => {
                let mut a = arr.borrow_mut();
                let old_length = a.length.max(0);
                let new_length = old_length + args.len() as i64;
                // Ruffle: move existing elements descending via
                // delete+set (holes materialized), then insert args.
                for i in 0..old_length {
                    let from = old_length - i - 1;
                    let to = new_length - i - 1;
                    let v = a.elems.get(&from).cloned().unwrap_or(Value::Undefined);
                    arr_del(&mut a, to);
                    arr_set_ro(&mut a, to, v);
                }
                for (i, v) in args.into_iter().enumerate() {
                    arr_del(&mut a, i as i64);
                    arr_set_ro(&mut a, i as i64, v);
                }
                a.length = new_length;
                Value::Num(a.length as f64)
            }
            "concat" => {
                let mut out = make_array(&mut *self.state);
                let mut push_all = |src: &Rc<RefCell<Avm1Array>>| {
                    let src = src.borrow();
                    for idx in 0..src.length.max(0) {
                        let v = src.elems.get(&idx).cloned().unwrap_or(Value::Undefined);
                        let len = out.borrow().length;
                        out.borrow_mut().elems.insert(len, v);
                        arr_key_insert(&mut out.borrow_mut(), &len.to_string());
                        out.borrow_mut().length += 1;
                    }
                };
                push_all(&arr);
                for arg in &args {
                    match arg {
                        Value::Array(o) => push_all(o),
                        _ => {
                            let len = out.borrow().length;
                            out.borrow_mut().elems.insert(len, arg.clone());
                            arr_key_insert(&mut out.borrow_mut(), &len.to_string());
                            out.borrow_mut().length += 1;
                        }
                    }
                }
                Value::Array(out)
            }
            "join" => {
                let sep = if args.is_empty() { ",".to_string() } else { self.arg_str(&args, 0) };
                let a = arr.borrow();
                let parts: Vec<String> = (0..a.length.max(0))
                    .map(|idx| match a.elems.get(&idx) {
                        Some(Value::Undefined) => "undefined".to_string(),
                        Some(v) => v.to_str(),
                        None => "undefined".to_string(),
                    })
                    .collect();
                Value::Str(parts.join(&sep))
            }
            "reverse" => {
                // Like Ruffle: each swapped pair is deleted then
                // re-inserted (holes materialized as explicit
                // `undefined` elements).
                let mut a = arr.borrow_mut();
                let len = a.length.max(0);
                for i in 0..len / 2 {
                    let upper = len - 1 - i;
                    let x = a.elems.get(&i).cloned().unwrap_or(Value::Undefined);
                    let y = a.elems.get(&upper).cloned().unwrap_or(Value::Undefined);
                    arr_del(&mut a, i);
                    arr_del(&mut a, upper);
                    arr_set_ro(&mut a, i, y);
                    arr_set_ro(&mut a, upper, x);
                }
                drop(a);
                Value::Array(arr)
            }
            "slice" => {
                let len = arr.borrow().length.max(0);
                let start = if args.is_empty() { 0 } else { self.to_int32(&args[0]) as i64 };
                let start = if start < 0 { (len + start).max(0) } else { start.min(len) };
                // Ruffle: `try_get_i32(..., UndefinedAs::None)` — a
                // missing or undefined `end` means "to the end".
                let end = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    let e = self.to_int32(&args[1]) as i64;
                    if e < 0 { (len + e).max(0) } else { e.min(len) }
                } else {
                    len
                };
                let mut out = make_array(&mut *self.state);
                let mut i = 0i64;
                while start + i < end {
                    let v = arr.borrow().elems.get(&(start + i)).cloned().unwrap_or(Value::Undefined);
                    out.borrow_mut().elems.insert(i, v);
                    arr_key_insert(&mut out.borrow_mut(), &i.to_string());
                    i += 1;
                }
                out.borrow_mut().length = i;
                Value::Array(out)
            }
            "splice" => {
                // Ruffle: undefined/missing `start` returns undefined.
                if args.is_empty() || matches!(args[0], Value::Undefined) {
                    return Value::Undefined;
                }
                let len = arr.borrow().length.max(0);
                let start = self.to_int32(&args[0]) as i64;
                let start = if start < 0 { (len + start).max(0) } else { start.min(len) };
                let delete_count = if args.len() < 2 {
                    len - start
                } else {
                    if matches!(args[1], Value::Undefined) {
                        return Value::Undefined;
                    }
                    let dc = self.to_int32(&args[1]) as i64;
                    if dc < 0 {
                        return Value::Undefined;
                    }
                    dc.min(len - start)
                };
                let mut removed = make_array(&mut *self.state);
                {
                    let a = arr.borrow();
                    for i in 0..delete_count {
                        removed.borrow_mut().elems.insert(i, a.elems.get(&(start + i)).cloned().unwrap_or(Value::Undefined));
                        arr_key_insert(&mut removed.borrow_mut(), &i.to_string());
                    }
                    removed.borrow_mut().length = delete_count;
                }
                let insert_vals: Vec<Value> = args.iter().skip(2).cloned().collect();
                let mut a = arr.borrow_mut();
                let tail: Vec<(i64, Value)> = a.elems.iter().filter(|(k, _)| **k >= start + delete_count).map(|(k, v)| (*k, v.clone())).collect();
                for (k, _) in &tail {
                    a.elems.remove(k);
                    arr_key_remove(&mut a, &k.to_string());
                }
                let insert_count = insert_vals.len() as i64;
                for (i, v) in insert_vals.into_iter().enumerate() {
                    a.elems.insert(start + i as i64, v);
                    arr_key_insert(&mut a, &(start + i as i64).to_string());
                }
                for (k, v) in tail {
                    let nk = k + insert_count - delete_count;
                    a.elems.insert(nk, v);
                    arr_key_insert(&mut a, &nk.to_string());
                }
                a.length = len - delete_count + insert_count;
                Value::Array(removed)
            }
            "sort" => {
                // Overloads: sort(options), sort(compare_fn, options).
                // Any other first argument returns undefined.
                // Ruffle overloads: with a function first arg,
                // options come from args[1]; with two numbers,
                // the SECOND number is the options (the first is
                // ignored); with one number it is the options.
                let (compare_fn, options): (Option<Value>, i32) = match args.first() {
                    None => (None, 0),
                    Some(Value::Function(_)) | Some(Value::Builtin(_)) | Some(Value::Generic(_)) => {
                        let opts = args.get(1).map(|v| self.to_int32(v)).unwrap_or(0);
                        (args.first().cloned(), opts)
                    }
                    Some(Value::Num(_)) => {
                        let opts = if args.len() > 1 && matches!(args[1], Value::Num(_)) {
                            self.to_int32(&args[1])
                        } else {
                            self.to_int32(&args[0])
                        };
                        (None, opts)
                    }
                    Some(_) => return Value::Undefined,
                };
                let descending = options & 2 != 0;
                let mut entries: Vec<(i64, Value)> = (0..arr.borrow().length.max(0))
                    .map(|i| (i, arr.borrow().elems.get(&i).cloned().unwrap_or(Value::Undefined)))
                    .collect();
                // Ruffle strips DESCENDING before qsort and
                // reverses the sorted array afterwards.
                let sort_options = options & !2;
                let mut compare = |this: &mut Self, a: &Value, b: &Value| -> std::cmp::Ordering {
                    if let Some(compare_fn) = &compare_fn {
                        let cmp = this.call_value(compare_fn, Value::Undefined, vec![a.clone(), b.clone()]);
                        let c = this.to_num(&cmp);
                        if c < 0.0 { std::cmp::Ordering::Less } else if c > 0.0 { std::cmp::Ordering::Greater } else { std::cmp::Ordering::Equal }
                    } else {
                        this.sort_compare_value(a, b, sort_options)
                    }
                };
                self.qsort_entries(&mut entries, &mut compare);
                if descending {
                    entries.reverse();
                }
                if options & 4 != 0 {
                    // UNIQUESORT: return 0 (without modifying the
                    // array) if any adjacent pair compares equal.
                    for pair in entries.windows(2) {
                        if compare(self, &pair[0].1, &pair[1].1).is_eq() {
                            return Value::Num(0.0);
                        }
                    }
                }
                if options & 8 != 0 {
                    let mut out = make_array(&mut *self.state);
                    {
                        let mut o = out.borrow_mut();
                        let count = entries.len() as i64;
                        for (i, (orig_idx, _)) in entries.into_iter().enumerate() {
                            o.elems.insert(i as i64, Value::Num(orig_idx as f64));
                            arr_key_insert(&mut o, &(i as i64).to_string());
                        }
                        o.length = count;
                    }
                    return Value::Array(out);
                }
                {
                    let mut a = arr.borrow_mut();
                    a.elems.clear();
                    a.key_order.retain(|k| array_index_of(k).is_none());
                    for (i, (_, v)) in entries.into_iter().enumerate() {
                        a.elems.insert(i as i64, v);
                        arr_key_insert(&mut a, &(i as i64).to_string());
                    }
                }
                Value::Array(arr)
            }
            "sortOn" => {
                // sortOn(field, options) or
                // sortOn(fields: Array, options: Array|Number).
                let fields: Vec<(String, i32)> = match args.first() {
                    Some(Value::Str(_)) | Some(Value::Undefined) | Some(Value::Num(_)) | Some(Value::Bool(_)) | Some(Value::Null) => {
                        // Single field (coerced to a string;
                        // `undefined` becomes "undefined").
                        let field = self.coerce_string(&args[0]);
                        let opts = match args.get(1) {
                            Some(Value::Num(_)) => self.to_int32(&args[1]),
                            _ => 0,
                        };
                        vec![(field, opts)]
                    }
                    Some(Value::Array(fa)) => {
                        let len = fa.borrow().length.max(0) as usize;
                        if len == 0 {
                            return Value::Array(arr);
                        }
                        let mut fields: Vec<(String, i32)> = (0..len)
                            .map(|i| (self.coerce_string(&fa.borrow().elems.get(&(i as i64)).cloned().unwrap_or(Value::Undefined)), 0))
                            .collect();
                        match args.get(1) {
                            Some(Value::Array(oa)) if oa.borrow().length.max(0) as usize == len => {
                                for (i, f) in fields.iter_mut().enumerate() {
                                    f.1 = self.to_int32(&oa.borrow().elems.get(&(i as i64)).cloned().unwrap_or(Value::Undefined));
                                }
                            }
                            Some(v) if !matches!(v, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Function(_) | Value::Builtin(_) | Value::Date(_)) => {
                                let opts = self.to_int32(v);
                                for f in fields.iter_mut() { f.1 = opts; }
                            }
                            _ => {}
                        }
                        fields
                    }
                    _ => return Value::Undefined,
                };
                let main_options = fields.first().map(|f| f.1).unwrap_or(0);
                let mut entries: Vec<(i64, Value)> = (0..arr.borrow().length.max(0))
                    .map(|i| (i, arr.borrow().elems.get(&i).cloned().unwrap_or(Value::Undefined)))
                    .collect();
                let mut compare = |this: &mut Self, a: &Value, b: &Value| -> std::cmp::Ordering {
                    // Field lookup only for objects (including
                    // String wrappers); primitives fall back to
                    // comparing the values themselves.
                    if matches!(a, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_))
                        && matches!(b, Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_)) {
                        for (field, opts) in &fields {
                            let fa = this.get_own_prop(a, field);
                            let fb = this.get_own_prop(b, field);
                            let ord = this.sort_compare_value(&fa, &fb, *opts);
                            if ord != std::cmp::Ordering::Equal {
                                return ord;
                            }
                        }
                        std::cmp::Ordering::Equal
                    } else {
                        this.sort_compare_value(a, b, main_options)
                    }
                };
                self.qsort_entries(&mut entries, &mut compare);
                if main_options & 4 != 0 {
                    for pair in entries.windows(2) {
                        if compare(self, &pair[0].1, &pair[1].1).is_eq() {
                            return Value::Num(0.0);
                        }
                    }
                }
                if main_options & 8 != 0 {
                    let mut out = make_array(&mut *self.state);
                    {
                        let mut o = out.borrow_mut();
                        let count = entries.len() as i64;
                        for (i, (orig_idx, _)) in entries.into_iter().enumerate() {
                            o.elems.insert(i as i64, Value::Num(orig_idx as f64));
                            arr_key_insert(&mut o, &(i as i64).to_string());
                        }
                        o.length = count;
                    }
                    return Value::Array(out);
                }
                {
                    let mut a = arr.borrow_mut();
                    a.elems.clear();
                    a.key_order.retain(|k| array_index_of(k).is_none());
                    for (i, (_, v)) in entries.into_iter().enumerate() {
                        a.elems.insert(i as i64, v);
                        arr_key_insert(&mut a, &(i as i64).to_string());
                    }
                }
                Value::Array(arr)
            }
            _ => Value::Undefined,
        }
    }

    fn sort_key(&mut self, v: &Value) -> String {

        self.coerce_string(v)
    }

    fn string_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        if name == "toString" || name == "valueOf" {
            return Value::Str(self.this_string(&this));
        }
        if name == "fromCharCode" {
            let mut units: Vec<u16> = args
                .iter()
                .map(|a| self.to_int32(a) as u16)
                .collect();
            // Ruffle truncates at the first NUL code unit.
            if let Some(pos) = units.iter().position(|&u| u == 0) {
                units.truncate(pos);
            }
            return Value::Str(String::from_utf16_lossy(&units));
        }
        let s = self.this_string(&this);
        // AVM1 strings are UTF-16 code-unit sequences.
        let units: Vec<u16> = s.encode_utf16().collect();
        let len = units.len() as i64;
        match name {
            "charAt" => {
                let idx = if args.is_empty() { 0 } else { self.to_int32(&args[0]) as i64 };
                if idx < 0 || idx >= len {
                    Value::Str(String::new())
                } else {
                    Value::Str(String::from_utf16_lossy(&units[idx as usize..idx as usize + 1]))
                }
            }
            "charCodeAt" => {
                let idx = if args.is_empty() { 0 } else { self.to_int32(&args[0]) as i64 };
                if idx < 0 {
                    Value::Num(f64::NAN)
                } else if idx >= len {
                    // SWF5 only: out-of-range returns 0, not NaN.
                    Value::Num(if self.state.swf_version == 5 { 0.0 } else { f64::NAN })
                } else {
                    Value::Num(units[idx as usize] as f64)
                }
            }
            "concat" => {
                let mut out = s;
                for a in &args {
                    out.push_str(&self.coerce_string(a));
                }
                Value::Str(out)
            }
            "indexOf" => {
                if args.is_empty() {
                    return Value::Undefined;
                }
                let needle: Vec<u16> = self.arg_str(&args, 0).encode_utf16().collect();
                let from = if args.len() > 1 { self.to_int32(&args[1]) as i64 } else { 0 };
                Value::Num(find_subslice(&units, &needle, from.max(0) as usize).map(|i| i as f64).unwrap_or(-1.0))
            }
            "lastIndexOf" => {
                if args.is_empty() {
                    return Value::Undefined;
                }
                let needle: Vec<u16> = self.arg_str(&args, 0).encode_utf16().collect();
                // Ruffle: search `units[..start + needle_len]` for the
                // last occurrence; default start = len.
                let bound = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    let n = self.to_int32(&args[1]);
                    if n < 0 { return Value::Num(-1.0); }
                    ((n as i64) + needle.len() as i64).min(len) as usize
                } else {
                    len as usize
                };
                let last = bound.saturating_sub(needle.len());
                Value::Num((0..=last).rev().find(|&i| units[i..i + needle.len()] == needle[..]).map(|i| i as f64).unwrap_or(-1.0))
            }
            "slice" => {
                if args.is_empty() {
                    return Value::Undefined;
                }
                let start = self.to_int32(&args[0]) as i64;
                let start = if start < 0 { (len + start).max(0) } else { start.min(len) };
                let end = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    let e = self.to_int32(&args[1]) as i64;
                    if e < 0 { (len + e).max(0) } else { e.min(len) }
                } else {
                    len
                };
                Value::Str(if end > start { String::from_utf16_lossy(&units[start as usize..end as usize]) } else { String::new() })
            }
            "substring" => {
                if args.is_empty() {
                    return Value::Undefined;
                }
                let mut start = self.to_int32(&args[0]) as i64;
                let mut end = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    self.to_int32(&args[1]) as i64
                } else {
                    len
                };
                start = start.max(0).min(len);
                end = end.max(0).min(len);
                if start > end { std::mem::swap(&mut start, &mut end); }
                Value::Str(String::from_utf16_lossy(&units[start as usize..end as usize]))
            }
            "substr" => {
                if args.is_empty() {
                    return Value::Undefined;
                }
                let mut start = self.to_int32(&args[0]) as i64;
                start = if start < 0 { (len + start).max(0) } else { start.min(len) };
                // Ruffle: end = wrapping_index(start + length),
                // so a negative length counts back from the end.
                let end = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    let c = self.to_int32(&args[1]) as i64;
                    let e = start + c;
                    if e < 0 { (len + e).max(0) } else { e.min(len) }
                } else {
                    len
                };
                let end = end.max(start);
                Value::Str(String::from_utf16_lossy(&units[start as usize..end as usize]))
            }
            "split" => {
                let sep: Option<String> = match args.first() {
                    None | Some(Value::Undefined) => {
                        // SWF5 defaults to a comma delimiter; later
                        // versions return a single-element array.
                        if self.swf_version() == 5 { Some(",".to_string()) } else { None }
                    }
                    Some(v) => {
                        let sep = self.arg_str(&args, 0);
                        // SWF5: an empty delimiter behaves as if
                        // no delimiter was given (single element).
                        if self.swf_version() == 5 && sep.is_empty() {
                            None
                        } else {
                            Some(sep)
                        }
                    }
                };
                let limit = if args.len() > 1 && !matches!(args[1], Value::Undefined) {
                    Some(self.to_int32(&args[1]).max(0) as usize)
                } else { None };
                let mut out = make_array(&mut *self.state);
                let limit = if sep.is_none() { None } else { limit };
                let parts: Vec<String> = match sep {
                    None => vec![s.clone()],
                    Some(sep) if sep.is_empty() => units.iter().map(|&u| String::from_utf16_lossy(&[u])).collect(),
                    Some(sep) => {
                        // Split on UTF-16 code units, not on Rust
                        // `char` boundaries.
                        let sep_units: Vec<u16> = sep.encode_utf16().collect();
                        let mut parts = Vec::new();
                        let mut start = 0usize;
                        let mut i = 0usize;
                        while i + sep_units.len() <= units.len() {
                            if units[i..i + sep_units.len()] == sep_units[..] {
                                parts.push(String::from_utf16_lossy(&units[start..i]));
                                i += sep_units.len();
                                start = i;
                            } else {
                                i += 1;
                            }
                        }
                        parts.push(String::from_utf16_lossy(&units[start..]));
                        parts
                    }
                };
                let mut count = 0usize;
                for p in parts {
                    if let Some(limit) = limit {
                        if count >= limit { break; }
                    }
                    out.borrow_mut().elems.insert(count as i64, Value::Str(p));
                    arr_key_insert(&mut out.borrow_mut(), &count.to_string());
                    count += 1;
                }
                out.borrow_mut().length = count as i64;
                Value::Array(out)
            }
            "toLowerCase" => Value::Str(swf_to_lowercase(&s)),
            "toUpperCase" => Value::Str(swf_to_uppercase(&s)),
            "match" => {
                let pat = self.arg_str(&args, 0);
                if pat.is_empty() {
                    Value::Num(f64::NAN)
                } else {
                    Value::Str(pat)
                }
            }
            "replace" => {
                let search = self.arg_str(&args, 0);
                let replacement = if args.len() > 1 { self.arg_str(&args, 1) } else { String::new() };
                if search.is_empty() {
                    Value::Str(s)
                } else {
                    Value::Str(s.replacen(&search, &replacement, 1))
                }
            }
            "search" => {
                let pat: Vec<u16> = self.arg_str(&args, 0).encode_utf16().collect();
                Value::Num(find_subslice(&units, &pat, 0).map(|i| i as f64).unwrap_or(-1.0))
            }
            "big" => Value::Str(format!("<big>{}</big>", s)),
            "blink" => Value::Str(format!("<blink>{}</blink>", s)),
            "bold" => Value::Str(format!("<b>{}</b>", s)),
            "fixed" => Value::Str(format!("<tt>{}</tt>", s)),
            "fontcolor" => Value::Str(format!("<font color=\"{}\">{}</font>", self.arg_str(&args, 0), s)),
            "fontsize" => Value::Str(format!("<font size=\"{}\">{}</font>", self.arg_str(&args, 0), s)),
            "italics" => Value::Str(format!("<i>{}</i>", s)),
            "link" => Value::Str(format!("<a href=\"{}\">{}</a>", self.arg_str(&args, 0), s)),
            "small" => Value::Str(format!("<small>{}</small>", s)),
            "strike" => Value::Str(format!("<strike>{}</strike>", s)),
            "sub" => Value::Str(format!("<sub>{}</sub>", s)),
            "sup" => Value::Str(format!("<sup>{}</sup>", s)),
            _ => Value::Undefined,
        }
    }

    fn number_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        let n = self.to_num(&this);
        match name {
            "valueOf" => Value::Num(n),
            "toString" => {
                let radix = if args.is_empty() || matches!(args[0], Value::Undefined) {
                    10
                } else {
                    let r = self.to_num(&args[0]) as i32;
                    if (2..=36).contains(&r) { r } else { 10 }
                };
                if radix == 10 {
                    Value::Str(format_avm1_number(n, self.swf_version()))
                } else {
                    // Ruffle: clamp to i32 and convert as an integer.
                    let mut v = if n.is_nan() || n.is_infinite() { 0 } else if n > i32::MAX as f64 { i32::MAX } else if n < i32::MIN as f64 { i32::MIN } else { n.trunc() as i32 };
                    if v == 0 { return Value::Str("0".into()); }
                    let neg = v < 0;
                    if neg { v = v.wrapping_neg(); }
                    let mut digits = Vec::new();
                    while v > 0 {
                        let d = (v % radix) as u8;
                        digits.push(if d < 10 { (b'0' + d) as char } else { (b'a' + d - 10) as char });
                        v /= radix;
                    }
                    digits.reverse();
                    let mut s: String = digits.iter().collect();
                    if neg { s.insert(0, '-'); }
                    Value::Str(s)
                }
            }
            "toFixed" => {
                let digits = if args.is_empty() { 0 } else { self.to_int32(&args[0]) };
                if digits < 0 || digits > 20 {
                    return Value::Str(String::new());
                }
                Value::Str(format!("{:.prec$}", n, prec = digits as usize))
            }
            "toPrecision" => {
                let prec = if args.is_empty() { 0 } else { self.to_int32(&args[0]) };
                if prec < 0 || prec > 21 {
                    return Value::Str(String::new());
                }
                Value::Str(format!("{:.prec$}", n, prec = prec.max(1) as usize))
            }
            "toExponential" => {
                let digits = if args.is_empty() { 0 } else { self.to_int32(&args[0]) };
                Value::Str(format!("{:.prec$e}", n, prec = digits.max(0) as usize))
            }
            _ => Value::Undefined,
        }
    }

    fn boolean_builtin(&mut self, id: &str, this: Value, _args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        match name {
            "valueOf" => Value::Bool(self.to_bool(&this)),
            "toString" => Value::Str(if self.to_bool(&this) { "true".to_string() } else { "false".to_string() }),
            _ => Value::Undefined,
        }
    }

    fn object_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        match name {
            "registerClass" => {
                if args.len() >= 2 {
                    let class_name = self.coerce_string(&args[0]);
                    if let Value::Function(f) = &args[1] {
                        let ptr = Rc::as_ptr(f) as usize;
                        self.state.class_registrations.insert(ptr, class_name);
                        self.state.registered_ctors.insert(ptr, args[1].clone());
                    }
                }
                Value::Undefined
            }
            "valueOf" => this,
            "toString" => Value::Str(if matches!(this, Value::Function(_) | Value::Builtin(_)) {
                "[type Function]".to_string()
            } else {
                "[object Object]".to_string()
            }),
            "hasOwnProperty" => {
                let key = if args.is_empty() { String::new() } else { self.coerce_string(&args[0]) };
                let own = match &this {
                    Value::Builtin(id) => self.state.builtin_accessors.get(id).map(|m| m.contains_key(&key)).unwrap_or(false),
                    Value::Generic(o) => {
                        o.borrow().props.contains_key(&key) || o.borrow().accessors.contains_key(&key)
                            || (key == "length" && matches!(o.borrow().wrapped, Some(Value::Str(_))))
                    }
                    Value::Array(a) => {
                        if key == "__proto__" || key == "length" {
                            true
                        } else if key == "constructor" {
                            !matches!(a.borrow().ctor, Value::Undefined)
                        } else if let Some(idx) = array_index_of(&key) {
                            a.borrow().elems.contains_key(&idx) || a.borrow().accessors.contains_key(&key)
                        } else {
                            a.borrow().props.contains_key(&key) || a.borrow().accessors.contains_key(&key)
                        }
                    }
                    _ => false,
                };
                Value::Bool(own)
            }
            "addProperty" => {
                if args.len() >= 3 {
                    let key = self.coerce_string(&args[0]);
                    let getter = args[1].clone();
                    let setter = args[2].clone();
                    let getter = if matches!(getter, Value::Undefined) { None } else { Some(getter) };
                    let setter = if matches!(setter, Value::Undefined) { None } else { Some(setter) };
                    match &this {
                        Value::Generic(o) => {
                            let mut o = o.borrow_mut();
                            o.accessors.insert(key.clone(), (getter, setter));
                            if !o.order.contains(&key) {
                                o.order.push(key);
                            }
                        }
                        Value::Array(a) => {
                            let mut a = a.borrow_mut();
                            a.accessors.insert(key.clone(), (getter, setter));
                            if !a.key_order.contains(&key) {
                                a.key_order.push(key);
                            }
                        }
                        Value::Object(idx) => {
                            self.state.object_accessors
                                .entry(*idx)
                                .or_default()
                                .insert(key, (getter, setter));
                        }
                        Value::Builtin(id) => {
                            self.state.builtin_accessors
                                .entry(id.clone())
                                .or_default()
                                .insert(key, (getter, setter));
                        }
                        Value::Function(f) => {
                            f.accessors.borrow_mut().insert(key, (getter, setter));
                        }
                        _ => return Value::Bool(false),
                    }
                    return Value::Bool(true);
                }
                Value::Bool(false)
            }
            "removeProperty" => {
                if args.is_empty() {
                    return Value::Bool(false);
                }
                let key = self.coerce_string(&args[0]);
                Value::Bool(self.delete_prop(&this, &key))
            }
            _ => Value::Undefined,
        }
    }

    fn date_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        let Value::Date(ms_rc) = this else {
            return Value::Undefined;
        };
        let ms = *ms_rc;
        match name {
            "valueOf" | "getTime" => Value::Num(ms),
            "toString" => Value::Str(format_date_string(ms, false)),
            "toDateString" => Value::Str(format_date_string(ms, false)),
            "toTimeString" => Value::Str(format_date_string(ms, false)),
            "toUTCString" => Value::Str(format_date_string(ms, true)),
            _ => {
                let utc = name.starts_with("getUTC") || name.starts_with("setUTC");
                let local_ms = if utc { ms } else { ms + local_timezone_offset_ms() as f64 };
                let (y, mo, d) = civil_from_days((local_ms.div_euclid(86400000.0)) as i64);
                let rem = local_ms.rem_euclid(86400000.0);
                let h = (rem / 3600000.0) as i64;
                let mi = ((rem % 3600000.0) / 60000.0) as i64;
                let sec = ((rem % 60000.0) / 1000.0) as i64;
                let msec = (rem % 1000.0) as i64;
                let weekday = (( (local_ms.div_euclid(86400000.0)) as i64 + 4).rem_euclid(7)) as i64;
                let get_val = match name {
                    "getFullYear" | "getUTCFullYear" => y,
                    "getYear" | "getUTCYear" => y - 1900,
                    "getMonth" | "getUTCMonth" => mo - 1,
                    "getDate" | "getUTCDate" => d,
                    "getDay" | "getUTCDay" => weekday,
                    "getHours" | "getUTCHours" => h,
                    "getMinutes" | "getUTCMinutes" => mi,
                    "getSeconds" | "getUTCSeconds" => sec,
                    "getMilliseconds" | "getUTCMilliseconds" => msec,
                    "getTimezoneOffset" => -(local_timezone_offset_ms() / 60000),
                    _ => return Value::Undefined,
                };
                if name.starts_with("set") {
                    let new_ms = apply_date_set(ms, name, &args, self);
                    return Value::Num(new_ms);
                }
                Value::Num(get_val as f64)
            }
        }
    }

    /// Coerce a Function.call/apply `this` argument (Ruffle
    /// `try_get_object(...).unwrap_or(global_object())`):
    /// objects pass through, undefined becomes the global
    /// object, primitives become boxed wrappers.
    fn coerce_this_arg(&mut self, v: Value) -> Value {
        match v {
            Value::Generic(_) | Value::Array(_) | Value::Object(_) | Value::Date(_) | Value::Function(_) | Value::Builtin(_) => v,
            Value::Undefined => self.state.global_object.clone().map(Value::Generic).unwrap_or(Value::Undefined),
            other => self.wrap_primitive(other),
        }
    }

    /// Box a primitive into a wrapper object (String/Number/
    /// Boolean prototype), as `Object(primitive)` and
    /// Function.call/apply `this` coercion do.
    fn wrap_primitive(&mut self, v: Value) -> Value {
        let proto_name = match &v {
            Value::Str(_) => "String",
            Value::Num(_) => "Number",
            Value::Bool(_) => "Boolean",
            _ => "Object",
        };
        let w = make_generic(&mut *self.state, proto_name);
        w.borrow_mut().wrapped = Some(v);
        Value::Generic(w)
    }

    fn function_builtin(&mut self, id: &str, this: Value, args: Vec<Value>) -> Value {
        let name = id.split('.').nth(1).unwrap_or("");
        // Ruffle `try_get_object(...).unwrap_or(global_object())`:
        // undefined becomes the global object; primitives become
        // boxed wrapper objects (so `This: 123` prints 123).
        match name {
            "call" => {
                let this_arg = self.coerce_this_arg(args.first().cloned().unwrap_or(Value::Undefined));
                let rest: Vec<Value> = args.iter().skip(1).cloned().collect();
                self.call_value(&this, this_arg, rest)
            }
            "apply" => {
                let this_arg = self.coerce_this_arg(args.first().cloned().unwrap_or(Value::Undefined));
                // The args argument may be an array or any object
                // with a `length` and numeric-indexed properties
                // (Ruffle reads indices via `get`, not just arrays).
                let mut rest = Vec::new();
                if let Some(arg_obj) = args.get(1).cloned() {
                    let len = if matches!(arg_obj, Value::Array(_) | Value::Generic(_)) {
                        let lv = self.get_prop(&arg_obj, "length");
                        self.to_int32(&lv).max(0) as usize
                    } else {
                        0
                    };
                    for idx in 0..len {
                        rest.push(self.get_prop(&arg_obj, &idx.to_string()));
                    }
                }
                self.call_value(&this, this_arg, rest)
            }
            "toString" => Value::Str(match &this {
                Value::Function(f) => format!("function {}() {{}}", f.name),
                Value::Builtin(id) => format!("function {}() {{}}", builtin_display_name(id)),
                _ => "[type Function]".to_string(),
            }),
            "valueOf" => this,
            _ => Value::Undefined,
        }
    }

    fn run(&mut self) -> Option<()> {
        while self.pc < self.code.len() {
            if self.state.recursion_error {
                self.state.recursion_error = false;
                self.thrown = Some(Value::Str("Function recursion limit exceeded".into()));
                self.thrown_uncatchable = true;
            }
            if let Some(thrown) = self.state.pending_throw.take() {
                self.thrown = Some(thrown);
            }
            if self.thrown.is_some() {
                break;
            }
            self.guard += 1;
            if self.guard > 5_000_000 {
                break;
            }
            let op = self.code[self.pc];
            self.pc += 1;
            let (payload, next_pc) = if op >= 0x80 {
                if self.pc + 2 > self.code.len() {
                    break;
                }
                let len = u16::from_le_bytes([self.code[self.pc], self.code[self.pc + 1]]) as usize;
                let start = self.pc + 2;
                let end = (start + len).min(self.code.len());
                self.pc = end;
                (&self.code[start..end], end)
            } else {
                (&self.code[self.pc..self.pc], self.pc)
            };
            let _ = next_pc;
            match op {
                // ---- control ----
                0x04 => {
                    // NextFrame
                    let t = self.tid;
                    let f = self.display.threads.get(t).and_then(|t| t.as_ref()).map(|t| t.cur_frame + 1).unwrap_or(0);
                    goto_frame(self.display, t, f, None);
                }
                0x05 => {
                    let t = self.tid;
                    let f = self.display.threads.get(t).and_then(|t| t.as_ref()).map(|t| t.cur_frame - 1).unwrap_or(0);
                    goto_frame(self.display, t, f.max(0), None);
                }
                0x06 => {
                    if let Some(t) = self.display.threads[self.tid].as_mut() {
                        t.playing = true;
                    }
                }
                0x07 => {
                    if let Some(t) = self.display.threads[self.tid].as_mut() {
                        t.playing = false;
                    }
                }
                0x08 => {
                    let q = !self.display.antialias;
                    self.display.set_quality(q);
                }
                0x09 => {
                    self.display.stop_all_sounds();
                }
                0x9B | 0x8E => {
                    // DefineFunction / DefineFunction2. The action payload
                    // length does not include the nested function body.
                    let body_start = self.pc;
                    let body = self.code.get(body_start..).unwrap_or(&[]);
                    let parsed = parse_avm1_function(
                        payload,
                        body,
                        &self.constants,
                        op == 0x8E,
                    );
                    if let Some((function, code_len)) = parsed {
                        self.pc = body_start + code_len;
                        // Record the defining clip for base-clip
                        // variable resolution inside the function.
                        if let Some(obj) = resolve_target_obj(self.display, self.tid, self.current_target().as_deref()) {
                            *function.base_clip.borrow_mut() = Some(obj);
                        }
                        *function.captured_locals.borrow_mut() = self.locals.clone();
                        let function_name = function.name.clone();
                        let value = Value::Function(function);
                        if function_name.is_empty() {
                            self.stack.push(value);
                        } else {
                            set_var(
                                self.display,
                                self.state,
                                self.tid,
                                &function_name,
                                value,
                            );
                        }
                    } else {
                        // Do not execute a malformed nested body as top-level
                        // actions; stop this action block instead.
                        self.pc = self.code.len();
                    }
                }
                0x81 => {
                    // GotoFrame
                    if payload.len() >= 2 {
                        let frame = u16::from_le_bytes([payload[0], payload[1]]) as i32;
                        let t = self.tid;
                        goto_frame(self.display, t, frame, None);
                    }
                }
                0x83 => {
                    // GetURL
                    self.state.last_url = Some(String::from_utf8_lossy(payload).into_owned());
                }
                0x8B => {
                    // SetTarget
                    let s = String::from_utf8_lossy(payload).into_owned();
                    if s.is_empty() || s == "/" {
                        self.target_stack.push(Some("/".to_string()));
                    } else {
                        self.target_stack.push(Some(s));
                    }
                }
                0x8C => {
                    // GotoLabel
                    let label = String::from_utf8_lossy(payload).into_owned();
                    if let Some(f) = find_frame_label(self.display, self.tid, &label) {
                        let t = self.tid;
                        goto_frame(self.display, t, f, None);
                    }
                }
                0x9D => {
                    // If
                    if payload.len() >= 2 {
                        let off = i16::from_le_bytes([payload[0], payload[1]]);
                        let cond = self.stack.pop().unwrap_or(Value::Undefined);
                        if cond.truthy() {
                            self.jump(off);
                        }
                    }
                }
                0x99 => {
                    // Jump
                    if payload.len() >= 2 {
                        let off = i16::from_le_bytes([payload[0], payload[1]]);
                        self.jump(off);
                    }
                }
                0x9A => {
                    // GetURL2 (ignore)
                    let _ = self.stack.pop();
                    let _ = self.stack.pop();
                }
                0x9F => {
                    // GotoFrame2
                    let flags = if payload.is_empty() { 0 } else { payload[0] };
                    let frame = self.stack.pop().unwrap_or(Value::Num(0.0)).to_int();
                    let play = Some(flags & 1 != 0);
                    let t = self.tid;
                    goto_frame(self.display, t, frame, play);
                }
                0x00 => {
                    // End: stop executing this action block.
                    return Some(());
                }
                0x2A => {
                    // Throw
                    self.thrown = Some(self.stack.pop().unwrap_or(Value::Undefined));
                    return Some(());
                }
                0x94 => {
                    // With: run the nested payload in the scope of the
                    // popped value (boxed primitives via get_prop).
                    let value = self.stack.pop().unwrap_or(Value::Undefined);
                    if !matches!(value, Value::Undefined | Value::Null) {
                        let body: Vec<u8> = payload.to_vec();
                        let (ret, thrown, locals) = self.run_sub(&body, Some(value));
                        self.locals = locals;
                        if let Some(thrown) = thrown {
                            self.thrown = Some(thrown);
                            return Some(());
                        }
                        if let Some(ret) = ret {
                            self.return_value = Some(ret);
                            return Some(());
                        }
                    }
                }
                0x8F => {
                    // Try: flags, try/catch/finally sizes, catch var, bodies.
                    if payload.len() >= 7 {
                        let flags = payload[0];
                        let try_size = u16::from_le_bytes([payload[1], payload[2]]) as usize;
                        let catch_size = u16::from_le_bytes([payload[3], payload[4]]) as usize;
                        let finally_size = u16::from_le_bytes([payload[5], payload[6]]) as usize;
                        let mut i = 7usize;
                        let catch_in_register = flags & 0x04 != 0;
                        let catch_var: Option<(bool, String)> = if catch_in_register {
                            let r = payload.get(i).copied().unwrap_or(0);
                            i += 1;
                            Some((true, r.to_string()))
                        } else {
                            let start = i;
                            while i < payload.len() && payload[i] != 0 {
                                i += 1;
                            }
                            let name = String::from_utf8_lossy(&payload[start..i.min(payload.len())]).into_owned();
                            i += 1;
                            Some((false, name))
                        };
                        // The header length covers only flags/sizes/
                        // catch-var; the bodies follow in the main
                        // code stream at `self.pc`.
                        let body_start = self.pc;
                        let try_body = self.code.get(body_start..(body_start + try_size).min(self.code.len())).unwrap_or(&[]).to_vec();
                        let catch_body = self.code.get((body_start + try_size)..(body_start + try_size + catch_size).min(self.code.len())).unwrap_or(&[]).to_vec();
                        let finally_body = self.code.get((body_start + try_size + catch_size)..(body_start + try_size + catch_size + finally_size).min(self.code.len())).unwrap_or(&[]).to_vec();
                        self.pc = body_start + try_size + catch_size + finally_size;
                        let saved_stack_len = self.stack.len();
                        let (ret, thrown, locals) = self.run_sub(&try_body, None);
                        self.locals = locals;
                        let mut result_ret = ret;
                        let mut result_thrown = thrown;
                        if self.state.recursion_error {
                            // FunctionRecursionLimit propagates past
                            // Try/catch and finally.
                            self.state.recursion_error = false;
                            self.thrown = result_thrown;
                            self.thrown_uncatchable = true;
                            return Some(());
                        }
                        if let Some(thrown_value) = &result_thrown {
                            self.stack.truncate(saved_stack_len);
                            if flags & 0x01 != 0 && !catch_body.is_empty() {
                                if let Some((in_reg, name)) = &catch_var {
                                    if *in_reg {
                                        if let Ok(r) = name.parse::<usize>() {
                                            if r < self.regs.len() {
                                                self.regs[r] = thrown_value.clone();
                                            }
                                        }
                                    } else {
                                        self.locals.insert(name.clone(), thrown_value.clone());
                                    }
                                }
                                let (cret, cthrown, clocals) = self.run_sub(&catch_body, None);
                                self.locals = clocals;
                                result_ret = cret;
                                result_thrown = cthrown;
                            }
                        }
                        if flags & 0x02 != 0 && !finally_body.is_empty() {
                            let (fret, fthrown, flocals) = self.run_sub(&finally_body, None);
                            self.locals = flocals;
                            if let Some(fthrown) = fthrown {
                                self.thrown = Some(fthrown);
                                return Some(());
                            }
                            if let Some(fret) = fret {
                                self.return_value = Some(fret);
                                return Some(());
                            }
                        }
                        if let Some(thrown) = result_thrown {
                            self.thrown = Some(thrown);
                            return Some(());
                        }
                        if let Some(ret) = result_ret {
                            self.return_value = Some(ret);
                            return Some(());
                        }
                    }
                }
                0x3E => {
                    self.return_value = Some(self.stack.pop().unwrap_or(Value::Undefined));
                    return Some(());
                }
                // ---- stack / constants ----
                0x88 => {
                    // ConstantPool
                    self.constants.clear();
                    let count = if payload.len() >= 2 { u16::from_le_bytes([payload[0], payload[1]]) as usize } else { 0 };
                    let mut i = 2usize;
                    for _ in 0..count {
                        let start = i;
                        while i < payload.len() && payload[i] != 0 {
                            i += 1;
                        }
                        self.constants.push(String::from_utf8_lossy(&payload[start..i.min(payload.len())]).into_owned());
                        i += 1;
                        if i > payload.len() {
                            break;
                        }
                    }
                }
                0x96 => {
                    // Push
                    let mut i = 0usize;
                    while i < payload.len() {
                        let ty = payload[i];
                        i += 1;
                        match ty {
                            0 => {
                                let start = i;
                                while i < payload.len() && payload[i] != 0 {
                                    i += 1;
                                }
                                self.stack.push(Value::Str(String::from_utf8_lossy(&payload[start..i.min(payload.len())]).into_owned()));
                                i += 1;
                            }
                            1 => {
                                if i + 4 <= payload.len() {
                                    let v = f32::from_le_bytes([payload[i], payload[i + 1], payload[i + 2], payload[i + 3]]);
                                    self.stack.push(Value::Num(v as f64));
                                }
                                i += 4;
                            }
                            2 => self.stack.push(Value::Null),
                            3 => self.stack.push(Value::Undefined),
                            4 => {
                                if i < payload.len() {
                                    let r = payload[i] as usize;
                                    self.stack.push(self.regs.get(r).cloned().unwrap_or(Value::Undefined));
                                }
                                i += 1;
                            }
                            5 => {
                                if i < payload.len() {
                                    self.stack.push(Value::Bool(payload[i] != 0));
                                }
                                i += 1;
                            }
                            6 => {
                                if i + 8 <= payload.len() {
                                    let mut b = [0u8; 8];
                                    b.copy_from_slice(&payload[i..i + 8]);
                                    // SWF stores doubles as two LE 32-bit
                                    // words, high word first.
                                    let v = f64::from_bits(u64::from_le_bytes(b).rotate_left(32));
                                    self.stack.push(Value::Num(v));
                                }
                                i += 8;
                            }
                            7 => {
                                if i + 4 <= payload.len() {
                                    let v = i32::from_le_bytes([payload[i], payload[i + 1], payload[i + 2], payload[i + 3]]);
                                    self.stack.push(Value::Num(v as f64));
                                }
                                i += 4;
                            }
                            8 => {
                                if i < payload.len() {
                                    let idx = payload[i] as usize;
                                    self.stack.push(Value::Str(self.constants.get(idx).cloned().unwrap_or_default()));
                                }
                                i += 1;
                            }
                            9 => {
                                if i + 2 <= payload.len() {
                                    let idx = u16::from_le_bytes([payload[i], payload[i + 1]]) as usize;
                                    self.stack.push(Value::Str(self.constants.get(idx).cloned().unwrap_or_default()));
                                }
                                i += 2;
                            }
                            _ => break,
                        }
                    }
                }
                0x17 => {
                    self.stack.pop();
                }
                0x4C => {
                    let v = self.stack.last().cloned().unwrap_or(Value::Undefined);
                    self.stack.push(v);
                }
                0x4D => {
                    let n = self.stack.len();
                    if n >= 2 {
                        self.stack.swap(n - 1, n - 2);
                    }
                }
                0x87 => {
                    // StoreRegister: copy the stack top into the
                    // register without popping it.
                    if !payload.is_empty() {
                        let r = payload[0] as usize;
                        if let Some(v) = self.stack.last().cloned() {
                            if r < self.regs.len() {
                                self.regs[r] = v;
                            }
                        }
                    }
                }
                // ---- variables ----
                0x1C => {
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let v = self.interp_get_var(&name);
                    self.stack.push(v);
                }
                0x1D => {
                    let value = self.stack.pop().unwrap_or(Value::Undefined);
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    self.interp_set_var(&name, value);
                }
                0x4E => {
                    // GetMember: object, name -> object[name]
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let object = self.stack.pop().unwrap_or(Value::Undefined);

                    let value = self.get_prop(&object, &name);
                    self.stack.push(value);
                }
                0x4F => {
                    // SetMember: object, name, value
                    let value = self.stack.pop().unwrap_or(Value::Undefined);
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let object = self.stack.pop().unwrap_or(Value::Undefined);
                    let _ = self.set_prop(&object, &name, value);
                }
                0x3D => {
                    // CallFunction: function-name, argument-count, arguments...
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let count = self.stack.pop().unwrap_or(Value::Undefined).to_int().max(0) as usize;
                    let mut args = Vec::with_capacity(count);
                    for _ in 0..count {
                        args.push(self.stack.pop().unwrap_or(Value::Undefined));
                    }
                    let function = self.interp_get_var(&name);
                    // Ruffle: `this` = target_clip_or_root() — the
                    // current target, else the executing thread's
                    // own clip (its base clip).
                    let this_value = self
                        .current_target()
                        .as_deref()
                        .and_then(|t| thread_for_target(self.display, self.tid, Some(t)))
                        .or_else(|| Some(self.tid))
                        .and_then(|tid| {
                            self.display.threads.get(tid).and_then(|t| t.as_ref())?.root_object
                        })
                        .map(Value::Object)
                        .unwrap_or(Value::Undefined);
                    let result = self.call_value(&function, this_value, args);
                    self.stack.push(result);
                }
                0x52 => {
                    // CallMethod: object, method-name, argument-count, arguments...
                    let raw_name = self.stack.pop().unwrap_or(Value::Undefined);
                    let object = self.stack.pop().unwrap_or(Value::Undefined);
                    let count = self.stack.pop().unwrap_or(Value::Undefined).to_int().max(0) as usize;
                    let mut args = Vec::with_capacity(count);
                    for _ in 0..count {
                        args.push(self.stack.pop().unwrap_or(Value::Undefined));
                    }
                    if matches!(object, Value::Undefined | Value::Null) {
                        self.stack.push(Value::Undefined);
                    } else {
                        // Undefined/empty method name: call the
                        // object itself as a function (Ruffle
                        // action_call_method).
                        let name = if matches!(raw_name, Value::Undefined) {
                            String::new()
                        } else {
                            self.coerce_string(&raw_name)
                        };
                        let result = if name.is_empty() {
                            let oc = match &object { Value::Generic(o) => o.borrow().class.clone(), _ => "?" .to_string() };
                            // A `Super` object with an empty method name
                            // invokes the constructor found through its
                            // base prototype, with the current frame's
                            // `this`.
                            if let Value::Generic(o) = &object {
                                if o.borrow().class == "Super" {
                                    let proto = o.borrow().props.get("_super_base").cloned().or_else(|| o.borrow().proto.clone());
                                    if let Some(p) = proto {
                                        let spc = match &p { Value::Generic(o) => o.borrow().class.clone(), _ => "?".to_string() };
                                        let _ = spc;
                                        // Ruffle `SuperObject::call` reads
                                        // `__constructor__` own-only on the
                                        // base prototype, then falls back
                                        // to the `constructor` property.
                                        let mut ctor = self.get_own_prop(&p, "__constructor__");
                                        if matches!(ctor, Value::Undefined) {
                                            ctor = raw_get_prop(&*self.state, &p, "constructor");
                                        }
                                        if matches!(ctor, Value::Undefined) && matches!(&p, Value::Generic(o) if o.borrow().class == "XML") {
                                            ctor = Value::Builtin("XML".to_string());
                                        }
                                        let this = o.borrow().props.get("_super_this").cloned().unwrap_or_else(|| self.this_value.clone());
                                        let r = self.call_value(&ctor, this.clone(), args);
                                        if matches!(ctor, Value::Builtin(id) if id == "XML") {
                                            self.xml_install_lazy(&this);
                                        }
                                        r
                                    } else {
                                        Value::Undefined
                                    }
                                } else {
                                    self.call_value(&object, Value::Undefined, args)
                                }
                            } else {
                                self.call_value(&object, Value::Undefined, args)
                            }
                        } else {
                            let method = self.get_prop(&object, &name);
                            self.next_call_depth = self.proto_depth_of(&object, &name).max(1);
                            self.method_call = true;
                            let result = self.call_value(&method, object, args);
                            self.method_call = false;
                            result
                        };
                        self.stack.push(result);
                    }
                }
                0x3C => {
                    // DefineLocal
                    let value = self.stack.pop().unwrap_or(Value::Undefined);
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    if self.in_function {
                        self.locals.insert(name, value);
                    } else {
                        // DefineLocal binds a local on the
                        // executing thread (the current clip's
                        // own timeline scope), not the root thread.
                        set_var(self.display, &mut *self.state, self.tid, &name, value);
                    }
                }
                0x41 => {
                    // DefineLocal2: declare without overwriting an
                    // existing value.
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    if self.in_function {
                        self.locals.entry(name).or_insert(Value::Undefined);
                    } else {
                        let exists = get_var(self.display, &*self.state, self.tid, &name);
                        if matches!(exists, Value::Undefined) {
                            set_var(self.display, &mut *self.state, self.tid, &name, Value::Undefined);
                        }
                    }
                }
                0x3A => {
                    // Delete (Form 0): object, name -> delete object[name]
                    // and push the success flag (as in Ruffle).
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let object = self.stack.pop().unwrap_or(Value::Undefined);
                    let virtual_non_deletable = matches!(&object, Value::Array(a)
                        if (name == "__proto__" || name == "constructor")
                            && !a.borrow().props.contains_key(&name));
                    let own_before = match &object {
                        Value::Generic(o) => o.borrow().props.contains_key(&name) || o.borrow().accessors.contains_key(&name),
                        Value::Array(a) => {
                            if let Some(idx) = array_index_of(&name) {
                                a.borrow().elems.contains_key(&idx)
                            } else {
                                a.borrow().props.contains_key(&name) || a.borrow().accessors.contains_key(&name)
                            }
                        }
                        _ => false,
                    };
                    let deleted = self.delete_prop(&object, &name);
                    self.stack.push(Value::Bool(!virtual_non_deletable && deleted));
                }
                0x3B => {
                    // Delete2: object, name -> delete object[name].
                    // Deleting a nonexistent property succeeds; deleting
                    // a present non-deletable one (e.g. an array's
                    // `constructor`/`__proto__`) returns false.
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let object = self.stack.pop().unwrap_or(Value::Undefined);
                    let virtual_non_deletable = matches!(&object, Value::Array(a)
                        if (name == "__proto__" || name == "constructor")
                            && !a.borrow().props.contains_key(&name));
                    let own_before = match &object {
                        Value::Generic(o) => o.borrow().props.contains_key(&name) || o.borrow().accessors.contains_key(&name),
                        Value::Array(a) => {
                            if let Some(idx) = array_index_of(&name) {
                                a.borrow().elems.contains_key(&idx)
                            } else {
                                a.borrow().props.contains_key(&name) || a.borrow().accessors.contains_key(&name)
                            }
                        }
                        _ => false,
                    };
                    let deleted = self.delete_prop(&object, &name);
                    self.stack.push(Value::Bool(!virtual_non_deletable && deleted));
                }
                0x40 => {
                    // NewObject: constructor-name, argument-count, arguments...
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let count = self.stack.pop().unwrap_or(Value::Undefined).to_int().max(0) as usize;
                    let mut args = Vec::with_capacity(count);
                    for _ in 0..count {
                        args.push(self.stack.pop().unwrap_or(Value::Undefined));
                    }
                    let ctor = self.interp_get_var(&name);
                    let result = self.construct_value(&ctor, args);
                    self.stack.push(result);
                }
                0x53 => {
                    // NewMethod: object, method-name, argument-count, arguments...
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined);
                    let name = if matches!(_pop, Value::Undefined) { String::new() } else { self.coerce_string(&_pop) };
                    let object = self.stack.pop().unwrap_or(Value::Undefined);
                    let count = self.stack.pop().unwrap_or(Value::Undefined).to_int().max(0) as usize;
                    let mut args = Vec::with_capacity(count);
                    for _ in 0..count {
                        args.push(self.stack.pop().unwrap_or(Value::Undefined));
                    }
                    // Empty/Undefined method name: construct the
                    // object itself (Ruffle `action_new_method`).
                    let result = if name.is_empty() {
                        self.construct_value(&object, args)
                    } else {
                        let method = self.get_prop(&object, &name);
                        self.construct_value(&method, args)
                    };
                    self.stack.push(result);
                }
                0x42 => {
                    // InitArray: argument-count, elements...
                    let count = self.stack.pop().unwrap_or(Value::Undefined).to_int();
                    if count < 0 || count > 100_000 {
                        self.stack.push(Value::Undefined);
                    } else {
                        let mut elems = Vec::with_capacity(count as usize);
                        for _ in 0..count {
                            elems.push(self.stack.pop().unwrap_or(Value::Undefined));
                        }
                        let arr = make_array(&mut *self.state);
                        {
                            let mut a = arr.borrow_mut();
                            for (i, v) in elems.into_iter().enumerate() {
                                a.elems.insert(i as i64, v);
                                arr_key_insert(&mut a, &(i as i64).to_string());
                            }
                            a.length = count as i64;
                        }
                        self.stack.push(Value::Array(arr));
                    }
                }
                0x43 => {
                    // InitObject: property-count, name/value pairs...
                    let count = self.stack.pop().unwrap_or(Value::Undefined).to_int();
                    if count < 0 || count > 100_000 {
                        self.stack.push(Value::Undefined);
                    } else {
                        let obj = make_generic(&mut *self.state, "Object");
                        for _ in 0..count {
                            let value = self.stack.pop().unwrap_or(Value::Undefined);
                            let _pop = self.stack.pop().unwrap_or(Value::Undefined); let key = self.coerce_string(&_pop);
                            {
                                let mut o = obj.borrow_mut();
                                if !o.props.contains_key(&key) {
                                    o.order.push(key.clone());
                                }
                                o.props.insert(key, value);
                            }
                        }
                        self.stack.push(Value::Generic(obj));
                    }
                }
                0x46 => {
                    // Enumerate: name -> push Undefined sentinel, then
                    // property names in reverse order.
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let name = self.coerce_string(&_pop);
                    let value = self.interp_get_var(&name);
                    self.stack.push(Value::Undefined);
                    for k in self.enum_keys(&value).into_iter().rev() {
                        self.stack.push(Value::Str(k));
                    }
                }
                0x55 => {
                    // Enumerate2: value -> same as Enumerate on the value.
                    let value = self.stack.pop().unwrap_or(Value::Undefined);
                    self.stack.push(Value::Undefined);
                    for k in self.enum_keys(&value).into_iter().rev() {
                        self.stack.push(Value::Str(k));
                    }
                }
                0x54 => {
                    // InstanceOf: object, constructor
                    let ctor = self.stack.pop().unwrap_or(Value::Undefined);
                    let obj = self.stack.pop().unwrap_or(Value::Undefined);
                    let is_inst = self.instance_of(&obj, &ctor);
                    self.stack.push(Value::Bool(is_inst));
                }
                0x69 => {
                    // Extends: child, parent -> child.prototype = parent.prototype
                    let parent = self.stack.pop().unwrap_or(Value::Undefined);
                    let child = self.stack.pop().unwrap_or(Value::Undefined);
                    let parent_proto = self.get_prop(&parent, "prototype");
                    if matches!(parent_proto, Value::Generic(_) | Value::Array(_)) {
                        if let Value::Function(f) = &child {
                            let proto = self.function_proto(f);
                            proto.borrow_mut().proto = Some(parent_proto);
                        } else if let Value::Generic(c) = &child {
                            c.borrow_mut().proto = Some(parent_proto);
                        }
                    }
                }
                0x45 => {
                    // TargetPath: push the current target's path.
                    let target = self.current_target().unwrap_or_else(|| "/".to_string());
                    self.stack.push(Value::Str(target));
                }
                // ---- arithmetic / logic ----
                0x0A => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_num(&a), self.to_num(&b));
                    self.stack.push(Value::Num(a + b));
                }
                0x0B => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_num(&a), self.to_num(&b));
                    self.stack.push(Value::Num(a - b));
                }
                0x0C => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_num(&a), self.to_num(&b));
                    self.stack.push(Value::Num(a * b));
                }
                0x0D => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_num(&a), self.to_num(&b));
                    if b == 0.0 && self.swf_version() < 5 && !self.in_function {
                        // SWF 4 (top level only): division by zero
                        // pushes the string `#ERROR#`.
                        self.stack.push(Value::Str("#ERROR#".to_string()));
                    } else {
                        self.stack.push(Value::Num(a / b));
                    }
                }
                0x3F => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_num(&a), self.to_num(&b));
                    self.stack.push(Value::Num(a % b));
                }
                0x0E => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_num(&a), self.to_num(&b));
                    self.stack.push(Value::Bool(a == b));
                }
                0x0F => {
                    // AS1 Less: numeric only; NaN makes it false.
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let res = self.to_num(&b) < self.to_num(&a); self.stack.push(Value::Bool(res));
                }
                0x67 => {
                    // Greater: top.abstract_lt(next) (Ruffle action_greater).
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let res = self.abstract_lt(&a, &b);
                    self.stack.push(res);
                }
                0x10 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_bool(&a), self.to_bool(&b));
                    self.stack.push(Value::Bool(a && b));
                }
                0x11 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_bool(&a), self.to_bool(&b));
                    self.stack.push(Value::Bool(a || b));
                }
                0x12 => {
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    self.stack.push(Value::Bool(!self.to_bool(&a)));
                }
                0x13 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.coerce_string(&a), self.coerce_string(&b));
                    self.stack.push(Value::Bool(a == b));
                }
                0x29 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.coerce_string(&a), self.coerce_string(&b));
                    self.stack.push(Value::Bool(a < b));
                }
                0x68 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.coerce_string(&a), self.coerce_string(&b));
                    self.stack.push(Value::Bool(a > b));
                }
                0x14 => {
                    // StringLength: UTF-16 code-unit count (SWF6+).
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let s = self.coerce_string(&v);
                    self.stack.push(Value::Num(s.encode_utf16().count() as f64));
                }
                0x31 => {
                    // MBStringLength: same code-unit count in Ruffle
                    // (AvmString::len).
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let s = self.coerce_string(&v);
                    self.stack.push(Value::Num(s.encode_utf16().count() as f64));
                }
                0x15 => {
                    let count = self.stack.pop().unwrap_or(Value::Undefined);
                    let index = self.stack.pop().unwrap_or(Value::Undefined);
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let s = self.coerce_string(&v);
                    let cnt = self.to_int32(&count);
                    let idx = self.to_int32(&index);
                    self.stack.push(Value::Str(string_extract_num(&s, idx, cnt)));
                }
                0x35 => {
                    // MBStringExtract: 1-based UTF-16 units in SWF6+.
                    let count = self.stack.pop().unwrap_or(Value::Undefined);
                    let index = self.stack.pop().unwrap_or(Value::Undefined);
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let s = self.coerce_string(&v);
                    let (cnt, idx) = (self.to_int32(&count), self.to_int32(&index));
                    self.stack.push(Value::Str(string_extract_num(&s, idx, cnt)));
                }
                0x18 => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let n = self.to_int32(&v);
                    self.stack.push(Value::Num(n as f64));
                }
                0x32 | 0x36 => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let s = self.coerce_string(&v);
                    // First UTF-16 code unit; lone surrogates become
                    // the replacement character (Ruffle `ord`).
                    let code = match s.encode_utf16().next() {
                        Some(u) if (0xD800..0xE000).contains(&u) => 0xFFFD,
                        Some(u) => u as u32,
                        None => 0,
                    };
                    self.stack.push(Value::Num(code as f64));
                }
                0x33 | 0x37 => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let code = self.to_int32(&v);
                    // SWF6+: a single UTF-16 code unit (wrapping).
                    self.stack.push(Value::Str(String::from_utf16_lossy(&[code as u16])));
                }
                0x30 => {
                    let max = self.stack.pop().unwrap_or(Value::Undefined);
                    let max = self.to_int32(&max).max(0) as u64;
                    self.rng_state = self
                        .rng_state
                        .wrapping_mul(6364136223846793005)
                        .wrapping_add(1442695040888963407);
                    let v = if max > 0 { ((self.rng_state >> 33) % max) as f64 } else { 0.0 };
                    self.stack.push(Value::Num(v));
                }
                0x34 => {
                    self.stack.push(Value::Num(self.frame_time * 1000.0));
                }
                0x21 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.coerce_string(&a), self.coerce_string(&b));
                    self.stack.push(Value::Str(format!("{}{}", a, b)));
                }
                0x47 => {
                    // Add2: ToPrimitive both; concat if either is a
                    // string, otherwise numeric addition.
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let pa = self.to_primitive(&a);
                    let pb = self.to_primitive(&b);
                    if matches!(pa, Value::Str(_)) || matches!(pb, Value::Str(_)) {
                        let (sa, sb) = (self.coerce_string(&pa), self.coerce_string(&pb));
                        self.stack.push(Value::Str(format!("{}{}", sa, sb)));
                    } else {
                        let (na, nb) = (self.to_num(&pa), self.to_num(&pb));
                        self.stack.push(Value::Num(na + nb));
                    }
                }
                0x48 => {
                    // Less2: b.abstract_lt(a) (Ruffle action_less_2).
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let res = self.abstract_lt(&b, &a);
                    self.stack.push(res);
                }
                0x49 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);

                    let res = self.abstract_equals(&a, &b);
                    self.stack.push(Value::Bool(res));
                }
                0x66 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    if self.pc > 2600 && self.pc < 2750 {
                    }

                    let res = match (&a, &b) {
                        (Value::Undefined, Value::Undefined) | (Value::Null, Value::Null) => true,
                        (Value::Bool(x), Value::Bool(y)) => x == y,
                        (Value::Num(x), Value::Num(y)) => x == y,
                        (Value::Str(x), Value::Str(y)) => x == y,
                        _ => a.ptr_eq(&b),
                    };
                    self.stack.push(Value::Bool(res));
                }
                0x4A => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let n = self.to_num(&v);
                    self.stack.push(Value::Num(n));
                }
                0x4B => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let s = self.coerce_string(&v);
                    self.stack.push(Value::Str(s));
                }
                0x50 => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let n = self.to_num(&v) + 1.0;
                    self.stack.push(Value::Num(n));
                }
                0x51 => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let n = self.to_num(&v) - 1.0;
                    self.stack.push(Value::Num(n));
                }
                0x60 | 0x61 | 0x62 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_int32(&a), self.to_int32(&b));
                    let r = match op {
                        0x60 => a & b,
                        0x61 => a | b,
                        _ => a ^ b,
                    };
                    self.stack.push(Value::Num(r as f64));
                }
                0x63 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_int32(&a), self.to_int32(&b));
                    self.stack.push(Value::Num((a.wrapping_shl((b & 31) as u32)) as f64));
                }
                0x64 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_int32(&a), self.to_int32(&b));
                    self.stack.push(Value::Num((a.wrapping_shr((b & 31) as u32)) as f64));
                }
                0x65 => {
                    let b = self.stack.pop().unwrap_or(Value::Undefined);
                    let a = self.stack.pop().unwrap_or(Value::Undefined);
                    let (a, b) = (self.to_int32(&a), self.to_int32(&b));
                    self.stack.push(Value::Num(((a as u32).wrapping_shr((b & 31) as u32)) as f64));
                }
                0x2B => {
                    let _ = self.stack.pop();
                    self.stack.push(Value::Null);
                }
                0x44 => {
                    let v = self.stack.pop().unwrap_or(Value::Undefined);
                    let t = match v {
                        Value::Undefined => "undefined",
                        Value::Null => "null",
                        Value::Bool(_) => "boolean",
                        Value::Num(_) => "number",
                        Value::Str(_) => "string",
                        Value::Object(_) | Value::Generic(_) | Value::Array(_) | Value::Date(_) => "object",
                        Value::Function(_) | Value::Builtin(_) => "function",
                    };
                    self.stack.push(Value::Str(t.to_string()));
                }
                // ---- properties ----
                0x22 => {
                    let prop_raw = self.stack.pop().unwrap_or(Value::Undefined);
                    let prop = prop_raw.to_int();
                    let target_val = self.stack.pop().unwrap_or(Value::Undefined);
                    let target = self.current_target();
                    let v = get_property(self.display, self.state, self.tid, target.as_deref(), prop);
                    self.stack.push(v);
                }
                0x23 => {
                    let value = self.stack.pop().unwrap_or(Value::Undefined);
                    let prop = self.stack.pop().unwrap_or(Value::Undefined).to_int();
                    let _target_val = self.stack.pop().unwrap_or(Value::Undefined);
                    let target = self.current_target();
                    set_property(self.display, self.tid, target.as_deref(), prop, value);
                }
                0x26 => {
                    // Trace: undefined always prints "undefined" even
                    // when SWF < 7 coerces it to "" elsewhere.
                    let v = self.stack.pop().unwrap_or(Value::Undefined);

                    let line = if matches!(v, Value::Undefined) {
                        "undefined".to_string()
                    } else {
                        self.coerce_string(&v)
                    };
                    self.state.logs.push(line);
                }
                0x2C => {
                    // ImplementsOp: no-op for trace purposes.
                }
                // ---- unsupported: skip gracefully ----
                0x20 => {
                    // SetTarget2: pop target name
                    let _pop = self.stack.pop().unwrap_or(Value::Undefined); let s = self.coerce_string(&_pop);
                    self.target_stack.push(Some(s));
                }
                _ => {}
            }
        }
        Some(())
    }
}

// ---------------------------------------------------------------------------
// AMF0 serialization (SharedObject LSO files and LocalConnection
// messages), following Ruffle's `core/src/avm1/amf` rules.
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, PartialEq, Eq)]
enum AmfContext {
    SharedObject,
    LocalConnection,
}

/// AMF0 byte writer with a shared reference table. Handles are
/// assigned in first-write (pre-order) sequence.
struct Amf0Writer {
    out: Vec<u8>,
    refs: HashMap<usize, u16>,
    next_ref: u16,
}

impl Amf0Writer {
    fn new() -> Self {
        Self { out: Vec::new(), refs: HashMap::new(), next_ref: 0 }
    }

    /// Reserve the next reference handle without writing anything
    /// (the SharedObject LSO root data object takes slot 0).
    fn reserve_ref(&mut self) -> u16 {
        let h = self.next_ref;
        self.next_ref += 1;
        h
    }

    fn existing_ref(&self, id: usize) -> Option<u16> {
        self.refs.get(&id).copied()
    }

    fn take_ref(&mut self, id: usize) -> u16 {
        let h = self.next_ref;
        self.next_ref += 1;
        self.refs.insert(id, h);
        h
    }

    fn write_string(&mut self, s: &str) {
        let bytes = s.as_bytes();
        if bytes.len() > u16::MAX as usize {
            self.out.push(0x0D);
            self.out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        } else {
            self.out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        }
        self.out.extend_from_slice(bytes);
    }

    fn write_string_body(&mut self, s: &str) {
        let bytes = s.as_bytes();
        if bytes.len() > u16::MAX as usize {
            self.out.push(0x0C);
            self.out.extend_from_slice(&(bytes.len() as u32).to_le_bytes());
        } else {
            self.out.push(0x02);
            self.out.extend_from_slice(&(bytes.len() as u16).to_be_bytes());
        }
        self.out.extend_from_slice(bytes);
    }

    /// Write a named AMF0 element (name string + value).
    fn write_named(&mut self, interp: &mut Interp, name: &str, value: &Value, ctx: AmfContext) {
        self.write_string(name);
        self.write_value(interp, value, ctx);
    }

    fn write_value(&mut self, interp: &mut Interp, value: &Value, ctx: AmfContext) {
        match value {
            Value::Undefined | Value::Object(_) => {
                // Display objects serialize as Undefined.
                self.out.push(0x06);
            }
            Value::Null => self.out.push(0x05),
            Value::Bool(b) => {
                self.out.push(0x01);
                self.out.push(if *b { 1 } else { 0 });
            }
            Value::Num(n) => {
                self.out.push(0x00);
                self.out.extend_from_slice(&n.to_le_bytes());
            }
            Value::Str(s) => self.write_string_body(s),
            Value::Date(ms) => {
                self.out.push(0x0B);
                self.out.extend_from_slice(&ms.as_ref().to_le_bytes());
                self.out.extend_from_slice(&0u16.to_be_bytes());
            }
            Value::Function(_) | Value::Builtin(_) => {
                // Functions are skipped by callers; bare values
                // (top-level args) serialize as Undefined.
                self.out.push(0x06);
            }
            Value::Array(a) => self.write_array(interp, a, ctx),
            Value::Generic(o) => self.write_generic(interp, o, ctx),
        }
    }

    fn write_array(&mut self, interp: &mut Interp, a: &Rc<RefCell<Avm1Array>>, ctx: AmfContext) {
        let id = Rc::as_ptr(a) as usize;
        if let Some(h) = self.existing_ref(id) {
            self.out.push(0x07);
            self.out.extend_from_slice(&h.to_be_bytes());
            return;
        }
        self.take_ref(id);
        let (keys, length) = {
            let a = a.borrow();
            let len = if a.length < 0 { 0 } else { a.length as usize };
            (a.key_order.clone(), len)
        };
        // LocalConnection uses strict encoding only for dense,
        // purely numeric arrays without undefined/function/
        // display-object entries; SharedObject is always ECMA.
        let mut strict = false;
        let mut eff_len = length;
        if ctx == AmfContext::LocalConnection {
            let mut dense = keys.len() == length;
            for k in &keys {
                if let Some(idx) = parse_canonical_index(k) {
                    eff_len = eff_len.max(idx as usize + 1);
                } else {
                    dense = false;
                }
            }
            if dense && keys.len() == eff_len {
                let mut clean = true;
                for k in &keys {
                    match interp.amf_get_stored(&Value::Array(a.clone()), k) {
                        Value::Undefined | Value::Function(_) | Value::Object(_) => {
                            clean = false;
                        }
                        _ => {}
                    }
                }
                strict = clean;
            }
        }
        if strict {
            self.out.push(0x0A);
            // AMF0 strict-array count is big-endian.
            self.out.extend_from_slice(&(eff_len as u32).to_be_bytes());
            for i in 0..eff_len {
                let v = interp.get_own_prop(&Value::Array(a.clone()), &i.to_string());
                self.write_array_element(interp, &v, ctx);
            }
        } else {
            self.out.push(0x08);
            // ECMA-array length is big-endian.
            self.out.extend_from_slice(&(length as u32).to_be_bytes());
            let enum_keys = interp.enum_keys(&Value::Array(a.clone()));
            for k in enum_keys.iter().rev() {
                let v = interp.amf_get_stored(&Value::Array(a.clone()), k);
                if matches!(v, Value::Function(_) | Value::Builtin(_)) {
                    continue;
                }
                self.write_named(interp, k, &v, ctx);
            }
            self.out.extend_from_slice(&[0x00, 0x00, 0x09]);
        }
    }

    fn write_array_element(&mut self, interp: &mut Interp, value: &Value, ctx: AmfContext) {
        // In strict arrays, function elements become Undefined.
        if matches!(value, Value::Function(_) | Value::Builtin(_)) {
            self.out.push(0x06);
        } else {
            self.write_value(interp, value, ctx);
        }
    }

    fn write_generic(&mut self, interp: &mut Interp, o: &Rc<RefCell<Avm1Object>>, ctx: AmfContext) {
        let id = Rc::as_ptr(o) as usize;
        if let Some(h) = self.existing_ref(id) {
            self.out.push(0x07);
            self.out.extend_from_slice(&h.to_be_bytes());
            return;
        }
        if o.borrow().class == "XMLNode" {
            // Ruffle: LocalConnection writes Undefined;
            // SharedObject writes Unsupported (0x0D).
            self.out.push(if ctx == AmfContext::LocalConnection { 0x06 } else { 0x0D });
            return;
        }
        if o.borrow().class == "XML" {
            // XML values occupy a reference-table entry for
            // LocalConnection, but not for SharedObject LSOs.
            if ctx == AmfContext::LocalConnection {
                if let Some(h) = self.existing_ref(id) {
                    self.out.push(0x07);
                    self.out.extend_from_slice(&h.to_be_bytes());
                    return;
                }
                self.take_ref(id);
            }
            let s = interp.xml_to_string_of(&Value::Generic(o.clone()));
            self.out.push(0x0F);
            self.out.extend_from_slice(&(s.len() as u32).to_le_bytes());
            self.out.extend_from_slice(s.as_bytes());
            return;
        }
        self.take_ref(id);
        if let Some(class_name) = interp.amf_class_name(&Value::Generic(o.clone())) {
            self.out.push(0x10);
            self.write_string(&class_name);
        } else {
            self.out.push(0x03);
        }
        self.write_object_body(interp, &Value::Generic(o.clone()), ctx);
    }

    /// Write `name/value` pairs for the own stored properties of an
    /// object, in insertion order, then the 0x00 terminator. Accessor
    /// properties serialize as Undefined; function-valued properties
    /// are skipped entirely.
    fn write_object_body(&mut self, interp: &mut Interp, obj: &Value, ctx: AmfContext) {
        let keys = interp.enum_keys_uncapped(obj);
        for key in keys.iter().rev() {
            let v = interp.amf_get_stored_uncapped(obj, key);
            if matches!(v, Value::Function(_) | Value::Builtin(_)) {
                continue;
            }
            self.write_named(interp, key, &v, ctx);
        }
        self.out.extend_from_slice(&[0x00, 0x00, 0x09]);
    }
}

/// AMF0 byte reader with a reference cache. Handles index into
/// `cache` in first-appearance order.
struct Amf0Reader {
    data: Vec<u8>,
    pos: usize,
    cache: Vec<Value>,
    ctx: AmfContext,
    /// Next AMF0 wire reference index (all referenceable
    /// values, including LC XML slots).
    wire_count: usize,
    /// LC-only XML wire slots: index -> (value, containing value).
    xml_refs: HashMap<usize, (Value, Option<Value>)>,
    /// LC-only per-wire-slot Date timestamps.
    date_times: Vec<Option<f64>>,
    /// Ancestor values currently being read (containing values).
    parents: Vec<Value>,
}

impl Amf0Reader {
    fn new(data: Vec<u8>, ctx: AmfContext) -> Self {
        Self { data, pos: 0, cache: Vec::new(), ctx, wire_count: 0, xml_refs: HashMap::new(), date_times: Vec::new(), parents: Vec::new() }
    }

    fn alloc_wire(&mut self) -> Option<usize> {
        if self.wire_count >= 65536 { return None; }
        let idx = self.wire_count;
        self.wire_count += 1;
        if self.ctx == AmfContext::LocalConnection {
            self.date_times.push(None);
        }
        Some(idx)
    }

    fn byte(&mut self) -> Option<u8> {
        let b = *self.data.get(self.pos)?;
        self.pos += 1;
        Some(b)
    }

    fn take(&mut self, n: usize) -> Option<Vec<u8>> {
        let end = self.pos.checked_add(n)?;
        let v = self.data.get(self.pos..end)?.to_vec();
        self.pos = end;
        Some(v)
    }

    fn u16_be(&mut self) -> Option<u16> {
        let b = self.take(2)?;
        Some(u16::from_be_bytes([b[0], b[1]]))
    }

    fn u32_le(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn u32_be(&mut self) -> Option<u32> {
        let b = self.take(4)?;
        Some(u32::from_be_bytes([b[0], b[1], b[2], b[3]]))
    }

    fn f64_le(&mut self) -> Option<f64> {
        let b = self.take(8)?;
        Some(f64::from_le_bytes([b[0], b[1], b[2], b[3], b[4], b[5], b[6], b[7]]))
    }

    fn read_string(&mut self) -> Option<String> {
        let len = self.u16_be()? as usize;
        let b = self.take(len)?;
        Some(String::from_utf8_lossy(&b).into_owned())
    }

    /// Read one AMF0 value. `in_cache` handling: object/array/date
    /// values are pushed to the cache as they are first seen.
    fn read_value(&mut self, interp: &mut Interp) -> Option<Value> {
        let marker = self.byte()?;
        match marker {
            0x00 => self.f64_le().map(Value::Num),
            0x01 => self.byte().map(|b| Value::Bool(b != 0)),
            0x02 => {
                let s = self.read_string()?;
                Some(Value::Str(s))
            }
            0x03 => self.read_object(interp),
            0x04 => Some(Value::Undefined), // MovieClip
            0x05 => Some(Value::Null),
            0x06 => Some(Value::Undefined),
            0x07 => {
                let h = self.u16_be()? as usize;
                if self.ctx == AmfContext::LocalConnection {
                    // Top-level references to XML wire slots
                    // resolve to the containing value (or the
                    // XML itself); nested ones fall through to
                    // the shifted ordinary cache below.
                    if self.parents.is_empty() {
                        if let Some((xml_value, containing)) = self.xml_refs.get(&h).cloned() {
                            return Some(containing.unwrap_or(xml_value));
                        }
                    }
                    if let Some(Some(ms)) = self.date_times.get(h) {
                        return Some(interp.amf_deserialize_date(*ms));
                    }
                }
                // Invalid references resolve to undefined.
                Some(self.cache.get(h).cloned().unwrap_or(Value::Undefined))
            }
            0x08 => self.read_ecma_array(interp),
            0x0A => self.read_strict_array(interp),
            0x0B => {
                let ms = self.f64_le()?;
                let _tz = self.u16_be()?;
                if let Some(idx) = self.alloc_wire() {
                    if self.ctx == AmfContext::LocalConnection {
                        self.date_times[idx] = Some(ms);
                    }
                }
                let v = interp.amf_deserialize_date(ms);
                self.cache.push(v.clone());
                Some(v)
            }
            0x0C => {
                let len = self.u32_le()? as usize;
                let b = self.take(len)?;
                Some(Value::Str(String::from_utf8_lossy(&b).into_owned()))
            }
            0x0D => Some(Value::Undefined), // Unsupported
            0x0E => Some(Value::Undefined), // RecordSet
            0x0F => {
                // XML: u32 length prefix. LocalConnection tracks
                // it in a separate wire-slot table (not the
                // ordinary cache); SharedObject does not track
                // XML references at all.
                let len = self.u32_le()? as usize;
                let b = self.take(len)?;
                let s = String::from_utf8_lossy(&b).into_owned();
                let v = Value::Generic(interp.amf_make_xml(s));
                if self.ctx == AmfContext::LocalConnection {
                    if let Some(idx) = self.alloc_wire() {
                        self.xml_refs.insert(idx, (v.clone(), self.parents.last().cloned()));
                    }
                }
                Some(v)
            }
            0x10 => {
                let class = self.read_string()?;
                self.read_typed_object(interp, &class)
            }
            _ => None,
        }
    }

    fn read_strict_array(&mut self, interp: &mut Interp) -> Option<Value> {
        // AMF0 strict-array count is a big-endian u32.
        let count = self.u32_be()? as usize;
        self.alloc_wire();
        let a = make_array(&mut *interp.state);
        a.borrow_mut().length = count as i64;
        self.cache.push(Value::Array(a.clone()));
        self.parents.push(Value::Array(a.clone()));
        let mut ok = true;
        for i in 0..count {
            match self.read_value(interp) {
                Some(v) => {
                    let mut a = a.borrow_mut();
                    a.elems.insert(i as i64, v);
                    a.key_order.push(i.to_string());
                    a.order.push(i.to_string());
                }
                None => { ok = false; break; }
            }
        }
        self.parents.pop();
        if !ok { return None; }
        Some(Value::Array(a))
    }

    fn read_ecma_array(&mut self, interp: &mut Interp) -> Option<Value> {
        // ECMA-array length is big-endian (as in strict arrays).
        let len = self.u32_be()? as usize;
        self.alloc_wire();
        let a = make_array(&mut *interp.state);
        a.borrow_mut().length = len as i64;
        self.cache.push(Value::Array(a.clone()));
        self.parents.push(Value::Array(a.clone()));
        loop {
            if self.byte()? == 0x09 {
                break;
            }
            self.pos -= 1;
            let name_len = self.u16_be()? as usize;
            if name_len == 0 {
                let _ = self.byte()?; // ObjectEnd 0x09
                break;
            }
            let nb = self.take(name_len)?;
            let name = String::from_utf8_lossy(&nb).into_owned();
            let v = self.read_value(interp)?;
            let mut a = a.borrow_mut();
            // Membership via the maps (O(1)): key_order/order are
            // append-only and duplicate-free, and a key is in them
            // iff it was already inserted here.
            if let Some(idx) = parse_canonical_index(&name) {
                let fresh = !a.elems.contains_key(&idx);
                a.elems.insert(idx, v);
                if fresh {
                    a.key_order.push(name.clone());
                    a.order.push(name);
                }
                if idx >= a.length {
                    a.length = idx + 1;
                }
            } else {
                let fresh = !a.props.contains_key(&name);
                a.props.insert(name.clone(), v);
                if fresh {
                    a.key_order.push(name);
                }
            }
        }
        self.parents.pop();
        Some(Value::Array(a))
    }

    fn read_object_body(&mut self, interp: &mut Interp, obj: &Value) -> Option<()> {
        loop {
            if self.byte()? == 0x09 {
                return Some(());
            }
            self.pos -= 1;
            let name_len = self.u16_be()? as usize;
            if name_len == 0 {
                let _ = self.byte()?; // ObjectEnd 0x09
                return Some(());
            }
            let nb = self.take(name_len)?;
            let name = String::from_utf8_lossy(&nb).into_owned();
            let v = self.read_value(interp)?;
            interp.amf_set_deserialized(obj, &name, v);
        }
    }

    fn read_object(&mut self, interp: &mut Interp) -> Option<Value> {
        self.alloc_wire();
        let o = Rc::new(RefCell::new(Avm1Object {
            class: "Object".to_string(),
            proto: Some(Value::Generic(interp.state.proto_for("Object"))),
            ..Default::default()
        }));
        self.cache.push(Value::Generic(o.clone()));
        self.parents.push(Value::Generic(o.clone()));
        let r = self.read_object_body(interp, &Value::Generic(o.clone()));
        self.parents.pop();
        r?;
        Some(Value::Generic(o))
    }

    fn read_typed_object(&mut self, interp: &mut Interp, class: &str) -> Option<Value> {
        let mut ctor: Option<Value> = None;
        for (ptr, name) in &interp.state.class_registrations {
            if name == class {
                // Recover the constructor from the globals / a
                // stored reference table keyed by pointer.
                if let Some(v) = interp.amf_ctor_by_ptr(*ptr) {
                    ctor = Some(v);
                    break;
                }
            }
        }
        let obj = if let Some(ctor) = ctor {
            match interp.call_value(&ctor, Value::Undefined, Vec::new()) {
                Value::Generic(o) => Value::Generic(o),
                Value::Array(_) => Value::Array(Rc::new(RefCell::new(Avm1Array::default()))),
                _ => Value::Generic(interp.amf_make_plain(class)),
            }
        } else {
            Value::Generic(interp.amf_make_plain(class))
        };
        self.alloc_wire();
        self.cache.push(obj.clone());
        self.parents.push(obj.clone());
        let r = self.read_object_body(interp, &obj);
        self.parents.pop();
        r?;
        Some(obj)
    }
}

/// Canonical (non-negative, no leading zeros) array index parse.
fn parse_canonical_index(name: &str) -> Option<i64> {
    if name.is_empty() || !name.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    if name.len() > 1 && name.starts_with('0') {
        return None;
    }
    name.parse::<i64>().ok()
}

/// Execute a DoAction block for the given thread. `frame_time` is seconds since start.
pub fn execute(display: &mut DisplayList, state: &mut AvmState, tid: usize, code: &[u8], frame_time: f64) {
    if !display.thread_alive(tid) {
        return;
    }
    if display.max_recursion > 0 {
        state.max_recursion = display.max_recursion;
    }
    let mut interp = Interp {
        display,
        state,
        tid,
        code,
        pc: 0,
        stack: Vec::new(),
        constants: Vec::new(),
        regs: vec![Value::Undefined; 256],
        target_stack: Vec::new(),
        with_scope: Vec::new(),
        locals: HashMap::new(),
        this_value: Value::Undefined,
        callee: Value::Undefined,
        in_function: false,
        base_clip: None,
        method_call: false,
        next_call_depth: 0,
            next_is_new: false,
        thrown: None,
        thrown_uncatchable: false,
        rng_state: 0x9E3779B97F4A7C15,
        frames: Vec::new(),
        frame_time,
        guard: 0,
        return_value: None,
    };
    let _ = interp.run();
    // Deliver queued LocalConnection messages after the action
    // block, mirroring Ruffle's update_connections per frame.
    interp.deliver_lc_queue();
    // Surface uncaught throws (from the action block or from
    // deferred LC resolution) like Ruffle's player warning.
    if let Some(thrown) = interp.thrown.take() {
        // Recursion-limit errors are uncatchable and halt the VM
        // silently (no warning line in Ruffle's capture).
        if !interp.thrown_uncatchable {
            let line = format!("Warning: Uncaught exception, {}", interp.coerce_string(&thrown));
            interp.state.logs.push(line);
        }
    } else if let Some(thrown) = interp.state.pending_throw.take() {
        let line = format!("Warning: Uncaught exception, {}", interp.coerce_string(&thrown));
        interp.state.logs.push(line);
    }
}

/// Fire button actions (define-button action lists are parsed but not fully
/// interpreted; kept as a hook for future work).
#[allow(dead_code)]
pub fn button_actions(display: &DisplayList, obj: usize) -> Vec<(u16, std::rc::Rc<Vec<u8>>)> {
    if let Some(ch) = &display.objects[obj].character {
        if let Character::Button(def) = &**ch {
            return def.actions.clone();
        }
    }
    Vec::new()
}
