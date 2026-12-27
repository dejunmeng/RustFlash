use std::fmt;

// ---------------------------------------------------------------------------
// Names
// ---------------------------------------------------------------------------

/// A qualified name: namespace URI + prefix + local name.
///
/// Empty `namespace` means "no namespace" (unqualified); empty `prefix`
/// means the name was written without a prefix.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct QName {
    pub namespace: String,
    pub prefix: String,
    pub local: String,
}

impl QName {
    /// An unqualified name with no namespace.
    pub fn unqualified(local: &str) -> QName {
        QName { namespace: String::new(), prefix: String::new(), local: local.to_string() }
    }

    /// Parses `"local"` or `"prefix:local"` into a `QName` (namespace left
    /// empty; the parser fills it in from scope). Rejects empty names,
    /// leading `:`, empty local parts and illegal name characters.
    pub fn parse(s: &str) -> Result<QName, XmlError> {
        if s.is_empty() || s.starts_with(':') {
            return Err(XmlError::InvalidName(s.to_string()));
        }
        let (prefix, local) = match s.split_once(':') {
            Some((p, l)) => (p.to_string(), l.to_string()),
            None => (String::new(), s.to_string()),
        };
        if local.is_empty() {
            return Err(XmlError::InvalidName(s.to_string()));
        }
        for (i, c) in s.chars().enumerate() {
            let ok = if i == 0 {
                c.is_alphabetic() || c == '_' || c == ':'
            } else {
                c.is_alphanumeric() || c == '_' || c == '-' || c == '.' || c == ':'
            };
            if !ok {
                return Err(XmlError::InvalidName(s.to_string()));
            }
        }
        Ok(QName { namespace: String::new(), prefix, local })
    }

    /// `"prefix:local"` or `"local"` as written in markup.
    pub fn display_name(&self) -> String {
        if self.prefix.is_empty() {
            self.local.clone()
        } else {
            format!("{}:{}", self.prefix, self.local)
        }
    }
}

/// A namespace declaration (`xmlns` or `xmlns:prefix`).
///
/// `prefix == ""` is the default namespace declaration (`xmlns="..."`).
#[derive(Debug, Clone, PartialEq, Eq, Hash, Default)]
pub struct XmlNamespace {
    pub prefix: String,
    pub uri: String,
}

impl XmlNamespace {
    pub fn new(prefix: &str, uri: &str) -> XmlNamespace {
        XmlNamespace { prefix: prefix.to_string(), uri: uri.to_string() }
    }
}

/// Element-name filter used by `children`/`elements`/`descendants`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum NameFilter {
    /// `"*"` — matches every element.
    Any,
    /// `"local"` — matches the local name in any namespace.
    Local(String),
    /// `"prefix:local"` — matches prefix and local name.
    Prefixed(String, String),
}

impl NameFilter {
    pub fn parse(s: &str) -> NameFilter {
        if s == "*" {
            NameFilter::Any
        } else if let Some((p, l)) = s.split_once(':') {
            NameFilter::Prefixed(p.to_string(), l.to_string())
        } else {
            NameFilter::Local(s.to_string())
        }
    }

    pub fn matches(&self, q: &QName) -> bool {
        match self {
            NameFilter::Any => true,
            NameFilter::Local(l) => q.local == *l,
            NameFilter::Prefixed(p, l) => q.prefix == *p && q.local == *l,
        }
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// Well-formedness / construction errors.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum XmlError {
    /// Input ended inside a tag, comment, CDATA section or PI.
    UnexpectedEnd,
    /// An end tag did not match the open element.
    MismatchedEndTag { expected: String, found: String },
    /// An end tag appeared with no open element (at the top level).
    UnmatchedEndTag,
    /// A name prefix was used without a declaration in scope.
    UnknownNamespace(String),
    /// The same attribute (resolved QName) appeared twice on one element.
    DuplicateAttribute(String),
    /// An element or attribute name is malformed.
    InvalidName(String),
    /// The XML constructor received more than one element, or content that
    /// cannot coexist with the root element (Flash error 1088).
    MultipleRootElements,
    /// Anything else malformed (unquoted attribute value, stray markup...).
    InvalidMarkup(String),
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            XmlError::UnexpectedEnd => write!(f, "unexpected end of input"),
            XmlError::MismatchedEndTag { expected, found } => {
                write!(f, "expected </{}>, found </{}>", expected, found)
            }
            XmlError::UnmatchedEndTag => write!(f, "end tag without a matching start tag"),
            XmlError::UnknownNamespace(p) => write!(f, "unknown namespace prefix: {}", p),
            XmlError::DuplicateAttribute(n) => write!(f, "duplicate attribute: {}", n),
            XmlError::InvalidName(n) => write!(f, "invalid name: {}", n),
            XmlError::MultipleRootElements => {
                write!(f, "the markup in the document following the root element must be well-formed")
            }
            XmlError::InvalidMarkup(m) => write!(f, "invalid markup: {}", m),
        }
    }
}

impl std::error::Error for XmlError {}

// ---------------------------------------------------------------------------
// Parse options
// ---------------------------------------------------------------------------

/// Parser flags, mirroring `new XML(value, ignoreComments,
/// ignoreProcessingInstructions, ignoreWhitespace)`. The default keeps
/// everything, like Flash.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct XmlParseOptions {
    pub ignore_comments: bool,
    pub ignore_processing_instructions: bool,
    pub ignore_whitespace: bool,
}

