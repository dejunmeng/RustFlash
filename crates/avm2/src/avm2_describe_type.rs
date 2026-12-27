//! Clean-room port of Ruffle's `avmplus.describeTypeJSON`
//! (`core/src/avm2/globals/avmplus.rs`) and the Flash
//! `flash.utils.describeType` XML format, as pure functions over
//! neutral input structs that the VM layer fills from its trait
//! tables.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_describe_type.rs`.
//!
//! Flag values are Ruffle's `DescribeTypeFlags` bitflags (note:
//! `HIDE_NSURI_METHODS` is bit 0, `INCLUDE_TRAITS` is bit 8).
//!
//! The JSON output mirrors the object Ruffle builds: `name`,
//! `isDynamic` (the negation of sealed), `isFinal`, `isStatic`,
//! then `traits` (null unless `INCLUDE_TRAITS`, and the whole call
//! returns `None` when `USE_ITRAITS` is set but the class has no
//! interface class). Section arrays are null unless their
//! `INCLUDE_*` flag is set; variables/methods get `metadata: []`
//! under `INCLUDE_METADATA`, accessors only when the combined
//! getter+setter metadata is non-empty. Trait order follows the
//! input order (Ruffle iterates its vtable; the corpus sorts by
//! name before printing).
//!
//! The XML output follows the Flash `describeType` shape seen in
//! the `describe_type_basic` corpus (`<type>` root with
//! `<extendsClass>`, `<implementsInterface>`, `<variable>`,
//! `<constant>`, `<accessor>`, `<method>`, `<constructor>`,
//! `<metadata>` children). Ruffle does not implement the XML
//! variant, so attribute/element choices there are modeled on the
//! corpus and Flash documentation rather than a reference port.
//! The `base` attribute is emitted only when
//! [`DescribeInput::base_name`] is set, and static (class-object)
//! descriptions are emitted in the instance form (no `<factory>`
//! wrapper).
//!
//! Approximations: `HIDE_NSURI_METHODS` compares trait URIs by
//! string equality against [`DescribeInput::superclass_method_uris`]
//! (Ruffle uses namespace version matching); API-version filtering
//! drops traits whose `api_version` exceeds
//! [`DescribeInput::root_api_version`].

/// Hide methods whose namespace URI matches a method namespace
/// declared on the superclass (Ruffle's `HIDE_NSURI_METHODS`).
pub const HIDE_NSURI_METHODS: u32 = 1 << 0;
/// Include the `bases` array of superclass qualified names.
pub const INCLUDE_BASES: u32 = 1 << 1;
/// Include the `interfaces` array.
pub const INCLUDE_INTERFACES: u32 = 1 << 2;
/// Include the `variables` array (slots and constants).
pub const INCLUDE_VARIABLES: u32 = 1 << 3;
/// Include the `accessors` array.
pub const INCLUDE_ACCESSORS: u32 = 1 << 4;
/// Include the `methods` array.
pub const INCLUDE_METHODS: u32 = 1 << 5;
/// Include `metadata` arrays on traits.
pub const INCLUDE_METADATA: u32 = 1 << 6;
/// Include the `constructor` parameter array (only when the
/// constructor takes at least one parameter).
pub const INCLUDE_CONSTRUCTOR: u32 = 1 << 7;
/// Include the `traits` object at all (otherwise `traits: null`).
pub const INCLUDE_TRAITS: u32 = 1 << 8;
/// Describe the interface class (`i_class`) instead of the class;
/// the call yields `None` when there is none.
pub const USE_ITRAITS: u32 = 1 << 9;
/// Hide methods declared by `Object`.
pub const HIDE_OBJECT: u32 = 1 << 10;

/// One metadata entry: a name plus key/value argument pairs.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribeMetadata {
    pub name: String,
    pub args: Vec<(String, String)>,
}

/// One method/constructor parameter. `type_name: None` renders as
/// `"*"`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribeParam {
    pub type_name: Option<String>,
    pub optional: bool,
}

