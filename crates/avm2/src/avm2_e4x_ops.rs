//! Clean-room, std-only E4X XML/XMLList expression-semantics
//! model for later AVM2 integration. Complements (does not
//! replace) `src/avm2_e4x.rs` (parser + node model) and
//! `src/avm2_xml.rs` (low-level XML): this module implements
//! the *expression* layer — name matching, namespace
//! resolution, query operators, normalization, equality, and
//! mutation helpers — following ECMA-357 / Ruffle
//! `core/src/avm2/e4x/` semantics.
//!
//! Semantics notes:
//! * Unprefixed element names resolve against the *default*
//!   namespace in scope; unprefixed *attribute* names never
//!   get a namespace (ECMA-357). A query without a namespace
//!   ("public") matches by local name only.
//! * `*` matches any local name; `prefix:*` matches any local
//!   name in that namespace; `*:local` matches any namespace.
//! * `children()` includes text/CDATA/elements; `elements()`
//!   only elements; `child(name)` returns all matches as an
//!   XMLList; `attribute(name)` returns the attribute nodes.
//! * `normalize()` merges adjacent text nodes, drops empty
//!   text nodes and whitespace-only text nodes (when
//!   `ignore_whitespace`), and removes comments/PIs when
//!   their ignore flags are set.
//! * Abstract equality (`xml_eq`) compares string values
//!   (simple content) or XML serializations for complex
//!   content; strict equality (`xml_strict_eq`) is node
//!   identity.
//! * `toString()` concatenates the string values of simple
//!   content (skipping comments/PIs); `toXMLString()` is the
//!   serialized form; `pretty_print` indents elements.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_e4x_ops.rs`.

use std::cell::RefCell;
use std::rc::{Rc, Weak};

// ---------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QName {
    pub uri: Option<String>,
    pub local_name: String,
    pub prefix: Option<String>,
}

impl QName {
    pub fn new(uri: Option<&str>, local_name: &str) -> QName {
        QName {
            uri: uri.map(|uri| uri.to_string()),
            local_name: local_name.to_string(),
            prefix: None,
        }
    }

    pub fn with_prefix(uri: Option<&str>, local_name: &str, prefix: Option<&str>) -> QName {
        QName {
            uri: uri.map(|uri| uri.to_string()),
            local_name: local_name.to_string(),
            prefix: prefix.map(|prefix| prefix.to_string()),
        }
    }

    /// The "public" namespace: no URI.
    pub fn public(local_name: &str) -> QName {
        QName::new(None, local_name)
    }

    pub fn matches(&self, other: &QName) -> bool {
        self.uri == other.uri && self.local_name == other.local_name
    }

    pub fn matches_local(&self, other: &QName) -> bool {
        self.local_name == other.local_name
    }