// ---------------------------------------------------------------------------
// Tree model
// ---------------------------------------------------------------------------

/// One node of an XML document.
#[derive(Debug, Clone, PartialEq)]
pub struct XmlNode {
    pub kind: XmlKind,
}

#[derive(Debug, Clone, PartialEq)]
pub enum XmlKind {
    Text(String),
    CData(String),
    Comment(String),
    Pi { target: String, content: String },
    /// An attribute: qualified name + decoded value. Attributes live in the
    /// parent element's `attributes` list and are never in `children`.
    Attribute(QName, String),
    Element(XmlElement),
}

/// Element data: name, namespace declarations, attributes and children.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct XmlElement {
    pub qname: QName,
    /// Declarations written on this element, in source order.
    pub namespaces: Vec<XmlNamespace>,
    /// Cumulative in-scope declarations: own declarations first, then
    /// ancestors nearest-first, deduplicated by prefix. Captured at parse
    /// time (and updated by `add_namespace`).
    pub in_scope: Vec<XmlNamespace>,
    /// Attribute nodes (`XmlKind::Attribute`), in source order.
    pub attributes: Vec<XmlNode>,
    /// Child nodes: elements, text, CDATA, comments and PIs.
    pub children: Vec<XmlNode>,
}

impl XmlNode {
    // -- constructors ------------------------------------------------------

    pub fn element(name: &str) -> Result<XmlNode, XmlError> {
        Ok(XmlNode { kind: XmlKind::Element(XmlElement {
            qname: QName::parse(name)?,
            ..Default::default()
        }) })
    }

    pub fn text_node(s: &str) -> XmlNode {
        XmlNode { kind: XmlKind::Text(s.to_string()) }
    }

    pub fn cdata(s: &str) -> XmlNode {
        XmlNode { kind: XmlKind::CData(s.to_string()) }
    }

    pub fn comment(s: &str) -> XmlNode {
        XmlNode { kind: XmlKind::Comment(s.to_string()) }
    }

    pub fn pi(target: &str, content: &str) -> XmlNode {
        XmlNode {
            kind: XmlKind::Pi { target: target.to_string(), content: content.to_string() },
        }
    }

    pub fn attribute_node(name: &str, value: &str) -> Result<XmlNode, XmlError> {
        Ok(XmlNode { kind: XmlKind::Attribute(QName::parse(name)?, value.to_string()) })
    }

    // -- accessors ----------------------------------------------------------

    pub fn qname(&self) -> Option<&QName> {
        match &self.kind {
            XmlKind::Element(e) => Some(&e.qname),
            XmlKind::Attribute(q, _) => Some(q),
            _ => None,
        }
    }

    pub fn local_name(&self) -> Option<&str> {
        self.qname().map(|q| q.local.as_str())
    }