/// A trait as the VM layer sees it, with just the fields
/// `describeType` reports.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum DescribeTrait {
    /// A slot (`readwrite`) or constant (`readonly`).
    Variable {
        name: String,
        /// Declared type; `None` renders as `"*"`.
        type_name: Option<String>,
        is_const: bool,
        /// Namespace URI; `None` or empty renders as `null` (JSON).
        uri: Option<String>,
        is_public: bool,
        api_version: u32,
        metadata: Vec<DescribeMetadata>,
    },
    /// A method.
    Method {
        name: String,
        /// Return type; `None` renders as `"*"`.
        return_type: Option<String>,
        /// Qualified name of the declaring class.
        declared_by: String,
        uri: Option<String>,
        is_public: bool,
        api_version: u32,
        params: Vec<DescribeParam>,
        metadata: Vec<DescribeMetadata>,
        /// Also declared by an interface of the declaring class
        /// (such traits are omitted from the output).
        in_interface: bool,
    },
    /// A virtual property (getter and/or setter). The `Some(...)`
    /// payload is the getter return type / setter parameter type,
    /// with `None` meaning present but untyped (`"*"`).
    Accessor {
        name: String,
        get: Option<Option<String>>,
        set: Option<Option<String>>,
        declared_by: String,
        uri: Option<String>,
        is_public: bool,
        api_version: u32,
        get_metadata: Vec<DescribeMetadata>,
        set_metadata: Vec<DescribeMetadata>,
        in_interface: bool,
    },
}

/// Neutral description of one class, filled by the VM layer.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DescribeInput {
    /// Qualified class name with `$` removed, e.g.
    /// `com.ruffle::RuffleTest`.
    pub name: String,
    /// Sealed classes report `isDynamic = false`.
    pub is_sealed: bool,
    pub is_final: bool,
    /// Whether the described value is a class object itself.
    pub is_static: bool,
    /// XML-only `base` attribute (e.g. `"Class"` for class objects,
    /// `"Object"` for instances); `None` omits it.
    pub base_name: Option<String>,
    /// Superclass chain, nearest first (qualified names).
    pub bases: Vec<String>,
    /// Implemented interfaces (qualified names).
    pub interfaces: Vec<String>,
    /// All traits, in vtable order.
    pub traits: Vec<DescribeTrait>,
    /// Instance-initializer parameters, if any.
    pub constructor: Option<Vec<DescribeParam>>,
    /// The interface class, for `USE_ITRAITS`.
    pub i_class: Option<Box<DescribeInput>>,
    /// URIs of method namespaces declared on the superclass, for
    /// `HIDE_NSURI_METHODS`.
    pub superclass_method_uris: Vec<String>,
    /// Root API version traits are filtered against.
    pub root_api_version: u32,
}

fn display_type(type_name: &Option<String>) -> String {
    type_name.clone().unwrap_or_else(|| "*".to_string())
}

fn normalize_uri(uri: &Option<String>) -> Option<String> {
    uri.as_deref()
        .filter(|uri| !uri.is_empty())
        .map(|uri| uri.to_string())
}

fn trait_visible(
    input: &DescribeInput,
    flags: u32,
    uri: &Option<String>,
    is_public: bool,
    api_version: u32,
) -> bool {
    if !is_public || api_version > input.root_api_version {
        return false;
    }
    if flags & HIDE_NSURI_METHODS != 0 {
        if let Some(uri) = normalize_uri(uri) {
            if input.superclass_method_uris.contains(&uri) {
                return false;
            }
        }
    }
    true
}

fn metadata_json(entries: &[DescribeMetadata]) -> Json {
    Json::Array(
        entries
            .iter()
            .map(|entry| {
                Json::Object(vec![
                    ("name".to_string(), Json::Str(entry.name.clone())),
                    (
                        "value".to_string(),
                        Json::Array(
                            entry
                                .args
                                .iter()
                                .map(|(key, value)| {
                                    Json::Object(vec![
                                        ("key".to_string(), Json::Str(key.clone())),
                                        ("value".to_string(), Json::Str(value.clone())),
                                    ])
                                })
                                .collect(),
                        ),
                    ),
                ])
            })
            .collect(),
    )
}

fn params_json(params: &[DescribeParam]) -> Json {
    Json::Array(
        params
            .iter()
            .map(|param| {
                Json::Object(vec![
                    ("type".to_string(), Json::Str(display_type(&param.type_name))),
                    ("optional".to_string(), Json::Bool(param.optional)),
                ])
            })
            .collect(),
    )
}