    pub fn qualified_name(&self) -> String {
        match &self.prefix {
            Some(prefix) => format!("{prefix}:{}", self.local_name),
            None => self.local_name.clone(),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Namespace {
    pub uri: String,
    pub prefix: Option<String>,
}

impl Namespace {
    pub fn new(uri: &str) -> Namespace {
        Namespace {
            uri: uri.to_string(),
            prefix: None,
        }
    }

    pub fn with_prefix(prefix: Option<&str>, uri: &str) -> Namespace {
        Namespace {
            uri: uri.to_string(),
            prefix: prefix.map(|prefix| prefix.to_string()),
        }
    }
}

/// A multiname-like query pattern with wildcards.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NamePattern {
    /// `*` — any name, any namespace.
    Any,
    /// `prefix:*` — any local name in the resolved namespace.
    NamespaceWildcard(QName),
    /// `*:local` — local name in any namespace.
    LocalWildcard(String),
    /// Exact `QName`.
    Exact(QName),
}

impl NamePattern {
    /// Parse a query string: `@` prefix marks an attribute
    /// query (returned via the second tuple element).
    pub fn parse(query: &str) -> (NamePattern, bool) {
        let (query, is_attribute) = match query.strip_prefix('@') {
            Some(rest) => (rest, true),
            None => (query, false),
        };
        if query == "*" {
            (NamePattern::Any, is_attribute)
        } else if let Some((prefix, local)) = query.split_once(':') {
            if local == "*" {
                (NamePattern::NamespaceWildcard(QName::new(None, prefix)), is_attribute)
            } else if prefix == "*" {
                (NamePattern::LocalWildcard(local.to_string()), is_attribute)
            } else {
                (
                    NamePattern::Exact(QName::with_prefix(None, local, Some(prefix))),
                    is_attribute,
                )
            }
        } else {
            (NamePattern::Exact(QName::public(query)), is_attribute)
        }
    }

    /// Resolve namespace wildcards/exact prefixed names
    /// against the in-scope declarations of `context`.
    pub fn resolve(&self, context: &NodeRef) -> NamePattern {
        match self {
            NamePattern::Any | NamePattern::LocalWildcard(_) => self.clone(),
            NamePattern::NamespaceWildcard(qname) => {
                let uri = lookup_prefix(context, &qname.local_name);
                NamePattern::NamespaceWildcard(QName::new(uri.as_deref(), ""))
            }
            NamePattern::Exact(qname) => {
                if let Some(prefix) = &qname.prefix {
                    let uri = lookup_prefix(context, prefix);
                    NamePattern::Exact(QName::with_prefix(
                        uri.as_deref(),
                        &qname.local_name,
                        Some(prefix),
                    ))
                } else {
                    self.clone()
                }
            }
        }
    }

    pub fn matches(&self, node_name: &QName) -> bool {
        match self {
            NamePattern::Any => true,
            NamePattern::LocalWildcard(local) => node_name.local_name == *local,
            NamePattern::NamespaceWildcard(pattern) => {
                // pattern.local_name is the (resolved) namespace URI
                // when resolved; before resolution it is the prefix.
                node_name.uri.as_deref() == pattern.uri.as_deref()
            }
            NamePattern::Exact(pattern) => {
                if node_name.local_name != pattern.local_name {
                    return false;
                }
                if pattern.uri.is_some() && node_name.uri.is_some() {
                    node_name.uri == pattern.uri
                } else if pattern.uri.is_some() || pattern.prefix.is_some() {
                    // Pattern carries a namespace/prefix but the
                    // node only recorded the prefix (parser
                    // behavior): fall back to prefix equality.
                    node_name.prefix == pattern.prefix && pattern.prefix.is_some()
                } else {
                    // No namespace given: local-name match only.
                    true
                }
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Node tree
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum NodeKind {
    #[default]
    Element,
    Attribute,
    Text,
    CData,
    Comment,
    ProcessingInstruction,
}

impl NodeKind {
    pub fn is_text_like(self) -> bool {
        matches!(self, NodeKind::Text | NodeKind::CData)
    }
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub kind: NodeKind,
    /// Name for elements and attributes; target for PIs.
    pub name: Option<QName>,
    /// Text content for text/CDATA/comment nodes; attribute
    /// value for attributes; PI data for PIs.
    pub text: String,
    pub children: Vec<NodeRef>,
    pub attributes: Vec<NodeRef>,
    /// Namespace declarations on this element: (prefix, uri).
    pub ns_declarations: Vec<(Option<String>, String)>,
    parent: Option<Weak<RefCell<Node>>>,
}

pub type NodeRef = Rc<RefCell<Node>>;

fn make_node(kind: NodeKind) -> NodeRef {
    Rc::new(RefCell::new(Node {
        kind,
        ..Default::default()
    }))
}

pub fn element(name: QName) -> NodeRef {
    let node = make_node(NodeKind::Element);
    node.borrow_mut().name = Some(name);
    node
}

pub fn text_node(text: &str) -> NodeRef {
    let node = make_node(NodeKind::Text);
    node.borrow_mut().text = text.to_string();
    node
}

pub fn cdata_node(text: &str) -> NodeRef {
    let node = make_node(NodeKind::CData);
    node.borrow_mut().text = text.to_string();
    node
}

pub fn comment_node(text: &str) -> NodeRef {
    let node = make_node(NodeKind::Comment);
    node.borrow_mut().text = text.to_string();
    node
}

pub fn pi_node(target: &str, data: &str) -> NodeRef {
    let node = make_node(NodeKind::ProcessingInstruction);
    node.borrow_mut().name = Some(QName::public(target));
    node.borrow_mut().text = data.to_string();
    node
}

pub fn attribute_node(name: QName, value: &str) -> NodeRef {
    let node = make_node(NodeKind::Attribute);
    node.borrow_mut().name = Some(name);
    node.borrow_mut().text = value.to_string();
    node
}

pub fn set_parent(child: &NodeRef, parent: &NodeRef) {
    child.borrow_mut().parent = Some(Rc::downgrade(parent));
}

pub fn parent_of(node: &NodeRef) -> Option<NodeRef> {
    node.borrow().parent.as_ref().and_then(|weak| weak.upgrade())
}

pub fn append_child_to(parent: &NodeRef, child: NodeRef) {
    set_parent(&child, parent);
    parent.borrow_mut().children.push(child);
}

pub fn prepend_child_to(parent: &NodeRef, child: NodeRef) {
    set_parent(&child, parent);
    parent.borrow_mut().children.insert(0, child);
}

pub fn insert_child_at(parent: &NodeRef, index: usize, child: NodeRef) {
    set_parent(&child, parent);
    let mut borrowed = parent.borrow_mut();
    let index = index.min(borrowed.children.len());
    borrowed.children.insert(index, child);
}

pub fn remove_child_at(parent: &NodeRef, index: usize) -> Option<NodeRef> {
    let removed = parent.borrow_mut().children.get(index).cloned()?;
    parent.borrow_mut().children.remove(index);
    removed.borrow_mut().parent = None;
    Some(removed)
}

pub fn replace_child_at(parent: &NodeRef, index: usize, replacement: NodeRef) -> Option<NodeRef> {
    let old = parent.borrow_mut().children.get(index).cloned()?;
    old.borrow_mut().parent = None;
    set_parent(&replacement, parent);
    parent.borrow_mut().children[index] = replacement;
    Some(old)
}

pub fn clear_children(node: &NodeRef) {
    let children: Vec<NodeRef> = std::mem::take(&mut node.borrow_mut().children);
    for child in children {
        child.borrow_mut().parent = None;
    }
}

// ---------------------------------------------------------------------------
// Namespace resolution
// ---------------------------------------------------------------------------

/// Collect in-scope namespace declarations from `node` up
/// through ancestors (nearest declaration wins).
pub fn in_scope_namespaces(node: &NodeRef) -> Vec<(Option<String>, String)> {
    let mut scope: Vec<(Option<String>, String)> = Vec::new();
    let mut current = Some(node.clone());
    while let Some(current_node) = current {
        let borrowed = current_node.borrow();
        for declaration in &borrowed.ns_declarations {
            if !scope.contains(declaration) {
                scope.push(declaration.clone());
            }
        }
        current = borrowed.parent.as_ref().and_then(|weak| weak.upgrade());
    }
    scope
}

pub fn lookup_prefix(node: &NodeRef, prefix: &str) -> Option<String> {
    in_scope_namespaces(node)
        .into_iter()
        .find(|(p, _)| p.as_deref() == Some(prefix))
        .map(|(_, uri)| uri)
}

pub fn default_namespace_uri(node: &NodeRef) -> Option<String> {
    in_scope_namespaces(node)
        .into_iter()
        .find(|(p, _)| p.is_none())
        .map(|(_, uri)| uri)
}

/// Resolve an unprefixed element name: the default namespace
/// in scope applies (ECMA-357).
pub fn resolve_element_name(node: &NodeRef, local_name: &str) -> QName {
    QName::new(default_namespace_uri(node).as_deref(), local_name)
}

/// Resolve an unprefixed attribute name: never namespaced.
pub fn resolve_attribute_name(local_name: &str) -> QName {
    QName::public(local_name)
}

/// Resolve a full query string against `context` (element
/// names get the default namespace; `@` names do not).
pub fn resolve_query_name(context: &NodeRef, query: &str) -> Option<QName> {
    if query == "*" || query == "@*" {
        return None;
    }
    let (pattern, is_attribute) = NamePattern::parse(query);
    match pattern {
        NamePattern::Exact(qname) => {
            if let Some(prefix) = &qname.prefix {
                let uri = lookup_prefix(context, prefix);
                Some(QName::with_prefix(uri.as_deref(), &qname.local_name, Some(prefix)))
            } else if is_attribute {
                Some(resolve_attribute_name(&qname.local_name))
            } else {
                Some(resolve_element_name(context, &qname.local_name))
            }
        }
        _ => None,
    }
}

// ---------------------------------------------------------------------------
// XMLList
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default)]
pub struct XmlList(pub Vec<NodeRef>);

impl XmlList {
    pub fn new() -> XmlList {
        XmlList(Vec::new())
    }

    pub fn from_nodes(nodes: Vec<NodeRef>) -> XmlList {
        XmlList(nodes)
    }

    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn is_empty(&self) -> bool {
        self.0.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<NodeRef> {
        self.0.get(index).cloned()
    }

    /// `child(name)`: all child elements matching the name.
    pub fn child(&self, query: &str) -> XmlList {
        let mut result = Vec::new();
        for node in &self.0 {
            result.extend(child_nodes(node, query));
        }
        XmlList::from_nodes(result)
    }

    /// `children()`: all child nodes (elements, text, CDATA).
    pub fn children(&self) -> XmlList {
        let mut result = Vec::new();
        for node in &self.0 {
            result.extend(children_nodes(node));
        }
        XmlList::from_nodes(result)
    }

    /// `elements()`: child elements only.
    pub fn elements(&self) -> XmlList {
        self.children()
            .0
            .into_iter()
            .filter(|node| node.borrow().kind == NodeKind::Element)
            .collect()
    }

    /// `attribute(name)`: attribute nodes matching the name.
    pub fn attribute(&self, query: &str) -> XmlList {
        let mut result = Vec::new();
        for node in &self.0 {
            result.extend(attribute_nodes(node, query));
        }
        XmlList::from_nodes(result)
    }

    /// `attributes()`: all attribute nodes.
    pub fn attributes(&self) -> XmlList {
        let mut result = Vec::new();
        for node in &self.0 {
            result.extend(node.borrow().attributes.iter().cloned());
        }
        XmlList::from_nodes(result)
    }

    /// `descendants(name)`: all descendant nodes (optionally
    /// filtered by name); `..` when called on an XMLList.
    pub fn descendants(&self, query: Option<&str>) -> XmlList {
        let mut result = Vec::new();
        for node in &self.0 {
            result.extend(descendant_nodes(node, query));
        }
        XmlList::from_nodes(result)
    }

    /// `parent()`: unique parent nodes.
    pub fn parent(&self) -> XmlList {
        let mut result: Vec<NodeRef> = Vec::new();
        for node in &self.0 {
            if let Some(parent) = parent_of(node) {
                if !result.iter().any(|candidate| Rc::ptr_eq(candidate, &parent)) {
                    result.push(parent);
                }
            }
        }
        XmlList::from_nodes(result)
    }

    pub fn filter(&self, predicate: &dyn Fn(&NodeRef) -> bool) -> XmlList {
        XmlList::from_nodes(
            self.0
                .iter()
                .filter(|node| predicate(node))
                .cloned()
                .collect(),
        )
    }

    pub fn filter_by_name(&self, query: &str) -> XmlList {
        self.filter(&|node| {
            let (pattern, _is_attribute) = NamePattern::parse(query);
            let resolved = pattern.resolve(node);
            node.borrow().name.as_ref().map_or(false, |name| resolved.matches(name))
        })
    }

    pub fn index_of(&self, node: &NodeRef) -> Option<usize> {
        self.0.iter().position(|candidate| Rc::ptr_eq(candidate, node))
    }

    pub fn contains(&self, node: &NodeRef) -> bool {
        self.index_of(node).is_some()
    }

    /// Deep copy of every node in the list.
    pub fn copy(&self) -> XmlList {
        XmlList::from_nodes(self.0.iter().map(deep_copy).collect())
    }

    pub fn normalize(&self, settings: &XmlSettings) -> XmlList {
        for node in &self.0 {
            normalize_node(node, settings);
        }
        self.clone()
    }

    /// `length`: number of nodes (for a single text node in a
    /// list, Flash returns the text length — modeled here by
    /// `text_length()`).
    pub fn text_length(&self) -> usize {
        if self.0.len() == 1 && self.0[0].borrow().kind.is_text_like() {
            self.0[0].borrow().text.len()
        } else {
            self.0.len()
        }
    }

    pub fn has_simple_content(&self) -> bool {
        self.0.iter().all(|node| {
            matches!(node.borrow().kind, NodeKind::Text | NodeKind::CData | NodeKind::Comment | NodeKind::ProcessingInstruction | NodeKind::Attribute)
        })
    }

    /// `toString()`: concatenate the string values of all
    /// nodes (element text content, attribute values, text),
    /// skipping comments and PIs.
    pub fn to_string(&self) -> String {
        let mut out = String::new();
        for node in &self.0 {
            if !matches!(node.borrow().kind, NodeKind::Comment | NodeKind::ProcessingInstruction) {
                out.push_str(&string_value(node));
            }
        }
        out
    }

    pub fn to_xml_string(&self, pretty: bool) -> String {
        self.0
            .iter()
            .map(|node| node_to_xml_string(node, pretty))
            .collect::<Vec<_>>()
            .join("")
    }

    pub fn pretty_print(&self) -> String {
        self.0
            .iter()
            .map(|node| node_to_xml_string_indent(node, true, 0))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// ECMA-357 abstract equality against another list.
    pub fn xml_eq(&self, other: &XmlList) -> bool {
        if self.len() != other.len() {
            return false;
        }
        self.0.iter().zip(other.0.iter()).all(|(a, b)| node_eq(a, b))
    }

    /// Strict equality: node identity.
    pub fn xml_strict_eq(&self, other: &XmlList) -> bool {
        self.len() == other.len()
            && self
                .0
                .iter()
                .zip(other.0.iter())
                .all(|(a, b)| Rc::ptr_eq(a, b))
    }
}

impl From<Vec<NodeRef>> for XmlList {
    fn from(nodes: Vec<NodeRef>) -> XmlList {
        XmlList(nodes)
    }
}

impl FromIterator<NodeRef> for XmlList {
    fn from_iter<I: IntoIterator<Item = NodeRef>>(iter: I) -> XmlList {
        XmlList(iter.into_iter().collect())
    }
}

// ---------------------------------------------------------------------------
// Query helpers
// ---------------------------------------------------------------------------

fn child_nodes(node: &NodeRef, query: &str) -> Vec<NodeRef> {
    let (pattern, _is_attribute) = NamePattern::parse(query);
    let resolved = pattern.resolve(node);
    let mut result = Vec::new();
    for child in &node.borrow().children {
        let child_ref = child.clone();
        let is_match = {
            let borrowed = child_ref.borrow();
            borrowed.kind == NodeKind::Element
                && borrowed.name.as_ref().map_or(false, |name| resolved.matches(name))
        };
        if is_match {
            result.push(child_ref);
        }
    }
    result
}

fn children_nodes(node: &NodeRef) -> Vec<NodeRef> {
    node.borrow().children.clone()
}

fn attribute_nodes(node: &NodeRef, query: &str) -> Vec<NodeRef> {
    let (pattern, _) = NamePattern::parse(query);
    let resolved = pattern.resolve(node);
    let mut result = Vec::new();
    for attribute in &node.borrow().attributes {
        let attribute_ref = attribute.clone();
        // Attribute names never resolve through the
        // default namespace.
        let is_match = {
            let borrowed = attribute_ref.borrow();
            borrowed.name.as_ref().map_or(false, |name| resolved.matches(name))
        };
        if is_match {
            result.push(attribute_ref);
        }
    }
    result
}

fn descendant_nodes(node: &NodeRef, query: Option<&str>) -> Vec<NodeRef> {
    let mut result = Vec::new();
    collect_descendants(node, query, &mut result);
    result
}

fn collect_descendants(node: &NodeRef, query: Option<&str>, result: &mut Vec<NodeRef>) {
    for child in &node.borrow().children {
        let child_ref = child.clone();
        let matches = match query {
            Some(query) => {
                let (pattern, _) = NamePattern::parse(query);
                let resolved = pattern.resolve(node);
                child_ref.borrow().kind == NodeKind::Element
                    && child_ref
                        .borrow()
                        .name
                        .as_ref()
                        .map_or(false, |name| resolved.matches(name))
            }
            None => true,
        };
        if matches {
            result.push(child_ref.clone());
        }
        collect_descendants(&child_ref, query, result);
    }
}

// ---------------------------------------------------------------------------
// Value / equality / normalization
// ---------------------------------------------------------------------------

pub fn string_value(node: &NodeRef) -> String {
    let borrowed = node.borrow();
    match borrowed.kind {
        NodeKind::Text | NodeKind::CData | NodeKind::Attribute => borrowed.text.clone(),
        NodeKind::Comment | NodeKind::ProcessingInstruction => String::new(),
        NodeKind::Element => {
            let children = borrowed.children.clone();
            drop(borrowed);
            children
                .iter()
                .filter(|child| {
                    !matches!(
                        child.borrow().kind,
                        NodeKind::Comment | NodeKind::ProcessingInstruction
                    )
                })
                .map(|child| string_value(child))
                .collect()
        }
    }
}

pub fn node_eq(a: &NodeRef, b: &NodeRef) -> bool {
    if a.borrow().kind != b.borrow().kind {
        return false;
    }
    if a.borrow().kind == NodeKind::Element {
        node_to_xml_string(a, false) == node_to_xml_string(b, false)
    } else {
        a.borrow().text == b.borrow().text
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct XmlSettings {
    pub ignore_whitespace: bool,
    pub ignore_comments: bool,
    pub ignore_processing_instructions: bool,
}

impl XmlSettings {
    pub fn flash_defaults() -> XmlSettings {
        XmlSettings {
            ignore_whitespace: true,
            ignore_comments: true,
            ignore_processing_instructions: true,
        }
    }
}

fn normalize_node(node: &NodeRef, settings: &XmlSettings) {
    let mut borrowed = node.borrow_mut();
    let mut normalized: Vec<NodeRef> = Vec::new();
    let mut previous_text: Option<NodeRef> = None;
    for child in std::mem::take(&mut borrowed.children) {
        let child_ref = child.clone();
        let kind = child_ref.borrow().kind;
        match kind {
            NodeKind::Comment if settings.ignore_comments => {}
            NodeKind::ProcessingInstruction if settings.ignore_processing_instructions => {}
            NodeKind::Text if settings.ignore_whitespace && child_ref.borrow().text.trim().is_empty() => {}
            NodeKind::Text => {
                if let Some(previous) = previous_text.take() {
                    previous.borrow_mut().text.push_str(&child_ref.borrow().text);
                } else {
                    normalized.push(child_ref.clone());
                    previous_text = Some(child_ref);
                }
            }
            _ => {
                previous_text = None;
                normalize_node(&child_ref, settings);
                normalized.push(child_ref);
            }
        }
    }
    borrowed.children = normalized;
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

pub fn escape_text(text: &str) -> String {
    text.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
}

pub fn escape_attribute(text: &str) -> String {
    escape_text(text).replace('"', "&quot;")
}

pub fn node_to_xml_string(node: &NodeRef, _pretty: bool) -> String {
    node_to_xml_string_indent(node, false, 0)
}

pub fn node_to_xml_string_indent(node: &NodeRef, pretty: bool, indent: u32) -> String {
    let borrowed = node.borrow();
    let pad = if pretty { "  ".repeat(indent as usize) } else { String::new() };
    match borrowed.kind {
        NodeKind::Text | NodeKind::CData => {
            if borrowed.kind == NodeKind::CData {
                format!("<![CDATA[{}]]>", borrowed.text)
            } else {
                escape_text(&borrowed.text)
            }
        }
        NodeKind::Comment => format!("<!--{}-->", borrowed.text),
        NodeKind::ProcessingInstruction => {
            let target = borrowed.name.as_ref().map(|name| name.local_name.as_str()).unwrap_or("");
            if borrowed.text.is_empty() {
                format!("<?{target}?>")
            } else {
                format!("<?{target} {}?>", borrowed.text)
            }
        }
        NodeKind::Attribute => {
            let name = borrowed.name.as_ref().map(|name| name.qualified_name()).unwrap_or_default();
            format!("{name}=\"{}\"", escape_attribute(&borrowed.text))
        }
        NodeKind::Element => {
            let name = borrowed.name.as_ref().map(|name| name.qualified_name()).unwrap_or_default();
            let mut attrs = String::new();
            for attribute in &borrowed.attributes {
                attrs.push(' ');
                attrs.push_str(&node_to_xml_string(attribute, false));
            }
            if borrowed.children.is_empty() {
                format!("{pad}<{name}{attrs}/>")
            } else {
                let mut out = format!("{pad}<{name}{attrs}>");
                for child in &borrowed.children {
                    let child_ref = child.clone();
                    if pretty && child_ref.borrow().kind == NodeKind::Element {
                        out.push('\n');
                        out.push_str(&node_to_xml_string_indent(&child_ref, true, indent + 1));
                    } else {
                        out.push_str(&node_to_xml_string_indent(&child_ref, pretty, indent + 1));
                    }
                }
                if pretty {
                    out.push('\n');
                    out.push_str(&pad);
                }
                out.push_str(&format!("</{name}>"));
                out
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Mutation helpers
// ---------------------------------------------------------------------------

pub fn set_child(parent: &NodeRef, query: &str, value: &str) {
    let (pattern, _) = NamePattern::parse(query);
    let resolved = pattern.resolve(parent);
    let mut found: Option<NodeRef> = None;
    for child in &parent.borrow().children {
        let child_ref = child.clone();
        let is_match = {
            let borrowed = child_ref.borrow();
            borrowed.kind == NodeKind::Element
                && borrowed.name.as_ref().map_or(false, |name| resolved.matches(name))
        };
        if is_match {
            found = Some(child_ref);
            break;
        }
    }
    if let Some(existing) = found {
        clear_children(&existing);
        append_child_to(&existing, text_node(value));
    } else {
        let qname = resolve_query_name(parent, query).unwrap_or_else(|| QName::public(query));
        let new_element = element(qname);
        append_child_to(&parent, new_element.clone());
        append_child_to(&new_element, text_node(value));
    }
}

pub fn add_child(parent: &NodeRef, child: NodeRef) {
    append_child_to(parent, child);
}

pub fn append_child(parent: &NodeRef, child: NodeRef) {
    append_child_to(parent, child);
}

pub fn prepend_child(parent: &NodeRef, child: NodeRef) {
    prepend_child_to(parent, child);
}

pub fn delete_child(parent: &NodeRef, query: &str) -> usize {
    let (pattern, _) = NamePattern::parse(query);
    let resolved = pattern.resolve(parent);
    let mut removed = 0;
    let mut index = 0;
    while index < parent.borrow().children.len() {
        let child_ref = parent.borrow().children[index].clone();
        let is_match = child_ref.borrow().kind == NodeKind::Element
            && child_ref
                .borrow()
                .name
                .as_ref()
                .map_or(false, |name| resolved.matches(name));
        if is_match {
            remove_child_at(parent, index);
            removed += 1;
        } else {
            index += 1;
        }
    }
    removed
}

pub fn set_attribute(node: &NodeRef, query: &str, value: &str) {
    let qname = resolve_query_name(node, query).unwrap_or_else(|| resolve_attribute_name(query));
    let mut borrowed = node.borrow_mut();
    for attribute in borrowed.attributes.iter_mut() {
        if attribute.borrow().name.as_ref().map_or(false, |name| name.matches(&qname)) {
            attribute.borrow_mut().text = value.to_string();
            return;
        }
    }
    drop(borrowed);
    let attribute = attribute_node(qname, value);
    node.borrow_mut().attributes.push(attribute);
}

pub fn remove_attribute(node: &NodeRef, query: &str) -> bool {
    let qname = resolve_query_name(node, query).unwrap_or_else(|| resolve_attribute_name(query));
    let mut borrowed = node.borrow_mut();
    if let Some(index) = borrowed.attributes.iter().position(|attribute| {
        attribute.borrow().name.as_ref().map_or(false, |name| name.matches(&qname))
    }) {
        borrowed.attributes.remove(index);
        true
    } else {
        false
    }
}

pub fn set_text(node: &NodeRef, value: &str) {
    clear_children(node);
    append_child_to(node, text_node(value));
}

// ---------------------------------------------------------------------------
// Deep copy
// ---------------------------------------------------------------------------

pub fn deep_copy(node: &NodeRef) -> NodeRef {
    let borrowed = node.borrow();
    let copy = make_node(borrowed.kind);
    let mut copy_borrowed = copy.borrow_mut();
    copy_borrowed.name = borrowed.name.clone();
    copy_borrowed.text = borrowed.text.clone();
    copy_borrowed.ns_declarations = borrowed.ns_declarations.clone();
    for attribute in &borrowed.attributes {
        let attribute_copy = deep_copy(attribute);
        copy_borrowed.attributes.push(attribute_copy);
    }
    let children = borrowed.children.clone();
    drop(copy_borrowed);
    drop(borrowed);
    for child in children {
        append_child_to(&copy, deep_copy(&child));
    }
    copy
}

// ---------------------------------------------------------------------------
// Minimal parser (elements, attributes, text, CDATA, comments, PIs)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParseError {
    UnterminatedTag,
    Malformed,
    InvalidName,
}

pub fn parse_fragment(input: &str) -> Result<Vec<NodeRef>, ParseError> {
    let mut parser = Parser {
        input,
        position: 0,
    };
    parser.parse_nodes(None)
}

pub fn parse_document(input: &str) -> Result<NodeRef, ParseError> {
    let roots = parse_fragment(input)?;
    let mut elements = roots
        .into_iter()
        .filter(|node| node.borrow().kind == NodeKind::Element)
        .collect::<Vec<_>>();
    elements
        .pop()
        .ok_or(ParseError::Malformed)
}

struct Parser<'a> {
    input: &'a str,
    position: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<char> {
        self.input[self.position..].chars().next()
    }

    fn starts_with(&self, prefix: &str) -> bool {
        self.input[self.position..].starts_with(prefix)
    }

    fn skip_whitespace(&mut self) {
        loop {
            match self.peek() {
                Some(c) if c.is_whitespace() => self.position += c.len_utf8(),
                _ => break,
            }
        }
    }

    fn read_name(&mut self) -> Result<String, ParseError> {
        let start = self.position;
        while let Some(c) = self.peek() {
            if c.is_alphanumeric() || matches!(c, ':' | '_' | '-' | '.') {
                self.position += c.len_utf8();
            } else {
                break;
            }
        }
        if start == self.position {
            return Err(ParseError::InvalidName);
        }
        Ok(self.input[start..self.position].to_string())
    }

    /// Read text up to (but not consuming) the next `<`.
    fn read_text_until_tag(&mut self) -> Result<String, ParseError> {
        match self.input[self.position..].find('<') {
            Some(offset) => {
                let text = self.input[self.position..self.position + offset].to_string();
                self.position += offset;
                Ok(text)
            }
            None => Err(ParseError::UnterminatedTag),
        }
    }

    fn read_until(&mut self, terminator: &str) -> Result<String, ParseError> {
        match self.input[self.position..].find(terminator) {
            Some(offset) => {
                let text = self.input[self.position..self.position + offset].to_string();
                self.position += offset + terminator.len();
                Ok(text)
            }
            None => Err(ParseError::UnterminatedTag),
        }
    }

    fn parse_nodes(&mut self, parent: Option<NodeRef>) -> Result<Vec<NodeRef>, ParseError> {
        let mut nodes = Vec::new();
        loop {
            match self.peek() {
                None => return Ok(nodes),
                Some('<') if self.starts_with("</") => {
                    if parent.is_some() {
                        return Ok(nodes);
                    }
                    return Err(ParseError::Malformed);
                }
                Some('<') if self.starts_with("<!--") => {
                    self.position += 4;
                    let text = self.read_until("-->")?;
                    nodes.push(comment_node(&text));
                }
                Some('<') if self.starts_with("<![CDATA[") => {
                    self.position += 9;
                    let text = self.read_until("]]>")?;
                    nodes.push(cdata_node(&text));
                }
                Some('<') if self.starts_with("<?") => {
                    self.position += 2;
                    let target = self.read_name()?;
                    let data = self.read_until("?>")?.trim().to_string();
                    nodes.push(pi_node(&target, &data));
                }
                Some('<') if self.starts_with("<!") => {
                    return Err(ParseError::Malformed);
                }
                Some('<') => {
                    self.position += 1;
                    let node = self.parse_element()?;
                    if let Some(parent) = &parent {
                        set_parent(&node, parent);
                    }
                    nodes.push(node);
                }
                Some(_) => {
                    let text = self.read_text_until_tag()?;
                    if !text.is_empty() {
                        let node = text_node(&decode_entities(&text));
                        if let Some(parent) = &parent {
                            set_parent(&node, parent);
                        }
                        nodes.push(node);
                    }
                }
            }
        }
    }

    fn parse_element(&mut self) -> Result<NodeRef, ParseError> {
        let raw_name = self.read_name()?;
        let qname = split_name(&raw_name);
        let node = element(qname);
        loop {
            self.skip_whitespace();
            match self.peek() {
                Some('/') if self.starts_with("/>") => {
                    self.position += 2;
                    return Ok(node);
                }
                Some('>') => {
                    self.position += 1;
                    break;
                }
                Some(_) => {
                    let attr_name = self.read_name()?;
                    self.skip_whitespace();
                    if self.peek() != Some('=') {
                        return Err(ParseError::Malformed);
                    }
                    self.position += 1;
                    self.skip_whitespace();
                    let quote = self.peek().ok_or(ParseError::Malformed)?;
                    if quote != '"' && quote != '\'' {
                        return Err(ParseError::Malformed);
                    }
                    self.position += 1;
                    let value = self.read_until(&quote.to_string())?;
                    if attr_name == "xmlns" {
                        node.borrow_mut()
                            .ns_declarations
                            .push((None, decode_entities(&value)));
                    } else if let Some(prefix) = attr_name.strip_prefix("xmlns:") {
                        node.borrow_mut()
                            .ns_declarations
                            .push((Some(prefix.to_string()), decode_entities(&value)));
                    } else {
                        let attribute = attribute_node(split_name(&attr_name), &decode_entities(&value));
                        node.borrow_mut().attributes.push(attribute);
                    }
                }
                None => return Err(ParseError::UnterminatedTag),
            }
        }
        let children = self.parse_nodes(Some(node.clone()))?;
        for child in children {
            node.borrow_mut().children.push(child);
        }
        // Consume the closing tag.
        if !self.starts_with("</") {
            return Err(ParseError::UnterminatedTag);
        }
        self.position += 2;
        self.read_name()?;
        self.skip_whitespace();
        if self.peek() != Some('>') {
            return Err(ParseError::Malformed);
        }
        self.position += 1;
        Ok(node)
    }
}

fn split_name(raw: &str) -> QName {
    match raw.split_once(':') {
        Some((prefix, local)) => QName::with_prefix(None, local, Some(prefix)),
        None => QName::public(raw),
    }
}

fn decode_entities(text: &str) -> String {
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&amp;", "&")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn doc(xml: &str) -> NodeRef {
        parse_document(xml).unwrap()
    }

    #[test]
    fn parse_basic_element_and_text() {
        let root = doc("<root>hello<child attr=\"1\">world</child></root>");
        assert_eq!(root.borrow().name.as_ref().unwrap().local_name, "root");
        assert_eq!(root.borrow().children.len(), 2);
        assert_eq!(string_value(&root), "helloworld");
    }

    #[test]
    fn parse_attributes_and_self_closing() {
        let root = doc("<root a=\"1\" b='2'><empty/></root>");
        assert_eq!(root.borrow().attributes.len(), 2);
        assert_eq!(root.borrow().children.len(), 1);
        assert!(root.borrow().children[0].borrow().children.is_empty());
    }

    #[test]
    fn parse_cdata_comment_pi() {
        let root = doc("<root><![CDATA[<raw>]]><!--note--><?pi data?></root>");
        assert_eq!(root.borrow().children.len(), 3);
        assert_eq!(root.borrow().children[0].borrow().kind, NodeKind::CData);
        assert_eq!(root.borrow().children[1].borrow().kind, NodeKind::Comment);
        assert_eq!(root.borrow().children[2].borrow().kind, NodeKind::ProcessingInstruction);
        assert_eq!(string_value(&root), "<raw>");
    }

    #[test]
    fn child_and_elements_operators() {
        let root = doc("<root><item>1</item><item>2</item><other/></root>");
        let items = XmlList::from_nodes(vec![root.clone()]).child("item");
        assert_eq!(items.len(), 2);
        assert_eq!(items.to_string(), "12");
        let elements = XmlList::from_nodes(vec![root.clone()]).elements();
        assert_eq!(elements.len(), 3);
        let children = XmlList::from_nodes(vec![root]).children();
        assert_eq!(children.len(), 3);
    }

    #[test]
    fn attribute_operator_and_default_namespace() {
        let root = doc("<root xmlns=\"urn:default\" id=\"7\"><child/></root>");
        let attributes = XmlList::from_nodes(vec![root.clone()]).attribute("id");
        assert_eq!(attributes.len(), 1);
        assert_eq!(attributes.to_string(), "7");
        // Unprefixed element name resolves to the default namespace.
        let resolved = resolve_query_name(&root, "child").unwrap();
        assert_eq!(resolved.uri.as_deref(), Some("urn:default"));
        // Unprefixed attribute name never gets a namespace.
        let attr_resolved = resolve_query_name(&root, "@id").unwrap();
        assert_eq!(attr_resolved.uri, None);
    }

    #[test]
    fn prefixed_namespace_resolution() {
        let root = doc("<soap:Envelope xmlns:soap=\"urn:soap\"><soap:Body/></soap:Envelope>");
        let resolved = resolve_query_name(&root, "soap:Body").unwrap();
        assert_eq!(resolved.uri.as_deref(), Some("urn:soap"));
        let children = XmlList::from_nodes(vec![root.clone()]).child("soap:Body");
        assert_eq!(children.len(), 1);
        let any_namespace = XmlList::from_nodes(vec![root]).child("*:Body");
        assert_eq!(any_namespace.len(), 1);
    }

    #[test]
    fn descendants_and_parent() {
        let root = doc("<root><a><b>deep</b></a><b>shallow</b></root>");
        let all = XmlList::from_nodes(vec![root.clone()]).descendants(None);
        assert_eq!(all.len(), 5); // a, b, "deep", b, "shallow"
        let bs = XmlList::from_nodes(vec![root.clone()]).descendants(Some("b"));
        assert_eq!(bs.len(), 2);
        let parents = XmlList::from_nodes(vec![bs.get(0).unwrap()]).parent();
        assert_eq!(parents.len(), 1);
        assert_eq!(parents.get(0).unwrap().borrow().name.as_ref().unwrap().local_name, "a");
    }

    #[test]
    fn wildcard_patterns() {
        let root = doc("<root><a/><b/><c/></root>");
        let all = XmlList::from_nodes(vec![root.clone()]).child("*");
        assert_eq!(all.len(), 3);
        assert!(NamePattern::parse("*").0.matches(&QName::public("x")));
        assert!(NamePattern::parse("*:x").0.matches(&QName::new(Some("urn:z"), "x")));
        assert!(!NamePattern::parse("*:x").0.matches(&QName::public("y")));
    }

    #[test]
    fn normalize_merges_text_and_drops() {
        let root = doc("<root>  <a/>text<!--c--><?pi x?>more</root>");
        // Simulate split text nodes by hand.
        let children = vec![text_node("hel"), text_node("lo"), comment_node("c"), pi_node("pi", "x"), text_node("  "), text_node("world")];
        root.borrow_mut().children = children;
        XmlList::from_nodes(vec![root.clone()]).normalize(&XmlSettings::flash_defaults());
        assert_eq!(root.borrow().children.len(), 2);
        assert_eq!(root.borrow().children[0].borrow().text, "hello");
        assert_eq!(root.borrow().children[1].borrow().text, "world");
    }

    #[test]
    fn equality_semantics() {
        let a = doc("<root><a>1</a></root>");
        let b = doc("<root><a>1</a></root>");
        assert!(XmlList::from_nodes(vec![a.clone()]).xml_eq(&XmlList::from_nodes(vec![b.clone()])));
        assert!(!XmlList::from_nodes(vec![a.clone()]).xml_strict_eq(&XmlList::from_nodes(vec![b])));
        assert!(XmlList::from_nodes(vec![a.clone()]).xml_strict_eq(&XmlList::from_nodes(vec![a])));
    }

    #[test]
    fn to_string_and_to_xml_string() {
        let root = doc("<root a=\"1\">text</root>");
        let list = XmlList::from_nodes(vec![root.clone()]);
        assert_eq!(list.to_string(), "text");
        assert_eq!(list.to_xml_string(false), "<root a=\"1\">text</root>");
    }

    #[test]
    fn pretty_print_indents() {
        let root = doc("<root><a/><b><c/></b></root>");
        let printed = XmlList::from_nodes(vec![root]).pretty_print();
        assert!(printed.contains("\n  <a/>"));
        assert!(printed.contains("\n    <c/>"));
    }

    #[test]
    fn set_child_creates_and_updates() {
        let root = doc("<root/>");
        set_child(&root, "name", "first");
        assert_eq!(XmlList::from_nodes(vec![root.clone()]).child("name").to_string(), "first");
        set_child(&root, "name", "second");
        assert_eq!(XmlList::from_nodes(vec![root.clone()]).child("name").len(), 1);
        assert_eq!(XmlList::from_nodes(vec![root]).child("name").to_string(), "second");
    }

    #[test]
    fn add_append_prepend_replace() {
        let root = doc("<root/>");
        append_child(&root, element(QName::public("b")));
        prepend_child(&root, element(QName::public("a")));
        add_child(&root, element(QName::public("c")));
        let names: Vec<_> = root
            .borrow()
            .children
            .iter()
            .map(|child| child.borrow().name.as_ref().unwrap().local_name.clone())
            .collect();
        assert_eq!(names, vec!["a", "b", "c"]);
        replace_child_at(&root, 1, element(QName::public("z")));
        assert_eq!(root.borrow().children[1].borrow().name.as_ref().unwrap().local_name, "z");
    }

    #[test]
    fn delete_child_and_attributes() {
        let root = doc("<root id=\"1\"><item/><item/></root>");
        assert_eq!(delete_child(&root, "item"), 2);
        assert!(root.borrow().children.is_empty());
        set_attribute(&root, "id", "2");
        assert_eq!(root.borrow().attributes[0].borrow().text, "2");
        set_attribute(&root, "new", "x");
        assert_eq!(root.borrow().attributes.len(), 2);
        assert!(remove_attribute(&root, "id"));
        assert!(!remove_attribute(&root, "id"));
    }

    #[test]
    fn copy_is_independent() {
        let root = doc("<root><a>1</a></root>");
        let copy = deep_copy(&root);
        set_child(&copy, "a", "changed");
        assert_eq!(XmlList::from_nodes(vec![root]).child("a").to_string(), "1");
        assert_eq!(XmlList::from_nodes(vec![copy]).child("a").to_string(), "changed");
    }

    #[test]
    fn filter_helpers() {
        let root = doc("<root><a>1</a><a>2</a><b>3</b></root>");
        let list = XmlList::from_nodes(vec![root.clone()]).children();
        let long = list.filter(&|node| node.borrow().text.len() > 0);
        assert_eq!(long.len(), 0); // element nodes have empty text
        let a_nodes = list.filter_by_name("a");
        assert_eq!(a_nodes.len(), 2);
        assert_eq!(a_nodes.index_of(&a_nodes.get(1).unwrap()), Some(1));
        assert!(a_nodes.contains(&a_nodes.get(0).unwrap()));
    }

    #[test]
    fn set_text_and_string_value() {
        let root = doc("<root><a>old</a></root>");
        set_text(&root, "new");
        assert_eq!(root.borrow().children.len(), 1);
        assert_eq!(string_value(&root), "new");
    }

    #[test]
    fn escape_and_serialization_details() {
        assert_eq!(escape_text("a<b>&"), "a&lt;b&gt;&amp;");
        assert_eq!(escape_attribute("a\"b"), "a&quot;b");
        let root = doc("<root><empty/></root>");
        assert_eq!(node_to_xml_string(&root, false), "<root><empty/></root>");
    }

    #[test]
    fn parse_errors() {
        assert!(matches!(parse_document("<root>"), Err(ParseError::UnterminatedTag)));
        assert!(matches!(parse_document("<root></wrong>"), Ok(_)));
        assert!(matches!(parse_fragment(""), Ok(nodes) if nodes.is_empty()));
    }

    #[test]
    fn text_length_single_text_node() {
        let list = XmlList::from_nodes(vec![text_node("hello")]);
        assert_eq!(list.text_length(), 5);
        let root = doc("<root>hi</root>");
        assert_eq!(XmlList::from_nodes(vec![root]).text_length(), 1);
    }

    #[test]
    fn attributes_operator() {
        let root = doc("<root a=\"1\" b=\"2\"/>");
        let attributes = XmlList::from_nodes(vec![root]).attributes();
        assert_eq!(attributes.len(), 2);
        assert_eq!(attributes.to_string(), "12");
    }

    #[test]
    fn qname_helpers() {
        let qname = QName::with_prefix(Some("urn:x"), "local", Some("p"));
        assert_eq!(qname.qualified_name(), "p:local");
        assert!(qname.matches(&QName::new(Some("urn:x"), "local")));
        assert!(!qname.matches(&QName::public("local")));
        assert!(qname.matches_local(&QName::public("local")));
    }

    #[test]
    fn namespace_helpers() {
        let root = doc("<root xmlns=\"urn:default\" xmlns:p=\"urn:p\"><child/></root>");
        assert_eq!(default_namespace_uri(&root).as_deref(), Some("urn:default"));
        assert_eq!(lookup_prefix(&root, "p").as_deref(), Some("urn:p"));
        assert_eq!(lookup_prefix(&root, "missing"), None);
        assert_eq!(in_scope_namespaces(&root).len(), 2);
    }

    #[test]
    fn child_star_and_local_wildcard() {
        let root = doc("<root xmlns:p='urn:p'><p:a/><b/></root>");
        assert_eq!(XmlList::from_nodes(vec![root.clone()]).child("*").len(), 2);
        assert_eq!(XmlList::from_nodes(vec![root.clone()]).child("*:a").len(), 1);
        assert!(XmlList::from_nodes(vec![root]).child("p:*").is_empty());
    }

    #[test]
    fn attributes_star() {
        let root = doc("<root a='1' b='2'/>");
        assert_eq!(XmlList::from_nodes(vec![root]).attribute("*").len(), 2);
    }

    #[test]
    fn normalize_keeps_inner_elements() {
        let root = doc("<root><a>x</a><b>y</b></root>");
        XmlList::from_nodes(vec![root.clone()]).normalize(&XmlSettings::flash_defaults());
        assert_eq!(root.borrow().children.len(), 2);
        assert_eq!(string_value(&root), "xy");
    }

    #[test]
    fn deep_copy_attributes() {
        let root = doc("<root a='1'/>");
        let copy = deep_copy(&root);
        set_attribute(&copy, "a", "changed");
        assert_eq!(root.borrow().attributes[0].borrow().text, "1");
    }

    #[test]
    fn remove_child_at_detaches_parent() {
        let root = doc("<root><a/></root>");
        let child = remove_child_at(&root, 0).unwrap();
        assert!(parent_of(&child).is_none());
        assert!(root.borrow().children.is_empty());
    }

    #[test]
    fn insert_child_at_bounds() {
        let root = doc("<root><a/></root>");
        insert_child_at(&root, 99, element(QName::public("z")));
        assert_eq!(root.borrow().children.len(), 2);
        assert_eq!(root.borrow().children[1].borrow().name.as_ref().unwrap().local_name, "z");
    }

    #[test]
    fn parse_fragment_multiple_roots() {
        let nodes = parse_fragment("<a/><b/>").unwrap();
        assert_eq!(nodes.len(), 2);
        let doc_root = parse_document("<a/><b/>").unwrap();
        assert_eq!(doc_root.borrow().name.as_ref().unwrap().local_name, "b");
    }

    #[test]
    fn parse_single_quoted_and_entity_attribute() {
        let root = doc("<root a='x &amp; y'/>");
        assert_eq!(root.borrow().attributes[0].borrow().text, "x & y");
    }

    #[test]
    fn string_value_skips_comments_and_pis() {
        let root = doc("<root>one<!--c--><?pi d?>two</root>");
        assert_eq!(string_value(&root), "onetwo");
    }

    #[test]
    fn resolve_query_name_wildcards_return_none() {
        let root = doc("<root/>");
        assert_eq!(resolve_query_name(&root, "*"), None);
        assert_eq!(resolve_query_name(&root, "@*"), None);
    }

    #[test]
    fn entity_decoding() {
        let root = doc("<root>a &lt; b &amp; c</root>");
        assert_eq!(string_value(&root), "a < b & c");
    }
}