    /// E4X `nodeKind()`: `"element"`, `"attribute"`, `"text"` (CDATA
    /// included), `"comment"` or `"processing-instruction"`.
    pub fn node_kind(&self) -> &'static str {
        match &self.kind {
            XmlKind::Text(_) | XmlKind::CData(_) => "text",
            XmlKind::Comment(_) => "comment",
            XmlKind::Pi { .. } => "processing-instruction",
            XmlKind::Attribute(_, _) => "attribute",
            XmlKind::Element(_) => "element",
        }
    }

    /// E4X `hasSimpleContent()`.
    pub fn has_simple_content(&self) -> bool {
        match &self.kind {
            XmlKind::Element(e) => e.children.iter().all(|c| !c.is_element()),
            XmlKind::Text(_) | XmlKind::CData(_) | XmlKind::Attribute(_, _) => true,
            XmlKind::Comment(_) | XmlKind::Pi { .. } => false,
        }
    }

    /// E4X `hasComplexContent()`.
    pub fn has_complex_content(&self) -> bool {
        match &self.kind {
            XmlKind::Element(e) => e.children.iter().any(|c| c.is_element()),
            _ => false,
        }
    }

    pub fn is_element(&self) -> bool {
        matches!(self.kind, XmlKind::Element(_))
    }

    pub fn is_text(&self) -> bool {
        matches!(self.kind, XmlKind::Text(_) | XmlKind::CData(_))
    }

    /// XML nodes are singletons; this always returns 1 (E4X parity).
    pub fn length(&self) -> usize {
        1
    }

    pub fn element_data(&self) -> Option<&XmlElement> {
        match &self.kind {
            XmlKind::Element(e) => Some(e),
            _ => None,
        }
    }

    pub fn element_data_mut(&mut self) -> Option<&mut XmlElement> {
        match &mut self.kind {
            XmlKind::Element(e) => Some(e),
            _ => None,
        }
    }

    // -- queries -------------------------------------------------------------

    /// Direct child *elements* (E4X `children()`).
    pub fn children(&self) -> XmlList {
        XmlList::new(
            self.element_data()
                .map(|e| e.children.iter().filter(|c| c.is_element()).cloned().collect())
                .unwrap_or_default(),
        )
    }

    /// Direct child elements matching `name` (E4X `elements(name)`).
    pub fn elements(&self, name: &str) -> XmlList {
        let filter = NameFilter::parse(name);
        XmlList::new(
            self.element_data()
                .map(|e| {
                    e.children
                        .iter()
                        .filter(|c| c.is_element())
                        .filter(|c| {
                            c.qname().map_or(false, |q| filter.matches(q))
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default(),
        )
    }

    /// All descendant elements matching `name`, in document order,
    /// excluding the node itself (E4X `descendants(name)`).
    pub fn descendants(&self, name: &str) -> XmlList {
        let filter = NameFilter::parse(name);
        let mut out = Vec::new();
        collect_descendants(self, &filter, &mut out);
        XmlList::new(out)
    }

    /// Direct `Text`/`CData` children as a list (Ruffle `text()`).
    pub fn text(&self) -> XmlList {
        XmlList::new(
            self.element_data()
                .map(|e| e.children.iter().filter(|c| c.is_text()).cloned().collect())
                .unwrap_or_default(),
        )
    }

    /// Convenience: recursive concatenation of all `Text`/`CData` content.
    pub fn text_content(&self) -> String {
        let mut out = String::new();
        collect_text_content(self, &mut out);
        out
    }

    /// All attribute nodes (E4X `attributes()`).
    pub fn attributes(&self) -> XmlList {
        XmlList::new(
            self.element_data()
                .map(|e| e.attributes.clone())
                .unwrap_or_default(),
        )
    }

    /// Attribute nodes matching `name` (E4X `attribute(name)`).
    pub fn attribute(&self, name: &str) -> XmlList {
        let filter = NameFilter::parse(name);
        XmlList::new(
            self.element_data()
                .map(|e| {
                    e.attributes
                        .iter()
                        .filter(|a| {
                            matches!(&a.kind, XmlKind::Attribute(q, _) if filter.matches(q))
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default(),
        )
    }

    /// Direct comment children (E4X `comments()`).
    pub fn comments(&self) -> XmlList {
        XmlList::new(
            self.element_data()
                .map(|e| {
                    e.children
                        .iter()
                        .filter(|c| matches!(c.kind, XmlKind::Comment(_)))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default(),
        )
    }

    /// Direct processing-instruction children (E4X `processingInstructions()`).
    pub fn processing_instructions(&self) -> XmlList {
        XmlList::new(
            self.element_data()
                .map(|e| {
                    e.children
                        .iter()
                        .filter(|c| matches!(c.kind, XmlKind::Pi { .. }))
                        .cloned()
                        .collect()
                })
                .unwrap_or_default(),
        )
    }

    /// Cumulative in-scope namespace declarations (elements only).
    pub fn in_scope_namespaces(&self) -> &[XmlNamespace] {
        match &self.kind {
            XmlKind::Element(e) => &e.in_scope,
            _ => &[],
        }
    }

    // -- mutations -----------------------------------------------------------

    pub fn append_child(&mut self, node: XmlNode) {
        if let Some(e) = self.element_data_mut() {
            e.children.push(node);
        }
    }

    pub fn prepend_child(&mut self, node: XmlNode) {
        if let Some(e) = self.element_data_mut() {
            e.children.insert(0, node);
        }
    }

    /// Inserts at `index` (clamped to the current length).
    pub fn insert_child_at(&mut self, index: usize, node: XmlNode) {
        if let Some(e) = self.element_data_mut() {
            let idx = index.min(e.children.len());
            e.children.insert(idx, node);
        }
    }

    pub fn remove_child_at(&mut self, index: usize) -> Option<XmlNode> {
        self.element_data_mut().and_then(|e| {
            if index < e.children.len() {
                Some(e.children.remove(index))
            } else {
                None
            }
        })
    }

    /// Removes the first child equal to `node` (E4X `delete` maps here).
    pub fn remove_child(&mut self, node: &XmlNode) -> bool {
        if let Some(e) = self.element_data_mut() {
            if let Some(pos) = e.children.iter().position(|c| c == node) {
                e.children.remove(pos);
                return true;
            }
        }
        false
    }

    pub fn clear_children(&mut self) {
        if let Some(e) = self.element_data_mut() {
            e.children.clear();
        }
    }

    /// Sets (or creates) an attribute value.
    pub fn set_attribute(&mut self, name: &str, value: &str) -> Result<(), XmlError> {
        let qname = QName::parse(name)?;
        if let Some(e) = self.element_data_mut() {
            if let Some(a) = e.attributes.iter_mut().find_map(|a| match &mut a.kind {
                XmlKind::Attribute(q, v) if *q == qname => Some(v),
                _ => None,
            }) {
                *a = value.to_string();
                return Ok(());
            }
            // attribute value mutation borrow workaround
            let node = XmlNode::attribute_node(name, value)?;
            e.attributes.push(node);
        }
        Ok(())
    }

    /// Removes the first attribute with this name; returns its value.
    pub fn remove_attribute(&mut self, name: &str) -> Option<String> {
        let filter = NameFilter::parse(name);
        if let Some(e) = self.element_data_mut() {
            if let Some(pos) = e
                .attributes
                .iter()
                .position(|a| matches!(&a.kind, XmlKind::Attribute(q, _) if filter.matches(q)))
            {
                return match e.attributes.remove(pos).kind {
                    XmlKind::Attribute(_, v) => Some(v),
                    _ => None,
                };
            }
        }
        None
    }

    /// Merges adjacent `Text` nodes (E4X `normalize()`).
    pub fn normalize(&mut self) {
        let Some(e) = self.element_data_mut() else { return };
        let mut merged: Vec<XmlNode> = Vec::with_capacity(e.children.len());
        for child in e.children.drain(..) {
            let absorbed = if let XmlKind::Text(s) = &child.kind {
                if let Some(last) = merged.last_mut() {
                    if let XmlKind::Text(acc) = &mut last.kind {
                        acc.push_str(s);
                        true
                    } else {
                        false
                    }
                } else {
                    false
                }
            } else {
                false
            };
            if !absorbed {
                merged.push(child);
            }
        }
        e.children = merged;
    }

    /// Adds a namespace declaration (deduplicated by prefix) and refreshes
    /// the cumulative in-scope list.
    pub fn add_namespace(&mut self, prefix: &str, uri: &str) {
        let Some(e) = self.element_data_mut() else { return };
        let ns = XmlNamespace::new(prefix, uri);
        if !e.namespaces.iter().any(|d| d.prefix == ns.prefix) {
            e.namespaces.push(ns.clone());
        }
        if !e.in_scope.iter().any(|d| d.prefix == ns.prefix) {
            e.in_scope.push(ns);
        }
    }

    /// Deep copy (E4X `copy()`).
    pub fn copy(&self) -> XmlNode {
        self.clone()
    }

    // -- serialization ---------------------------------------------------------

    /// Full ECMA-357 `ToXMLString` (canonical single-line form).
    pub fn to_xml_string(&self) -> String {
        let mut out = String::new();
        write_inner(self, &mut out, &[]);
        out
    }

    /// Ruffle `xml_to_string` semantics (see module docs): simple-content
    /// elements collapse to their children's strings (comments/PIs skipped);
    /// text/CDATA/attribute nodes yield raw values; everything else falls
    /// back to [`XmlNode::to_xml_string`].
    pub fn to_string(&self) -> String {
        match &self.kind {
            XmlKind::Text(t) | XmlKind::CData(t) => t.clone(),
            XmlKind::Attribute(_, v) => v.clone(),
            XmlKind::Element(e) => {
                if e.children.iter().all(|c| !c.is_element()) {
                    let mut out = String::new();
                    for c in &e.children {
                        if matches!(c.kind, XmlKind::Comment(_) | XmlKind::Pi { .. }) {
                            continue;
                        }
                        out.push_str(&c.to_string());
                    }
                    out
                } else {
                    self.to_xml_string()
                }
            }
            XmlKind::Comment(_) | XmlKind::Pi { .. } => self.to_xml_string(),
        }
    }
}

impl XmlElement {
    pub fn to_xml_string(&self) -> String {
        let node = XmlNode { kind: XmlKind::Element(self.clone()) };
        node.to_xml_string()
    }
}

fn collect_descendants(node: &XmlNode, filter: &NameFilter, out: &mut Vec<XmlNode>) {
    let Some(e) = node.element_data() else { return };
    for child in &e.children {
        if child.is_element() {
            if let Some(q) = child.qname() {
                if filter.matches(q) {
                    out.push(child.clone());
                }
            }
            collect_descendants(child, filter, out);
        }
    }
}

fn collect_text_content(node: &XmlNode, out: &mut String) {
    match &node.kind {
        XmlKind::Text(t) | XmlKind::CData(t) => out.push_str(t),
        XmlKind::Element(e) => {
            for c in &e.children {
                collect_text_content(c, out);
            }
        }
        _ => {}
    }
}

/// Writes a node's canonical XML. `ancestors` are the namespace
/// declarations already emitted by enclosing elements (empty for a
/// standalone node).
fn write_inner(node: &XmlNode, out: &mut String, ancestors: &[XmlNamespace]) {
    match &node.kind {
        XmlKind::Text(t) => out.push_str(&escape_element_value(t)),
        XmlKind::CData(t) => {
            out.push_str("<![CDATA[");
            out.push_str(t);
            out.push_str("]]>");
        }
        XmlKind::Comment(c) => {
            out.push_str("<!--");
            out.push_str(c);
            out.push_str("-->");
        }
        XmlKind::Pi { target, content } => {
            out.push_str("<?");
            out.push_str(target);
            out.push(' ');
            out.push_str(content);
            out.push_str("?>");
        }
        XmlKind::Attribute(_, v) => out.push_str(&escape_attribute_value(v)),
        XmlKind::Element(e) => {
            // Declarations to emit: in-scope minus what ancestors emitted.
            let mut decls: Vec<XmlNamespace> = Vec::new();
            for ns in &e.in_scope {
                if !ancestors.iter().any(|a| a.uri == ns.uri && a.prefix == ns.prefix) {
                    decls.push(ns.clone());
                }
            }
            // An element whose resolved namespace has no declaration in
            // scope gets one emitted on itself (Ruffle behavior).
            if !e.qname.namespace.is_empty()
                && decls.iter().chain(ancestors.iter()).all(|d| d.uri != e.qname.namespace)
            {
                decls.push(XmlNamespace::new(&e.qname.prefix, &e.qname.namespace));
            }

            let get_prefix = |uri: &str| -> Option<&str> {
                ancestors
                    .iter()
                    .chain(decls.iter())
                    .find(|d| d.uri == uri)
                    .map(|d| d.prefix.as_str())
                    .filter(|p| !p.is_empty())
            };

            out.push('<');
            if let Some(p) = get_prefix(&e.qname.namespace) {
                out.push_str(p);
                out.push(':');
            }
            out.push_str(&e.qname.local);

            for attr in &e.attributes {
                if let XmlKind::Attribute(aq, v) = &attr.kind {
                    out.push(' ');
                    if let Some(p) = get_prefix(&aq.namespace) {
                        out.push_str(p);
                        out.push(':');
                    }
                    out.push_str(&aq.local);
                    out.push_str("=\"");
                    out.push_str(&escape_attribute_value(v));
                    out.push('"');
                }
            }

            for d in &decls {
                out.push_str(" xmlns");
                if !d.prefix.is_empty() {
                    out.push(':');
                    out.push_str(&d.prefix);
                }
                out.push_str("=\"");
                out.push_str(&escape_attribute_value(&d.uri));
                out.push('"');
            }

            if e.children.is_empty() {
                out.push_str("/>");
                return;
            }
            out.push('>');

            let mut child_ancestors = ancestors.to_vec();
            child_ancestors.extend(decls.iter().cloned());
            for child in &e.children {
                write_inner(child, out, &child_ancestors);
            }

            out.push_str("</");
            if let Some(p) = get_prefix(&e.qname.namespace) {
                out.push_str(p);
                out.push(':');
            }
            out.push_str(&e.qname.local);
            out.push('>');
        }
    }
}

// ---------------------------------------------------------------------------
// XMLList
// ---------------------------------------------------------------------------

/// A list of XML nodes (E4X `XMLList`). Wraps `Vec<XmlNode>`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct XmlList {
    pub items: Vec<XmlNode>,
}

impl XmlList {
    pub fn new(items: Vec<XmlNode>) -> XmlList {
        XmlList { items }
    }

    pub fn len(&self) -> usize {
        self.items.len()
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    pub fn get(&self, index: usize) -> Option<&XmlNode> {
        self.items.get(index)
    }

    /// Full serialization of every item, joined with `'\n'`
    /// (Ruffle `XmlListObject::as_xml_string`). Empty list -> empty string.
    pub fn to_xml_string(&self) -> String {
        self.items
            .iter()
            .map(|i| i.to_xml_string())
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Ruffle `XMLList.toString`: when the list has simple content, the
    /// items' `to_string()` are concatenated (comments/PIs skipped);
    /// otherwise items are newline-joined via `to_xml_string()`.
    pub fn to_string(&self) -> String {
        if self.has_simple_content() {
            let mut out = String::new();
            for item in &self.items {
                if matches!(item.kind, XmlKind::Comment(_) | XmlKind::Pi { .. }) {
                    continue;
                }
                out.push_str(&item.to_string());
            }
            out
        } else {
            self.to_xml_string()
        }
    }

    /// Ruffle `has_simple_content_inner`: empty -> true; single item ->
    /// that item's `has_simple_content`; several -> none of them elements.
    pub fn has_simple_content(&self) -> bool {
        match self.items.as_slice() {
            [] => true,
            [one] => one.has_simple_content(),
            _ => self.items.iter().all(|i| !i.is_element()),
        }
    }

    pub fn has_complex_content(&self) -> bool {
        match self.items.as_slice() {
            [] => false,
            [one] => one.has_complex_content(),
            _ => self.items.iter().any(|i| i.has_complex_content()),
        }
    }

    /// Flatten the direct text children of every item.
    pub fn text(&self) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.text().items);
        }
        XmlList::new(out)
    }

    pub fn children(&self) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.children().items);
        }
        XmlList::new(out)
    }

    pub fn elements(&self, name: &str) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.elements(name).items);
        }
        XmlList::new(out)
    }

    pub fn descendants(&self, name: &str) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.descendants(name).items);
        }
        XmlList::new(out)
    }

    pub fn attributes(&self) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.attributes().items);
        }
        XmlList::new(out)
    }

    pub fn attribute(&self, name: &str) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.attribute(name).items);
        }
        XmlList::new(out)
    }

    pub fn comments(&self) -> XmlList {
        let mut out = Vec::new();
        for item in &self.items {
            out.extend(item.comments().items);
        }
        XmlList::new(out)
    }
}