/// Build the `traits` JSON object for a (possibly i_class-swapped)
/// input, honouring the `INCLUDE_*` flags.
fn traits_json(input: &DescribeInput, flags: u32) -> Json {
    let mut bases: Vec<Json> = Vec::new();
    let mut interfaces: Vec<Json> = Vec::new();
    let mut variables: Vec<Json> = Vec::new();
    let mut accessors: Vec<Json> = Vec::new();
    let mut methods: Vec<Json> = Vec::new();

    if flags & INCLUDE_BASES != 0 {
        bases = input.bases.iter().map(|name| Json::Str(name.clone())).collect();
    }
    if flags & INCLUDE_INTERFACES != 0 {
        interfaces = input
            .interfaces
            .iter()
            .map(|name| Json::Str(name.clone()))
            .collect();
    }

    for trait_ in &input.traits {
        match trait_ {
            DescribeTrait::Variable {
                name,
                type_name,
                is_const,
                uri,
                is_public,
                api_version,
                metadata,
            } => {
                if flags & INCLUDE_VARIABLES == 0
                    || !trait_visible(input, flags, uri, *is_public, *api_version)
                {
                    continue;
                }
                variables.push(Json::Object(vec![
                    ("name".to_string(), Json::Str(name.clone())),
                    ("type".to_string(), Json::Str(display_type(type_name))),
                    (
                        "access".to_string(),
                        Json::Str(if *is_const {
                            "readonly".to_string()
                        } else {
                            "readwrite".to_string()
                        }),
                    ),
                    (
                        "uri".to_string(),
                        normalize_uri(uri).map(Json::Str).unwrap_or(Json::Null),
                    ),
                    (
                        "metadata".to_string(),
                        if flags & INCLUDE_METADATA != 0 {
                            metadata_json(metadata)
                        } else {
                            Json::Null
                        },
                    ),
                ]));
            }
            DescribeTrait::Method {
                name,
                return_type,
                declared_by,
                uri,
                is_public,
                api_version,
                params,
                metadata,
                in_interface,
            } => {
                if flags & INCLUDE_METHODS == 0
                    || *in_interface
                    || (flags & HIDE_OBJECT != 0 && declared_by == "Object")
                    || !trait_visible(input, flags, uri, *is_public, *api_version)
                {
                    continue;
                }
                methods.push(Json::Object(vec![
                    ("name".to_string(), Json::Str(name.clone())),
                    ("returnType".to_string(), Json::Str(display_type(return_type))),
                    ("declaredBy".to_string(), Json::Str(declared_by.clone())),
                    (
                        "uri".to_string(),
                        normalize_uri(uri).map(Json::Str).unwrap_or(Json::Null),
                    ),
                    ("parameters".to_string(), params_json(params)),
                    (
                        "metadata".to_string(),
                        if flags & INCLUDE_METADATA != 0 {
                            metadata_json(metadata)
                        } else {
                            Json::Null
                        },
                    ),
                ]));
            }
            DescribeTrait::Accessor {
                name,
                get,
                set,
                declared_by,
                uri,
                is_public,
                api_version,
                get_metadata,
                set_metadata,
                in_interface,
            } => {
                if flags & INCLUDE_ACCESSORS == 0
                    || *in_interface
                    || !trait_visible(input, flags, uri, *is_public, *api_version)
                {
                    continue;
                }
                let access = match (get, set) {
                    (Some(_), Some(_)) => "readwrite",
                    (Some(_), None) => "readonly",
                    (None, Some(_)) => "writeonly",
                    (None, None) => continue,
                };
                // Type comes from the getter's return type, else the
                // setter's first parameter type.
                let accessor_type = match (get, set) {
                    (Some(type_name), _) => display_type(type_name),
                    (None, Some(type_name)) => display_type(type_name),
                    (None, None) => unreachable!(),
                };
                let mut combined_metadata = get_metadata.clone();
                combined_metadata.extend(set_metadata.iter().cloned());
                accessors.push(Json::Object(vec![
                    ("name".to_string(), Json::Str(name.clone())),
                    ("access".to_string(), Json::Str(access.to_string())),
                    ("type".to_string(), Json::Str(accessor_type)),
                    ("declaredBy".to_string(), Json::Str(declared_by.clone())),
                    (
                        "uri".to_string(),
                        normalize_uri(uri).map(Json::Str).unwrap_or(Json::Null),
                    ),
                    (
                        "metadata".to_string(),
                        if flags & INCLUDE_METADATA != 0 && !combined_metadata.is_empty() {
                            metadata_json(&combined_metadata)
                        } else {
                            Json::Null
                        },
                    ),
                ]));
            }
        }
    }

    let constructor = match &input.constructor {
        Some(params) if flags & INCLUDE_CONSTRUCTOR != 0 && !params.is_empty() => {
            params_json(params)
        }
        _ => Json::Null,
    };

    Json::Object(vec![
        (
            "bases".to_string(),
            if flags & INCLUDE_BASES != 0 {
                Json::Array(bases)
            } else {
                Json::Null
            },
        ),
        (
            "interfaces".to_string(),
            if flags & INCLUDE_INTERFACES != 0 {
                Json::Array(interfaces)
            } else {
                Json::Null
            },
        ),
        (
            "variables".to_string(),
            if flags & INCLUDE_VARIABLES != 0 {
                Json::Array(variables)
            } else {
                Json::Null
            },
        ),
        (
            "accessors".to_string(),
            if flags & INCLUDE_ACCESSORS != 0 {
                Json::Array(accessors)
            } else {
                Json::Null
            },
        ),
        (
            "methods".to_string(),
            if flags & INCLUDE_METHODS != 0 {
                Json::Array(methods)
            } else {
                Json::Null
            },
        ),
        ("constructor".to_string(), constructor),
        (
            "metadata".to_string(),
            if flags & INCLUDE_METADATA != 0 {
                // Ruffle stubs top-level metadata as an empty array.
                Json::Array(Vec::new())
            } else {
                Json::Null
            },
        ),
    ])
}