impl From<Vec<XmlNode>> for XmlList {
    fn from(items: Vec<XmlNode>) -> XmlList {
        XmlList::new(items)
    }
}

// ---------------------------------------------------------------------------
// Escaping helpers
// ---------------------------------------------------------------------------

/// ECMA-357 `EscapeElementValue`: `<` `>` `&` and NUL.
pub fn escape_element_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '&' => out.push_str("&amp;"),
            '\0' => out.push_str("&#x0;"),
            _ => out.push(c),
        }
    }
    out
}

/// ECMA-357 `EscapeAttributeValue`: `"` `<` `&`, newline/CR/tab and NUL.
pub fn escape_attribute_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '"' => out.push_str("&quot;"),
            '<' => out.push_str("&lt;"),
            '&' => out.push_str("&amp;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\t' => out.push_str("&#x9;"),
            '\0' => out.push_str("&#x0;"),
            _ => out.push(c),
        }
    }
    out
}

/// `"value"` with attribute escaping applied.
pub fn quote_attribute_value(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    out.push_str(&escape_attribute_value(s));
    out.push('"');
    out
}

// ---------------------------------------------------------------------------
// Entity decoding
// ---------------------------------------------------------------------------

fn is_ascii_ws(c: char) -> bool {
    matches!(c, ' ' | '\t' | '\n' | '\r')
}