/// Describe a class as the JSON string `avmplus.describeTypeJSON`
/// returns (serialised). Returns `None` when `USE_ITRAITS` is set
/// and the input has no interface class.
pub fn describe_type_json(input: &DescribeInput, flags: u32) -> Option<String> {
    let mut used = input;
    if flags & USE_ITRAITS != 0 {
        used = input.i_class.as_deref()?;
    }
    let root = Json::Object(vec![
        ("name".to_string(), Json::Str(used.name.clone())),
        ("isDynamic".to_string(), Json::Bool(!used.is_sealed)),
        ("isFinal".to_string(), Json::Bool(used.is_final)),
        ("isStatic".to_string(), Json::Bool(used.is_static)),
        (
            "traits".to_string(),
            if flags & INCLUDE_TRAITS != 0 {
                traits_json(used, flags)
            } else {
                Json::Null
            },
        ),
    ]);
    Some(serialize_json(&root))
}

// ---------------------------------------------------------------------------
// Minimal JSON model + pretty printer (2-space indent).
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
enum Json {
    Null,
    Bool(bool),
    Str(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

fn escape_json_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{:04x}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn serialize_json(value: &Json) -> String {
    let mut out = String::new();
    write_json(value, 0, &mut out);
    out
}

fn write_json(value: &Json, indent: usize, out: &mut String) {
    match value {
        Json::Null => out.push_str("null"),
        Json::Bool(b) => out.push_str(if *b { "true" } else { "false" }),
        Json::Str(s) => {
            out.push('"');
            out.push_str(&escape_json_string(s));
            out.push('"');
        }
        Json::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push_str("[\n");
            for (i, item) in items.iter().enumerate() {
                out.push_str(&"  ".repeat(indent + 1));
                write_json(item, indent + 1, out);
                if i + 1 < items.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(indent));
            out.push(']');
        }
        Json::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push_str("{\n");
            for (i, (key, value)) in entries.iter().enumerate() {
                out.push_str(&"  ".repeat(indent + 1));
                out.push('"');
                out.push_str(&escape_json_string(key));
                out.push_str("\": ");
                write_json(value, indent + 1, out);
                if i + 1 < entries.len() {
                    out.push(',');
                }
                out.push('\n');
            }
            out.push_str(&"  ".repeat(indent));
            out.push('}');
        }
    }
}

// ---------------------------------------------------------------------------
// XML output (flash.utils.describeType shape).
// ---------------------------------------------------------------------------

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            c => out.push(c),
        }
    }
    out
}

fn xml_attr(name: &str, value: &str) -> String {
    format!(" {}=\"{}\"", name, xml_escape(value))
}