fn is_legal_xml_char(v: u32) -> bool {
    v == 9 || v == 10 || v == 13 || (0x20..=0xD7FF).contains(&v) || (0xE000..=0xFFFD).contains(&v)
        || (0x10000..=0x10FFFF).contains(&v)
}

/// Decodes one entity body (the text between `&` and `;`).
fn decode_entity_body(body: &str) -> Option<char> {
    match body {
        "lt" => Some('<'),
        "gt" => Some('>'),
        "amp" => Some('&'),
        "quot" => Some('"'),
        "apos" => Some('\''),
        _ => {
            let hex = body.strip_prefix('#')?;
            let (radix, digits) = match hex.as_bytes().first() {
                Some(b'x') | Some(b'X') => (16, &hex[1..]),
                _ => (10, hex),
            };
            if digits.is_empty() || !digits.bytes().all(|b| (b as char).is_digit(radix)) {
                return None;
            }
            let v = u32::from_str_radix(digits, radix).ok()?;
            if v == 0 {
                // AVM2 accepts &#0; and yields NUL.
                return Some('\0');
            }
            if is_legal_xml_char(v) {
                char::from_u32(v)
            } else {
                None
            }
        }
    }
}

/// Decodes XML entities in text/attribute values. Unknown entities and
/// dangling `&` are preserved verbatim (Flash leniency).
fn unescape_entities(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(idx) = rest.find('&') {
        out.push_str(&rest[..idx]);
        let after = &rest[idx + 1..];
        let mut decoded = None;
        if let Some(semi) = after.find(';') {
            let body = &after[..semi];
            if !body.is_empty() && !body.contains('&') {
                decoded = decode_entity_body(body);
            }
        }
        match decoded {
            Some(c) => {
                out.push(c);
                rest = &after[after.find(';').unwrap() + 1..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

/// Parses all top-level nodes (may be several; see `parse_document` for the
/// XML constructor rules).
pub fn parse_nodes(input: &str, options: &XmlParseOptions) -> Result<Vec<XmlNode>, XmlError> {
    let mut p = Parser::new(input, options);
    p.parse_top_level()
}

/// Parses a complete document and applies the XML constructor rule:
/// zero nodes -> empty text node; one node -> itself; several -> exactly
/// one element, optionally with whitespace-only text, CDATA, comments or
/// PIs; otherwise [`XmlError::MultipleRootElements`].
pub fn parse_document(input: &str, options: &XmlParseOptions) -> Result<XmlNode, XmlError> {
    let nodes = parse_nodes(input, options)?;
    match nodes.as_slice() {
        [] => Ok(XmlNode::text_node("")),
        [one] => Ok(one.clone()),
        many => {
            let mut element: Option<&XmlNode> = None;
            for n in many {
                match &n.kind {
                    XmlKind::Element(_) => {
                        if element.is_some() {
                            return Err(XmlError::MultipleRootElements);
                        }
                        element = Some(n);
                    }
                    XmlKind::Text(t) => {
                        if !t.is_empty() && !t.chars().all(is_ascii_ws) {
                            return Err(XmlError::MultipleRootElements);
                        }
                    }
                    XmlKind::CData(_) | XmlKind::Comment(_) | XmlKind::Pi { .. } => {}
                    XmlKind::Attribute(_, _) => {}
                }
            }
            match element {
                Some(e) => Ok(e.clone()),
                None => Err(XmlError::MultipleRootElements),
            }
        }
    }
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
    options: XmlParseOptions,
    /// Namespace scope stack; innermost last. Each frame holds the
    /// declarations of one element (prefix "" = default).
    scope: Vec<Vec<XmlNamespace>>,
}

impl Parser {
    fn new(input: &str, options: &XmlParseOptions) -> Parser {
        Parser {
            chars: input.chars().collect(),
            pos: 0,
            options: options.clone(),
            scope: Vec::new(),
        }
    }

    // -- primitives ----------------------------------------------------------

    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }

    fn starts_with(&self, s: &str) -> bool {
        let mut i = self.pos;
        for c in s.chars() {
            match self.chars.get(i) {
                Some(&pc) if pc == c => i += 1,
                _ => return false,
            }
        }
        true
    }

    fn skip_whitespace(&mut self) {
        while matches!(self.peek(), Some(c) if is_ascii_ws(c)) {
            self.pos += 1;
        }
    }

    /// Reads a name token, stopping at whitespace, `=`, `>` and
    /// (optionally) `/`. (`=` cannot appear in a legal name; stopping there
    /// lets attribute names terminate before their `=`.)
    fn read_name(&mut self, stop_slash: bool) -> Result<String, XmlError> {
        let mut out = String::new();
        loop {
            match self.peek() {
                None => return Err(XmlError::UnexpectedEnd),
                Some(c) if is_ascii_ws(c) || c == '>' || c == '=' => break,
                Some('/') if stop_slash => break,
                Some(c) => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
        if out.is_empty() {
            return Err(XmlError::InvalidName(String::new()));
        }
        Ok(out)
    }

    // -- top level -----------------------------------------------------------

    fn parse_top_level(&mut self) -> Result<Vec<XmlNode>, XmlError> {
        let mut top: Vec<XmlNode> = Vec::new();
        loop {
            match self.peek() {
                None => break,
                Some('<') => {
                    if self.starts_with("</") {
                        return Err(XmlError::UnmatchedEndTag);
                    } else if self.starts_with("<!--") {
                        self.pos += 4;
                        let text = self.read_until("-->")?;
                        if !self.options.ignore_comments {
                            top.push(XmlNode::comment(&text));
                        }
                    } else if self.starts_with("<![CDATA[") {
                        self.pos += 9;
                        let text = self.read_until("]]>")?;
                        top.push(XmlNode::cdata(&text));
                    } else if self.starts_with("<?") {
                        self.pos += 2;
                        if let Some(node) = self.read_pi()? {
                            top.push(node);
                        }
                    } else if self.starts_with("<!DOCTYPE") {
                        self.skip_doctype()?;
                    } else if self.starts_with("<!") {
                        return Err(XmlError::InvalidMarkup("unexpected <! markup".into()));
                    } else {
                        let node = self.parse_element(&[])?;
                        top.push(node);
                    }
                }
                _ => {
                    let raw = self.read_text_run();
                    self.push_text(&mut top, &raw);
                }
            }
        }
        Ok(top)
    }

    // -- elements ------------------------------------------------------------

    fn parse_element(&mut self, parent_in_scope: &[XmlNamespace]) -> Result<XmlNode, XmlError> {
        // '<' is current.
        self.pos += 1;
        let name_tok = self.read_name(true)?;
        let (raw_attrs, decls, self_closing) = self.parse_tag_rest()?;
        let in_scope = dedup_union(&decls, parent_in_scope);

        // The element's own declarations are in scope for its own name and
        // attributes (`<p:a xmlns:p="...">` resolves `p` on the same tag).
        self.scope.push(decls.clone());
        let qname = self.resolve_qname(&name_tok)?;
        let attributes = self.resolve_attributes(&raw_attrs)?;

        let mut children = Vec::new();
        if !self_closing {
            self.parse_children(&name_tok, &in_scope, &mut children)?;
        }
        self.scope.pop();

        Ok(XmlNode {
            kind: XmlKind::Element(XmlElement {
                qname,
                namespaces: decls,
                in_scope,
                attributes,
                children,
            }),
        })
    }

    /// Parses the remainder of a start tag: attributes, namespace
    /// declarations and the self-closing flag.
    fn parse_tag_rest(
        &mut self,
    ) -> Result<(Vec<(String, String)>, Vec<XmlNamespace>, bool), XmlError> {
        let mut attrs: Vec<(String, String)> = Vec::new();
        let mut decls: Vec<XmlNamespace> = Vec::new();
        loop {
            self.skip_whitespace();
            match self.peek() {
                None => return Err(XmlError::UnexpectedEnd),
                Some('/') => {
                    self.pos += 1;
                    if self.peek() == Some('>') {
                        self.pos += 1;
                        return Ok((attrs, decls, true));
                    }
                    return Err(XmlError::InvalidMarkup("stray '/' in tag".into()));
                }
                Some('>') => {
                    self.pos += 1;
                    return Ok((attrs, decls, false));
                }
                _ => {
                    let name = self.read_name(false)?;
                    self.skip_whitespace();
                    if self.peek() != Some('=') {
                        return Err(XmlError::InvalidMarkup(format!(
                            "attribute '{}' without value",
                            name
                        )));
                    }
                    self.pos += 1;
                    self.skip_whitespace();
                    let quote = self.peek().ok_or(XmlError::UnexpectedEnd)?;
                    if quote != '"' && quote != '\'' {
                        return Err(XmlError::InvalidMarkup("unquoted attribute value".into()));
                    }
                    self.pos += 1;
                    let mut value = String::new();
                    loop {
                        match self.peek().ok_or(XmlError::UnexpectedEnd)? {
                            c if c == quote => {
                                self.pos += 1;
                                break;
                            }
                            c => {
                                value.push(c);
                                self.pos += 1;
                            }
                        }
                    }
                    if name == "xmlns" {
                        decls.push(XmlNamespace::new("", &value));
                    } else if let Some(p) = name.strip_prefix("xmlns:") {
                        if p.is_empty() {
                            return Err(XmlError::InvalidName(name));
                        }
                        decls.push(XmlNamespace::new(p, &value));
                    } else {
                        attrs.push((name, value));
                    }
                }
            }
        }
    }

    fn resolve_attributes(
        &mut self,
        raw: &[(String, String)],
    ) -> Result<Vec<XmlNode>, XmlError> {
        let mut out: Vec<XmlNode> = Vec::with_capacity(raw.len());
        for (name, value) in raw {
            let qname = self.resolve_qname(name)?;
            let dup = out.iter().any(|n| {
                if let XmlKind::Attribute(q, _) = &n.kind {
                    *q == qname
                } else {
                    false
                }
            });
            if dup {
                return Err(XmlError::DuplicateAttribute(qname.display_name()));
            }
            out.push(XmlNode {
                kind: XmlKind::Attribute(qname, unescape_entities(value)),
            });
        }
        Ok(out)
    }

    fn parse_children(
        &mut self,
        expected: &str,
        parent_in_scope: &[XmlNamespace],
        out: &mut Vec<XmlNode>,
    ) -> Result<(), XmlError> {
        loop {
            match self.peek() {
                None => return Err(XmlError::UnexpectedEnd),
                Some('<') => {
                    if self.starts_with("</") {
                        self.pos += 2;
                        let tok = self.read_name(false)?;
                        if tok != expected {
                            let lenient = tok.starts_with(expected)
                                && {
                                    let rest = &tok[expected.len()..];
                                    rest.is_empty() || rest == "/"
                                };
                            if !lenient {
                                return Err(XmlError::MismatchedEndTag {
                                    expected: expected.to_string(),
                                    found: tok,
                                });
                            }
                        }
                        // Consume any trailing junk up to '>'.
                        loop {
                            match self.peek().ok_or(XmlError::UnexpectedEnd)? {
                                '>' => {
                                    self.pos += 1;
                                    break;
                                }
                                _ => {
                                    self.pos += 1;
                                }
                            }
                        }
                        return Ok(());
                    } else if self.starts_with("<!--") {
                        self.pos += 4;
                        let text = self.read_until("-->")?;
                        if !self.options.ignore_comments {
                            out.push(XmlNode::comment(&text));
                        }
                    } else if self.starts_with("<![CDATA[") {
                        self.pos += 9;
                        let text = self.read_until("]]>")?;
                        out.push(XmlNode::cdata(&text));
                    } else if self.starts_with("<?") {
                        self.pos += 2;
                        if let Some(node) = self.read_pi()? {
                            out.push(node);
                        }
                    } else if self.starts_with("<!") {
                        return Err(XmlError::InvalidMarkup("unexpected <! in content".into()));
                    } else {
                        let child = self.parse_element(parent_in_scope)?;
                        out.push(child);
                    }
                }
                _ => {
                    let raw = self.read_text_run();
                    self.push_text(out, &raw);
                }
            }
        }
    }

    // -- misc markup -----------------------------------------------------------

    /// Reads `<?...?>` content (the `<?` is consumed). Returns `None` for
    /// the XML declaration (skipped) or when PIs are ignored.
    fn read_pi(&mut self) -> Result<Option<XmlNode>, XmlError> {
        // XML declaration?
        if self.starts_with("xml") {
            let after = self.pos + 3;
            match self.chars.get(after) {
                None => return Err(XmlError::UnexpectedEnd),
                Some(&c) if is_ascii_ws(c) || c == '?' || c == '>' => {
                    self.read_until("?>")?;
                    return Ok(None);
                }
                _ => {}
            }
        }
        let raw = self.read_until("?>")?;
        if self.options.ignore_processing_instructions {
            return Ok(None);
        }
        // Ruffle: split at the first space; value is trim_start'ed.
        let (target, content) = match raw.split_once(' ') {
            Some((t, v)) => (t.to_string(), v.trim_start().to_string()),
            None => (raw.to_string(), String::new()),
        };
        Ok(Some(XmlNode::pi(&target, &content)))
    }

    fn read_until(&mut self, terminator: &str) -> Result<String, XmlError> {
        let mut out = String::new();
        loop {
            if self.starts_with(terminator) {
                self.pos += terminator.chars().count();
                return Ok(out);
            }
            match self.peek() {
                None => return Err(XmlError::UnexpectedEnd),
                Some(c) => {
                    out.push(c);
                    self.pos += 1;
                }
            }
        }
    }

    fn skip_doctype(&mut self) -> Result<(), XmlError> {
        // "<!DOCTYPE" is current.
        self.pos += 9;
        let mut depth: i32 = 0;
        loop {
            match self.peek().ok_or(XmlError::UnexpectedEnd)? {
                '[' => {
                    depth += 1;
                    self.pos += 1;
                }
                ']' => {
                    depth -= 1;
                    self.pos += 1;
                }
                '>' => {
                    self.pos += 1;
                    if depth <= 0 {
                        return Ok(());
                    }
                }
                _ => {
                    self.pos += 1;
                }
            }
        }
    }

    fn read_text_run(&mut self) -> String {
        let mut out = String::new();
        while let Some(c) = self.peek() {
            if c == '<' {
                break;
            }
            out.push(c);
            self.pos += 1;
        }
        out
    }

    fn push_text(&mut self, out: &mut Vec<XmlNode>, raw: &str) {
        let text = unescape_entities(raw);
        if self.options.ignore_whitespace {
            if text.is_empty() || text.chars().all(is_ascii_ws) {
                return;
            }
            let trimmed = text
                .trim_matches(|c: char| is_ascii_ws(c))
                .to_string();
            if !trimmed.is_empty() {
                out.push(XmlNode::text_node(&trimmed));
            }
        } else if !text.is_empty() {
            out.push(XmlNode::text_node(&text));
        }
    }

    // -- names / namespaces ------------------------------------------------------

    fn lookup_prefix(&self, prefix: &str) -> Option<String> {
        self.scope
            .iter()
            .rev()
            .find_map(|frame| {
                frame
                    .iter()
                    .find(|d| d.prefix == prefix)
                    .map(|d| d.uri.clone())
            })
    }

    fn lookup_default(&self) -> String {
        self.scope
            .iter()
            .rev()
            .find_map(|frame| {
                frame
                    .iter()
                    .find(|d| d.prefix.is_empty())
                    .map(|d| d.uri.clone())
            })
            .unwrap_or_default()
    }

    fn resolve_qname(&mut self, name_tok: &str) -> Result<QName, XmlError> {
        let q = QName::parse(name_tok)?;
        let namespace = if q.prefix.is_empty() {
            self.lookup_default()
        } else {
            self.lookup_prefix(&q.prefix)
                .ok_or_else(|| XmlError::UnknownNamespace(q.prefix.clone()))?
        };
        Ok(QName { namespace, ..q })
    }
}

/// Own declarations first, then ancestors (nearest-first), deduplicated by
/// prefix (Ruffle `in_scope_namespaces` ordering).
fn dedup_union(own: &[XmlNamespace], parent: &[XmlNamespace]) -> Vec<XmlNamespace> {
    let mut out: Vec<XmlNamespace> = Vec::with_capacity(own.len() + parent.len());
    for ns in own.iter().chain(parent.iter()) {
        if !out.iter().any(|d| d.prefix == ns.prefix) {
            out.push(ns.clone());
        }
    }
    out
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