/// Describe a class as an XML string in the `flash.utils.describeType`
/// shape. `USE_ITRAITS` swaps in the interface class (a `None` input
/// interface class yields an empty string).
pub fn describe_type_xml(input: &DescribeInput, flags: u32) -> String {
    let mut used = input;
    if flags & USE_ITRAITS != 0 {
        match input.i_class.as_deref() {
            Some(i_class) => used = i_class,
            None => return String::new(),
        }
    }
    let mut out = String::new();
    out.push_str("<type");
    out.push_str(&xml_attr("name", &used.name));
    if let Some(base) = &used.base_name {
        out.push_str(&xml_attr("base", base));
    }
    out.push_str(&xml_attr("isDynamic", if used.is_sealed { "false" } else { "true" }));
    out.push_str(&xml_attr("isFinal", if used.is_final { "true" } else { "false" }));
    out.push_str(&xml_attr("isStatic", if used.is_static { "true" } else { "false" }));
    out.push('>');

    if flags & INCLUDE_BASES != 0 {
        for base in &used.bases {
            out.push_str(&format!("\n  <extendsClass type=\"{}\"/>", xml_escape(base)));
        }
    }
    if flags & INCLUDE_INTERFACES != 0 {
        for interface in &used.interfaces {
            out.push_str(&format!(
                "\n  <implementsInterface type=\"{}\"/>",
                xml_escape(interface)
            ));
        }
    }

    for trait_ in &used.traits {
        match trait_ {
            DescribeTrait::Variable {
                name,
                type_name,
                is_const,
                uri,
                is_public,
                api_version,
                metadata,
            } => {
                if flags & INCLUDE_VARIABLES == 0
                    || !trait_visible(used, flags, uri, *is_public, *api_version)
                {
                    continue;
                }
                let element = if *is_const { "constant" } else { "variable" };
                out.push_str(&format!(
                    "\n  <{element}{name}{type}/> ",
                    name = xml_attr("name", name),
                    type = xml_attr("type", &display_type(type_name)),
                ));
                // Trim the trailing space added above for readability.
                out.pop();
                if flags & INCLUDE_METADATA != 0 {
                    for entry in metadata {
                        out.push_str(&xml_metadata(entry, 2));
                    }
                }
            }
            DescribeTrait::Method {
                name,
                return_type,
                declared_by,
                uri,
                is_public,
                api_version,
                params,
                metadata,
                in_interface,
            } => {
                if flags & INCLUDE_METHODS == 0
                    || *in_interface
                    || (flags & HIDE_OBJECT != 0 && declared_by == "Object")
                    || !trait_visible(used, flags, uri, *is_public, *api_version)
                {
                    continue;
                }
                let mut line = String::from("\n  <method");
                line.push_str(&xml_attr("name", name));
                line.push_str(&xml_attr("declaredBy", declared_by));
                line.push_str(&xml_attr("returnType", &display_type(return_type)));
                if let Some(uri) = normalize_uri(uri) {
                    line.push_str(&xml_attr("uri", &uri));
                }
                if params.is_empty() {
                    line.push_str("/>");
                    out.push_str(&line);
                } else {
                    line.push('>');
                    out.push_str(&line);
                    for (i, param) in params.iter().enumerate() {
                        out.push_str(&format!(
                            "\n    <parameter index=\"{}\" type=\"{}\" optional=\"{}\"/>",
                            i + 1,
                            xml_escape(&display_type(&param.type_name)),
                            param.optional
                        ));
                    }
                    out.push_str("\n  </method>");
                }
                if flags & INCLUDE_METADATA != 0 {
                    for entry in metadata {
                        out.push_str(&xml_metadata(entry, 2));
                    }
                }
            }
            DescribeTrait::Accessor {
                name,
                get,
                set,
                declared_by,
                uri,
                is_public,
                api_version,
                get_metadata,
                set_metadata,
                in_interface,
            } => {
                if flags & INCLUDE_ACCESSORS == 0
                    || *in_interface
                    || !trait_visible(used, flags, uri, *is_public, *api_version)
                {
                    continue;
                }
                let access = match (get, set) {
                    (Some(_), Some(_)) => "readwrite",
                    (Some(_), None) => "readonly",
                    (None, Some(_)) => "writeonly",
                    (None, None) => continue,
                };
                let accessor_type = match (get, set) {
                    (Some(type_name), _) => display_type(type_name),
                    (None, Some(type_name)) => display_type(type_name),
                    (None, None) => unreachable!(),
                };
                let mut line = String::from("\n  <accessor");
                line.push_str(&xml_attr("name", name));
                line.push_str(&xml_attr("access", access));
                line.push_str(&xml_attr("type", &accessor_type));
                line.push_str(&xml_attr("declaredBy", declared_by));
                if let Some(uri) = normalize_uri(uri) {
                    line.push_str(&xml_attr("uri", &uri));
                }
                line.push_str("/>");
                out.push_str(&line);
                if flags & INCLUDE_METADATA != 0 {
                    for entry in get_metadata.iter().chain(set_metadata.iter()) {
                        out.push_str(&xml_metadata(entry, 2));
                    }
                }
            }
        }
    }

    if let Some(params) = &used.constructor {
        if flags & INCLUDE_CONSTRUCTOR != 0 && !params.is_empty() {
            out.push_str("\n  <constructor>");
            for (i, param) in params.iter().enumerate() {
                out.push_str(&format!(
                    "\n    <parameter index=\"{}\" type=\"{}\" optional=\"{}\"/>",
                    i + 1,
                    xml_escape(&display_type(&param.type_name)),
                    param.optional
                ));
            }
            out.push_str("\n  </constructor>");
        }
    }

    out.push_str("\n</type>");
    out
}

fn xml_metadata(entry: &DescribeMetadata, indent: usize) -> String {
    let pad = "  ".repeat(indent);
    let mut out = format!("\n{pad}<metadata name=\"{}\">", xml_escape(&entry.name));
    for (key, value) in &entry.args {
        out.push_str(&format!(
            "\n{}<argument key=\"{}\" value=\"{}\"/>",
            "  ".repeat(indent + 1),
            xml_escape(key),
            xml_escape(value)
        ));
    }
    out.push_str(&format!("\n{pad}</metadata>"));
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    fn param(type_name: Option<&str>, optional: bool) -> DescribeParam {
        DescribeParam {
            type_name: type_name.map(|t| t.to_string()),
            optional,
        }
    }

    fn meta(name: &str, args: &[(&str, &str)]) -> DescribeMetadata {
        DescribeMetadata {
            name: name.to_string(),
            args: args
                .iter()
                .map(|(k, v)| (k.to_string(), v.to_string()))
                .collect(),
        }
    }

    /// Mirrors the describe_type_json corpus: RuffleTest extends
    /// RuffleBase, implements MyInterface.
    fn ruffle_test() -> DescribeInput {
        DescribeInput {
            name: "com.ruffle::RuffleTest".to_string(),
            is_sealed: true,
            is_final: false,
            is_static: false,
            base_name: Some("Object".to_string()),
            bases: vec![
                "com.ruffle::RuffleBase".to_string(),
                "Object".to_string(),
            ],
            interfaces: vec!["com.ruffle::MyInterface".to_string()],
            traits: vec![
                DescribeTrait::Variable {
                    name: "baseMyVar".to_string(),
                    type_name: None,
                    is_const: false,
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    metadata: vec![],
                },
                DescribeTrait::Variable {
                    name: "myConst".to_string(),
                    type_name: None,
                    is_const: true,
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    metadata: vec![],
                },
                DescribeTrait::Variable {
                    name: "myVar".to_string(),
                    type_name: None,
                    is_const: false,
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    metadata: vec![],
                },
                DescribeTrait::Accessor {
                    name: "getterOnly".to_string(),
                    get: Some(Some("String".to_string())),
                    set: None,
                    declared_by: "com.ruffle::RuffleTest".to_string(),
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    get_metadata: vec![meta("MyCustomMeta", &[])],
                    set_metadata: vec![],
                    in_interface: false,
                },
                DescribeTrait::Accessor {
                    name: "setterOnly".to_string(),
                    get: None,
                    set: Some(Some("Boolean".to_string())),
                    declared_by: "com.ruffle::RuffleTest".to_string(),
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    get_metadata: vec![],
                    set_metadata: vec![],
                    in_interface: false,
                },
                DescribeTrait::Method {
                    name: "myMethod".to_string(),
                    return_type: None,
                    declared_by: "com.ruffle::RuffleTest".to_string(),
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    params: vec![
                        param(Some("String"), false),
                        param(Some("flash.utils::ByteArray"), false),
                    ],
                    metadata: vec![],
                    in_interface: false,
                },
                DescribeTrait::Method {
                    name: "interfaceMethod".to_string(),
                    return_type: None,
                    declared_by: "com.ruffle::RuffleTest".to_string(),
                    uri: None,
                    is_public: true,
                    api_version: 0,
                    params: vec![],
                    metadata: vec![],
                    in_interface: false,
                },
                DescribeTrait::Method {
                    name: "hasOwnProperty".to_string(),
                    return_type: Some("Boolean".to_string()),
                    declared_by: "Object".to_string(),
                    uri: Some("http://adobe.com/AS3/2006/builtin".to_string()),
                    is_public: true,
                    api_version: 0,
                    params: vec![param(None, true)],
                    metadata: vec![],
                    in_interface: false,
                },
            ],
            constructor: Some(vec![param(Some("String"), false), param(Some("Boolean"), false)]),
            i_class: None,
            superclass_method_uris: vec!["http://adobe.com/AS3/2006/builtin".to_string()],
            root_api_version: 10,
        }
    }

    #[test]
    fn json_no_flags_traits_null() {
        let json = describe_type_json(&ruffle_test(), 0).unwrap();
        assert!(json.contains("\"name\": \"com.ruffle::RuffleTest\""), "{json}");
        assert!(json.contains("\"isDynamic\": false"));
        assert!(json.contains("\"isFinal\": false"));
        assert!(json.contains("\"isStatic\": false"));
        assert!(json.contains("\"traits\": null"));
    }

    #[test]
    fn json_traits_only_all_sections_null() {
        let json = describe_type_json(&ruffle_test(), INCLUDE_TRAITS).unwrap();
        assert!(json.contains("\"bases\": null"));
        assert!(json.contains("\"interfaces\": null"));
        assert!(json.contains("\"variables\": null"));
        assert!(json.contains("\"accessors\": null"));
        assert!(json.contains("\"methods\": null"));
        assert!(json.contains("\"constructor\": null"));
        assert!(json.contains("\"metadata\": null"));
    }

    #[test]
    fn json_bases_and_interfaces() {
        let json = describe_type_json(&ruffle_test(), INCLUDE_TRAITS | INCLUDE_BASES).unwrap();
        assert!(json.contains("\"bases\": [\n      \"com.ruffle::RuffleBase\",\n      \"Object\"\n    ]"), "{json}");
        let json = describe_type_json(&ruffle_test(), INCLUDE_TRAITS | INCLUDE_INTERFACES).unwrap();
        assert!(json.contains("\"interfaces\": [\n      \"com.ruffle::MyInterface\"\n    ]"), "{json}");
    }

    #[test]
    fn json_variables_corpus_shape() {
        let json = describe_type_json(&ruffle_test(), INCLUDE_TRAITS | INCLUDE_VARIABLES).unwrap();
        assert!(json.contains("\"name\": \"baseMyVar\""));
        assert!(json.contains("\"access\": \"readwrite\""));
        assert!(json.contains("\"name\": \"myConst\""));
        assert!(json.contains("\"access\": \"readonly\""));
        assert!(json.contains("\"type\": \"*\""));
        assert!(json.contains("\"uri\": null"));
        assert!(json.contains("\"metadata\": null"));
    }

    #[test]
    fn json_methods_corpus_shape() {
        let json = describe_type_json(&ruffle_test(), INCLUDE_TRAITS | INCLUDE_METHODS).unwrap();
        assert!(json.contains("\"name\": \"myMethod\""));
        assert!(json.contains("\"declaredBy\": \"com.ruffle::RuffleTest\""));
        assert!(json.contains("\"returnType\": \"*\""));
        assert!(json.contains("\"type\": \"flash.utils::ByteArray\""));
        assert!(json.contains("\"optional\": false"));
        assert!(json.contains("\"name\": \"hasOwnProperty\""));
        assert!(json.contains("\"returnType\": \"Boolean\""));
        assert!(json.contains("\"uri\": \"http://adobe.com/AS3/2006/builtin\""));
        assert!(json.contains("\"optional\": true"));
    }

    #[test]
    fn json_accessors_and_metadata() {
        let json = describe_type_json(&ruffle_test(), INCLUDE_TRAITS | INCLUDE_ACCESSORS).unwrap();
        assert!(json.contains("\"name\": \"getterOnly\""));
        assert!(json.contains("\"access\": \"readonly\""));
        assert!(json.contains("\"type\": \"String\""));
        assert!(json.contains("\"access\": \"writeonly\""));
        assert!(json.contains("\"type\": \"Boolean\""));
        // Without INCLUDE_METADATA the getter metadata stays null.
        assert!(json.contains("\"metadata\": null"));

        let json = describe_type_json(
            &ruffle_test(),
            INCLUDE_TRAITS | INCLUDE_ACCESSORS | INCLUDE_METADATA,
        )
        .unwrap();
        assert!(json.contains("\"name\": \"MyCustomMeta\""));
        // Top-level metadata is a stubbed empty array.
        assert!(json.contains("\"metadata\": []"));
    }

    #[test]
    fn json_constructor() {
        let json =
            describe_type_json(&ruffle_test(), INCLUDE_TRAITS | INCLUDE_CONSTRUCTOR).unwrap();
        assert!(json.contains("\"constructor\": ["));
        assert!(json.contains("\"type\": \"String\""));
        assert!(json.contains("\"type\": \"Boolean\""));
    }

    #[test]
    fn json_use_itraits_without_i_class_is_none() {
        assert!(describe_type_json(&ruffle_test(), INCLUDE_TRAITS | USE_ITRAITS).is_none());
    }

    #[test]
    fn json_hide_object_and_nsuri_methods() {
        let flags = INCLUDE_TRAITS | INCLUDE_METHODS | HIDE_OBJECT;
        let json = describe_type_json(&ruffle_test(), flags).unwrap();
        assert!(!json.contains("hasOwnProperty"), "{json}");
        assert!(json.contains("myMethod"));

        let flags = INCLUDE_TRAITS | INCLUDE_METHODS | HIDE_NSURI_METHODS;
        let json = describe_type_json(&ruffle_test(), flags).unwrap();
        assert!(!json.contains("hasOwnProperty"), "{json}");
        assert!(json.contains("myMethod"));
    }

    #[test]
    fn json_private_and_future_api_traits_skipped() {
        let mut input = ruffle_test();
        input.traits.push(DescribeTrait::Variable {
            name: "secret".to_string(),
            type_name: None,
            is_const: false,
            uri: None,
            is_public: false,
            api_version: 0,
            metadata: vec![],
        });
        input.traits.push(DescribeTrait::Variable {
            name: "future".to_string(),
            type_name: None,
            is_const: false,
            uri: None,
            is_public: true,
            api_version: 99,
            metadata: vec![],
        });
        let json = describe_type_json(&input, INCLUDE_TRAITS | INCLUDE_VARIABLES).unwrap();
        assert!(!json.contains("secret"));
        assert!(!json.contains("future"));
        assert!(json.contains("myVar"));
    }

    #[test]
    fn xml_instance_form() {
        let xml = describe_type_xml(
            &ruffle_test(),
            INCLUDE_BASES | INCLUDE_INTERFACES | INCLUDE_VARIABLES | INCLUDE_ACCESSORS
                | INCLUDE_METHODS | INCLUDE_CONSTRUCTOR,
        );
        assert!(xml.starts_with(
            "<type name=\"com.ruffle::RuffleTest\" base=\"Object\" isDynamic=\"false\" isFinal=\"false\" isStatic=\"false\">"
        ), "{xml}");
        assert!(xml.contains("<extendsClass type=\"com.ruffle::RuffleBase\"/>"));
        assert!(xml.contains("<extendsClass type=\"Object\"/>"));
        assert!(xml.contains("<implementsInterface type=\"com.ruffle::MyInterface\"/>"));
        assert!(xml.contains("<variable name=\"myVar\" type=\"*\"/>"));
        assert!(xml.contains("<constant name=\"myConst\" type=\"*\"/>"));
        assert!(xml.contains(
            "<accessor name=\"getterOnly\" access=\"readonly\" type=\"String\" declaredBy=\"com.ruffle::RuffleTest\"/>"
        ));
        assert!(xml.contains(
            "<method name=\"myMethod\" declaredBy=\"com.ruffle::RuffleTest\" returnType=\"*\">"
        ));
        assert!(xml.contains("<parameter index=\"1\" type=\"String\" optional=\"false\"/>"));
        assert!(xml.contains("<parameter index=\"2\" type=\"flash.utils::ByteArray\" optional=\"false\"/>"));
        assert!(xml.contains("<constructor>"));
        assert!(xml.ends_with("</type>"));
    }

    #[test]
    fn xml_use_itraits_without_i_class_is_empty() {
        assert_eq!(describe_type_xml(&ruffle_test(), USE_ITRAITS), "");
    }
}
