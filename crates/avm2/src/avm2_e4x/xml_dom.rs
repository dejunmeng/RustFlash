use std::cell::RefCell;
use std::fmt;
use std::rc::{Rc, Weak};

pub type NodeRef = Rc<RefCell<Node>>;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct QName {
    pub uri: Option<String>,
    pub local_name: String,
    /// Prefix used in the source document, for serialization.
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

    pub fn local(&self) -> &str {
        &self.local_name
    }

    pub fn matches_local(&self, other: &QName) -> bool {
        self.local_name == other.local_name
    }

    pub fn matches(&self, other: &QName) -> bool {
        self.uri == other.uri && self.local_name == other.local_name
    }

    /// Rendered form, e.g. `soap:Envelope` or `Envelope`.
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
    /// Prefix bound to `uri` in the source document; `None` is the
    /// default namespace.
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

impl fmt::Display for Namespace {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "namespace {uri:?}", uri = self.uri)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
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
    pub fn as_str(&self) -> &'static str {
        match self {
            NodeKind::Element => "element",
            NodeKind::Attribute => "attribute",
            NodeKind::Text => "text",
            NodeKind::CData => "cdata",
            NodeKind::Comment => "comment",
            NodeKind::ProcessingInstruction => "processingInstruction",
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct XmlSettings {
    /// Drop whitespace-only text nodes at parse time (Flash default).
    pub ignore_whitespace: bool,
    /// Drop comment nodes at parse time (Flash default).
    pub ignore_comments: bool,
    /// Drop processing-instruction nodes at parse time (Flash default).
    pub ignore_processing_instructions: bool,
    /// Indent serialized output (Flash default: on).
    pub pretty_printing: bool,
    /// Number of spaces per indentation level (Flash default: 2).
    /// Negative values in Flash disable pretty printing; the host
    /// clamps to `u32` before storing.
    pub pretty_indent: u32,
    /// Match query names by namespace as well as local name.
    pub explicit_use_namespace: bool,
}

impl XmlSettings {
    pub fn flash_defaults() -> XmlSettings {
        // `XML.settings()` defaults (corpus `xml_settings`):
        // ignoreComments/ignoreWhitespace/ignoreProcessingInstructions
        // are all true, prettyPrinting is true with prettyIndent 2.
        XmlSettings {
            ignore_whitespace: true,
            ignore_comments: true,
            ignore_processing_instructions: true,
            pretty_printing: true,
            pretty_indent: 2,
            explicit_use_namespace: false,
        }
    }

    pub fn all_visible() -> XmlSettings {
        XmlSettings {
            ignore_whitespace: false,
            ignore_comments: false,
            ignore_processing_instructions: false,
            pretty_printing: false,
            pretty_indent: 2,
            explicit_use_namespace: false,
        }
    }

    /// Compact serialization (`XML.prettyPrinting = false`).
    pub fn compact() -> XmlSettings {
        XmlSettings {
            pretty_printing: false,
            ..XmlSettings::flash_defaults()
        }
    }
}

#[derive(Clone, Debug, Default)]
pub struct Node {
    pub kind: NodeKind,
    /// Element / attribute name. `None` for text-like nodes.
    pub name: Option<QName>,
    /// Text value, attribute value, comment body, or PI data.
    pub value: String,
    /// Processing-instruction target.
    pub pi_target: Option<String>,
    pub attributes: Vec<NodeRef>,
    pub children: Vec<NodeRef>,
    /// Namespace declarations introduced by this element, in
    /// source order: `(prefix, uri)`, `None` prefix = default.
    pub ns_declarations: Vec<(Option<String>, String)>,
    pub parent: Option<Weak<RefCell<Node>>>,
}

impl Node {
    pub fn element(name: QName) -> NodeRef {
        let node = Node {
            kind: NodeKind::Element,
            name: Some(name),
            ..Default::default()
        };
        Rc::new(RefCell::new(node))
    }

    pub fn attribute(name: QName, value: &str) -> NodeRef {
        let node = Node {
            kind: NodeKind::Attribute,
            name: Some(name),
            value: value.to_string(),
            ..Default::default()
        };
        Rc::new(RefCell::new(node))
    }

    pub fn text(value: &str) -> NodeRef {
        NodeRef::new(RefCell::new(Node {
            kind: NodeKind::Text,
            value: value.to_string(),
            ..Default::default()
        }))
    }

    pub fn cdata(value: &str) -> NodeRef {
        NodeRef::new(RefCell::new(Node {
            kind: NodeKind::CData,
            value: value.to_string(),
            ..Default::default()
        }))
    }

    pub fn comment(value: &str) -> NodeRef {
        NodeRef::new(RefCell::new(Node {
            kind: NodeKind::Comment,
            value: value.to_string(),
            ..Default::default()
        }))
    }

    pub fn processing_instruction(target: &str, data: &str) -> NodeRef {
        NodeRef::new(RefCell::new(Node {
            kind: NodeKind::ProcessingInstruction,
            value: data.to_string(),
            pi_target: Some(target.to_string()),
            ..Default::default()
        }))
    }

    pub fn parent(&self) -> Option<NodeRef> {
        self.parent.as_ref().and_then(|weak| weak.upgrade())
    }

    pub fn local_name(&self) -> Option<&str> {
        self.name.as_ref().map(|name| name.local_name.as_str())
    }

    pub fn qualified_name(&self) -> Option<String> {
        self.name.as_ref().map(|name| name.qualified_name())
    }

    pub fn namespace(&self) -> Option<Namespace> {
        self.name.as_ref().and_then(|name| {
            name.uri.as_ref().map(|uri| Namespace {
                uri: uri.clone(),
                prefix: name.prefix.clone(),
            })
        })
    }
}

fn attach(parent: &NodeRef, child: NodeRef) {
    child.borrow_mut().parent = Some(Rc::downgrade(parent));
    parent.borrow_mut().children.push(child);
}

fn attach_attribute(parent: &NodeRef, attribute: NodeRef) {
    attribute.borrow_mut().parent = Some(Rc::downgrade(parent));
    parent.borrow_mut().attributes.push(attribute);
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// An E4X error carrying the Flash error id (`errorID`) and the
/// exact playerglobal message text. `Display` renders
/// `Error #<id>: <message>`; the AS3 `Error.toString()` class-name
/// prefix (e.g. `TypeError: `) is a host concern.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct XmlError {
    pub id: u32,
    pub message: String,
}

impl XmlError {
    pub fn new(id: u32, message: impl Into<String>) -> XmlError {
        XmlError {
            id,
            message: message.into(),
        }
    }

    pub fn error_id(&self) -> u32 {
        self.id
    }
}

impl fmt::Display for XmlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Error #{}: {}", self.id, self.message)
    }
}

impl std::error::Error for XmlError {}

// Playerglobal error-message templates (Ruffle error_messages.rs).
pub const ERR_CANNOT_CONVERT: u32 = 1050;
pub const ERR_NOT_DEFINED: u32 = 1065;
pub const ERR_UNTERMINATED_TAG: u32 = 1085;
pub const ERR_INDEXED_ASSIGN: u32 = 1087;
pub const ERR_MARKUP_AFTER_ROOT: u32 = 1088;
pub const ERR_MALFORMED: u32 = 1090;
pub const ERR_UNTERMINATED_CDATA: u32 = 1091;
pub const ERR_UNTERMINATED_XML_DECL: u32 = 1092;
pub const ERR_UNTERMINATED_DOCTYPE: u32 = 1093;
pub const ERR_UNTERMINATED_COMMENT: u32 = 1094;
pub const ERR_UNTERMINATED_ATTRIBUTE: u32 = 1095;
pub const ERR_UNTERMINATED_ELEMENT: u32 = 1096;
pub const ERR_UNTERMINATED_PI: u32 = 1097;
pub const ERR_DUPLICATE_ATTRIBUTE: u32 = 1104;
pub const ERR_INVALID_XML_NAME: u32 = 1117;

pub fn err_malformed() -> XmlError {
    error(ERR_MALFORMED, "XML parser failure: element is malformed.")
}

pub fn err_unterminated_tag(tag: &str) -> XmlError {
    error(
        ERR_UNTERMINATED_TAG,
        format!("The element type \"{tag}\" must be terminated by the matching end-tag \"</{tag}>\"."),
    )
}

fn error(id: u32, message: impl Into<String>) -> XmlError {
    XmlError::new(id, message)
}

/// Decode a single entity reference starting just after `&`.
/// Returns the decoded text and the number of bytes consumed
/// (including the terminating `;`), or `None` when the reference is
/// not valid, in which case the `&` is emitted literally.
fn decode_one_entity(after: &str) -> Option<(String, usize)> {
    let semi = after.find(';')?;
    let entity = &after[..semi];
    let consumed = semi + 1;
    let decoded = match entity {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let code = u32::from_str_radix(&entity[2..], 16).ok()?;
            char::from_u32(code)?.to_string()
        }
        _ if entity.starts_with('#') => {
            let code: u32 = entity[1..].parse().ok()?;
            char::from_u32(code)?.to_string()
        }
        _ => return None,
    };
    Some((decoded, consumed))
}

// ---------------------------------------------------------------------------
// Parser
// ---------------------------------------------------------------------------

struct Parser<'a> {
    text: &'a [u8],
    pos: usize,
    settings: XmlSettings,
}

impl<'a> Parser<'a> {
    fn new(input: &'a str, settings: XmlSettings) -> Parser<'a> {
        Parser {
            text: input.as_bytes(),
            pos: 0,
            settings,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.text.get(self.pos).copied()
    }

    fn peek_at(&self, offset: usize) -> Option<u8> {
        self.text.get(self.pos + offset).copied()
    }

    fn starts_with(&self, needle: &str) -> bool {
        self.text[self.pos..].starts_with(needle.as_bytes())
    }

    fn bump(&mut self) -> Option<u8> {
        let byte = self.peek();
        if byte.is_some() {
            self.pos += 1;
        }
        byte
    }

    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn parse_name(&mut self) -> Result<String, XmlError> {
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if byte.is_ascii_alphanumeric() || matches!(byte, b'_' | b'-' | b'.' | b':') {
                self.pos += 1;
            } else {
                break;
            }
        }
        if start == self.pos {
            return Err(err_malformed());
        }
        Ok(String::from_utf8_lossy(&self.text[start..self.pos]).into_owned())
    }

    /// Decode entity and character references leniently, matching
    /// Flash's parser (`allow_dangling_amp`): a `&` that does not
    /// start a valid reference is kept literally, and unknown entity
    /// names pass through unchanged (corpus `xml_unescaping`).
    fn decode_entities(&self, raw: &str) -> String {
        if !raw.contains('&') {
            return raw.to_string();
        }
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(amp) = rest.find('&') {
            out.push_str(&rest[..amp]);
            let after = &rest[amp + 1..];
            match decode_one_entity(after) {
                Some((decoded, consumed)) => {
                    out.push_str(&decoded);
                    rest = &after[consumed..];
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

    /// Parse a quoted attribute value. Returns the decoded value.
    fn parse_attribute_value(&mut self) -> Result<String, XmlError> {
        let quote = self.peek().ok_or_else(err_malformed)?;
        if quote != b'"' && quote != b'\'' {
            return Err(err_malformed());
        }
        self.pos += 1;
        let start = self.pos;
        while let Some(byte) = self.peek() {
            if byte == quote {
                let raw = String::from_utf8_lossy(&self.text[start..self.pos]).into_owned();
                self.pos += 1;
                return Ok(self.decode_entities(&raw));
            }
            if byte == b'<' {
                return Err(err_malformed());
            }
            self.pos += 1;
        }
        Err(error(
            ERR_UNTERMINATED_ATTRIBUTE,
            "XML parser failure: Unterminated attribute.",
        ))
    }

    /// Resolve a raw (possibly prefixed) name against the
    /// namespace scope. `is_attribute` disables the default
    /// namespace, per XML Namespaces rules.
    fn resolve_name(
        &self,
        raw: &str,
        scope: &[(Option<String>, String)],
        is_attribute: bool,
    ) -> Result<QName, XmlError> {
        if let Some((prefix, local)) = raw.split_once(':') {
            if local.is_empty() || local.contains(':') {
                return Err(err_malformed());
            }
            let uri = scope
                .iter()
                .rev()
                .find(|(p, _)| p.as_deref() == Some(prefix))
                .map(|(_, uri)| uri.clone());
            let uri = uri.ok_or_else(err_malformed)?;
            Ok(QName::with_prefix(Some(&uri), local, Some(prefix)))
        } else {
            let uri = if is_attribute {
                None
            } else {
                scope
                    .iter()
                    .rev()
                    .find(|(p, _)| p.is_none())
                    .map(|(_, uri)| uri.clone())
            };
            Ok(QName::new(uri.as_deref(), raw))
        }
    }

    /// Parse a comment, PI, CDATA, or DOCTYPE at the current
    /// position (which starts with `<?`, `<!--`, `<![CDATA[`, or
    /// `<!DOCTYPE`). Returns the node, or `None` for skipped
    /// constructs (DOCTYPE, and ignored comments/PIs).
    fn parse_markup(&mut self) -> Result<Option<NodeRef>, XmlError> {
        if self.starts_with("<![CDATA[") {
            self.pos += "<![CDATA[".len();
            let start = self.pos;
            let end = self
                .text[self.pos..]
                .windows(3)
                .position(|window| window == b"]]>")
                .ok_or_else(|| {
                    error(
                        ERR_UNTERMINATED_CDATA,
                        "XML parser failure: Unterminated CDATA section.",
                    )
                })?;
            let value = String::from_utf8_lossy(&self.text[start..start + end]).into_owned();
            self.pos = start + end + 3;
            return Ok(Some(Node::cdata(&value)));
        }
        if self.starts_with("<!--") {
            self.pos += 4;
            let end = self
                .text[self.pos..]
                .windows(3)
                .position(|window| window == b"-->")
                .ok_or_else(|| {
                    error(
                        ERR_UNTERMINATED_COMMENT,
                        "XML parser failure: Unterminated comment.",
                    )
                })?;
            let value = String::from_utf8_lossy(&self.text[self.pos..self.pos + end]).into_owned();
            self.pos += end + 3;
            if self.settings.ignore_comments {
                return Ok(None);
            }
            return Ok(Some(Node::comment(&value)));
        }
        if self.starts_with("<?") {
            self.pos += 2;
            // Lenient: whitespace right after `<?` yields an empty
            // target, and the data keeps its trailing whitespace
            // (corpus `xml_tostring`: `<? processing instruction! ?>`).
            let target = if self.peek().is_some_and(|byte| byte.is_ascii_whitespace()) {
                String::new()
            } else {
                self.parse_name()?
            };
            self.skip_ws();
            let start = self.pos;
            let end = self
                .text[self.pos..]
                .windows(2)
                .position(|window| window == b"?>")
                .ok_or_else(|| {
                    if target.eq_ignore_ascii_case("xml") {
                        error(
                            ERR_UNTERMINATED_XML_DECL,
                            "XML parser failure: Unterminated XML declaration.",
                        )
                    } else {
                        error(
                            ERR_UNTERMINATED_PI,
                            "XML parser failure: Unterminated processing instruction.",
                        )
                    }
                })?;
            let data = String::from_utf8_lossy(&self.text[start..start + end]).into_owned();
            self.pos = start + end + 2;
            // XML declarations are always dropped (Ruffle: Event::Decl
            // is ignored regardless of the PI setting).
            if target.eq_ignore_ascii_case("xml") {
                return Ok(None);
            }
            if self.settings.ignore_processing_instructions {
                return Ok(None);
            }
            return Ok(Some(Node::processing_instruction(&target, &data)));
        }
        if self.starts_with("<!DOCTYPE") || self.starts_with("<!") {
            // Skip to the matching '>', honouring quoted strings
            // and a possible internal subset in brackets.
            self.pos += 2;
            let mut depth = 0i32;
            while let Some(byte) = self.bump() {
                match byte {
                    b'[' => depth += 1,
                    b']' => depth -= 1,
                    b'>' if depth <= 0 => return Ok(None),
                    _ => {}
            }
            }
            return Err(error(
                ERR_UNTERMINATED_DOCTYPE,
                "XML parser failure: Unterminated DOCTYPE declaration.",
            ));
        }
        Err(err_malformed())
    }

    /// Parse children of an element whose opening tag has been
    /// consumed. `scope` includes this element's declarations.
    fn parse_children(
        &mut self,
        parent: &NodeRef,
        parent_raw_name: &str,
        scope: &[(Option<String>, String)],
    ) -> Result<(), XmlError> {
        loop {
            match self.peek() {
                None => {
                    return Err(err_unterminated_tag(parent_raw_name));
                }
                Some(b'<') => {
                    if self.starts_with("</") {
                        self.pos += 2;
                        let closing = self.parse_name()?;
                        self.skip_ws();
                        if self.peek() != Some(b'>') {
                            return Err(err_malformed());
                        }
                        self.pos += 1;
                        if closing != parent_raw_name {
                            return Err(err_unterminated_tag(parent_raw_name));
                        }
                        return Ok(());
                    }
                    if self.starts_with("<!--") || self.starts_with("<?") || self.starts_with("<![CDATA[") || self.starts_with("<!") {
                        if let Some(node) = self.parse_markup()? {
                            attach(parent, node);
                        }
                    } else {
                        let child = self.parse_element(scope)?;
                        attach(parent, child);
                    }
                }
                Some(_) => {
                    let start = self.pos;
                    while let Some(byte) = self.peek() {
                        if byte == b'<' {
                            break;
                        }
                        self.pos += 1;
                    }
                    let raw = String::from_utf8_lossy(&self.text[start..self.pos]).into_owned();
                    let value = self.decode_entities(&raw);
                    if self.settings.ignore_whitespace && value.trim().is_empty() {
                        continue;
                    }
                    attach(parent, Node::text(&value));
                }
            }
        }
    }

    /// Parse one element starting at `<`.
    fn parse_element(&mut self, outer_scope: &[(Option<String>, String)]) -> Result<NodeRef, XmlError> {
        debug_assert_eq!(self.peek(), Some(b'<'));
        self.pos += 1;
        let raw_name = self.parse_name()?;
        let mut raw_attributes: Vec<(String, String)> = Vec::new();
        let mut self_closing = false;
        loop {
            self.skip_ws();
            match self.peek() {
                Some(b'>') => {
                    self.pos += 1;
                    break;
                }
                Some(b'/') if self.peek_at(1) == Some(b'>') => {
                    self.pos += 2;
                    self_closing = true;
                    break;
                }
                Some(_) => {
                    let attr_name = self.parse_name()?;
                    self.skip_ws();
                    if self.peek() != Some(b'=') {
                        return Err(err_malformed());
                    }
                    self.pos += 1;
                    self.skip_ws();
                    let value = self.parse_attribute_value()?;
                    raw_attributes.push((attr_name, value));
                }
                None => return Err(err_malformed()),
            }
        }
        // Duplicate attributes are reported once the start tag has
        // been closed (an unclosed tag fails as malformed first).
        for (index, (name, _)) in raw_attributes.iter().enumerate() {
            if raw_attributes[..index].iter().any(|(other, _)| other == name) {
                return Err(error(
                    ERR_DUPLICATE_ATTRIBUTE,
                    format!("Attribute \"{name}\" was already specified for element \"{raw_name}\"."),
                ));
            }
        }
        // Collect namespace declarations, then resolve names.
        let mut scope: Vec<(Option<String>, String)> = outer_scope.to_vec();
        let mut declarations: Vec<(Option<String>, String)> = Vec::new();
        for (name, value) in &raw_attributes {
            if name == "xmlns" {
                declarations.push((None, value.clone()));
                scope.push((None, value.clone()));
            } else if let Some(prefix) = name.strip_prefix("xmlns:") {
                declarations.push((Some(prefix.to_string()), value.clone()));
                scope.push((Some(prefix.to_string()), value.clone()));
            }
        }
        let qname = self.resolve_name(&raw_name, &scope, false)?;
        let element = Node::element(qname);
        element.borrow_mut().ns_declarations = declarations;
        for (name, value) in &raw_attributes {
            if name == "xmlns" || name.starts_with("xmlns:") {
                continue;
            }
            let attr_qname = self.resolve_name(name, &scope, true)?;
            attach_attribute(&element, Node::attribute(attr_qname, value));
        }
        if !self_closing {
            self.parse_children(&element, &raw_name, &scope)?;
        }
        Ok(element)
    }

    /// Parse a top-level node (element, text, comment, PI).
    fn parse_top_level(&mut self, scope: &[(Option<String>, String)]) -> Result<Option<NodeRef>, XmlError> {
        match self.peek() {
            Some(b'<') => {
                if self.starts_with("</") {
                    return Err(err_malformed());
                }
                if self.starts_with("<!--") || self.starts_with("<?") || self.starts_with("<![CDATA[") || self.starts_with("<!") {
                    self.parse_markup()
                } else {
                    Ok(Some(self.parse_element(scope)?))
                }
            }
            Some(_) => {
                let start = self.pos;
                while let Some(byte) = self.peek() {
                    if byte == b'<' {
                        break;
                    }
                    self.pos += 1;
                }
                let raw = String::from_utf8_lossy(&self.text[start..self.pos]).into_owned();
                let value = self.decode_entities(&raw);
                if value.trim().is_empty() && self.settings.ignore_whitespace {
                    Ok(None)
                } else {
                    Ok(Some(Node::text(&value)))
                }
            }
            None => Ok(None),
        }
    }
}

/// Parse a document with exactly one root element. A bare
/// string without markup becomes a text node (matching
/// `new XML("Hello")`).
/// Parse every top-level node of a document fragment (elements,
/// text, comments, PIs, CDATA). Multiple roots are allowed; the
/// `new XML(...)` single-root selection happens in
/// [`single_root_node`].
pub fn parse_xml_nodes(input: &str, settings: &XmlSettings) -> Result<Vec<NodeRef>, XmlError> {
    let mut parser = Parser::new(input, settings.clone());
    let mut nodes = Vec::new();
    while parser.peek().is_some() {
        if let Some(node) = parser.parse_top_level(&[])? {
            nodes.push(node);
        }
        parser.skip_ws();
    }
    Ok(nodes)
}

/// The `new XML(value)` single-node selection (Ruffle
/// `globals/xml.rs`): no nodes yields an empty text node, a single
/// node is used directly, and otherwise whitespace-only text,
/// comments, PIs and CDATA are ignored while exactly one element is
/// required — anything else raises Error #1088.
pub fn single_root_node(nodes: Vec<NodeRef>) -> Result<NodeRef, XmlError> {
    let err = || {
        error(
            ERR_MARKUP_AFTER_ROOT,
            "The markup in the document following the root element must be well-formed.",
        )
    };
    match nodes.as_slice() {
        [] => Ok(Node::text("")),
        [node] => Ok(node.clone()),
        nodes => {
            let mut single_element: Option<NodeRef> = None;
            for node in nodes {
                let borrowed = node.borrow();
                match borrowed.kind {
                    NodeKind::CData | NodeKind::Comment | NodeKind::ProcessingInstruction => {}
                    NodeKind::Text => {
                        let whitespace_only = borrowed
                            .value
                            .chars()
                            .all(|c| matches!(c, '\t' | '\n' | '\r' | ' '));
                        if !whitespace_only {
                            return Err(err());
                        }
                    }
                    NodeKind::Element => {
                        if single_element.is_some() {
                            return Err(err());
                        }
                        single_element = Some(node.clone());
                    }
                    NodeKind::Attribute => return Err(err_malformed()),
                }
            }
            single_element.ok_or_else(err)
        }
    }
}

/// Parse a document into a single node, following the `new XML(...)`
/// constructor semantics (empty input becomes an empty text node;
/// multiple roots raise Error #1088).
pub fn parse_xml(input: &str, settings: &XmlSettings) -> Result<NodeRef, XmlError> {
    single_root_node(parse_xml_nodes(input, settings)?)
}

pub fn parse_xml_list(input: &str, settings: &XmlSettings) -> Result<XmlList, XmlError> {
    Ok(XmlList::from_nodes(parse_xml_nodes(input, settings)?))
}

// ---------------------------------------------------------------------------
// Serialization
// ---------------------------------------------------------------------------

/// ECMA-357 `EscapeElementValue`: escape `<`, `>`, `&` and NUL
/// in element text.
fn escape_text(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '\0' => out.push_str("&#x0;"),
            _ => out.push(ch),
        }
    }
    out
}

/// ECMA-357 `EscapeAttributeValue`: escape `"`, `<`, `&`, tab, LF,
/// CR and NUL in attribute values (`>` stays literal).
fn escape_attribute(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    for ch in value.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '"' => out.push_str("&quot;"),
            '\t' => out.push_str("&#x9;"),
            '\n' => out.push_str("&#xA;"),
            '\r' => out.push_str("&#xD;"),
            '\0' => out.push_str("&#x0;"),
            _ => out.push(ch),
        }
    }
    out
}

/// ECMA-357 `InScopeNamespaces`: walk the node and its ancestors,
/// collecting namespace declarations nearest-first. Flash dedupes
/// prefixed declarations by prefix and the default declaration by
/// URI.
pub fn in_scope_namespaces(node: &NodeRef) -> Vec<Namespace> {
    let mut result: Vec<Namespace> = Vec::new();
    let mut current = Some(node.clone());
    while let Some(current_node) = current {
        let borrowed = current_node.borrow();
        for (prefix, uri) in &borrowed.ns_declarations {
            let found = result.iter().any(|ns| {
                if prefix.is_some() {
                    ns.prefix == *prefix
                } else {
                    ns.uri == *uri
                }
            });
            if !found {
                result.push(Namespace::with_prefix(prefix.as_deref(), uri));
            }
        }
        current = borrowed.parent();
    }
    result
}

/// Whether an element has only non-element children (text, CDATA,
/// comments, PIs) — ECMA-357 `hasSimpleContent`.
pub fn has_simple_content(node: &NodeRef) -> bool {
    let borrowed = node.borrow();
    match borrowed.kind {
        NodeKind::Element => borrowed
            .children
            .iter()
            .all(|child| child.borrow().kind != NodeKind::Element),
        NodeKind::Text | NodeKind::CData | NodeKind::Attribute => true,
        NodeKind::Comment | NodeKind::ProcessingInstruction => false,
    }
}

/// Whether an element has at least one element child — ECMA-357
/// `hasComplexContent`.
pub fn has_complex_content(node: &NodeRef) -> bool {
    let borrowed = node.borrow();
    match borrowed.kind {
        NodeKind::Element => borrowed
            .children
            .iter()
            .any(|child| child.borrow().kind == NodeKind::Element),
        _ => false,
    }
}

/// Concatenate the string values of an element's simple-content
/// children, skipping comments and PIs (ECMA-357
/// `simple_content_to_string`).
pub fn simple_content_to_string(node: &NodeRef) -> String {
    let children = node.borrow().children.clone();
    let mut out = String::new();
    for child in children {
        let kind = child.borrow().kind;
        if matches!(kind, NodeKind::Comment | NodeKind::ProcessingInstruction) {
            continue;
        }
        out.push_str(&node_xml_to_string(&child, false, 2));
    }
    out
}

/// `XML.toString()` / ECMA-357 `xml_to_string`: text-like nodes
/// yield their value, elements with simple content yield the
/// concatenated text, everything else is serialized as markup.
pub fn node_xml_to_string(node: &NodeRef, pretty: bool, indent: u32) -> String {
    let kind = node.borrow().kind;
    match kind {
        NodeKind::Text | NodeKind::CData | NodeKind::Attribute => node.borrow().value.clone(),
        NodeKind::Element if has_simple_content(node) => simple_content_to_string(node),
        _ => node_to_xml_string_indent(node, pretty, indent),
    }
}

/// Serialize one node. `pretty` inserts newlines/indentation
/// between element children (two spaces per level by default).
pub fn node_to_xml_string(node: &NodeRef, pretty: bool) -> String {
    node_to_xml_string_indent(node, pretty, 2)
}

pub fn node_to_xml_string_indent(node: &NodeRef, pretty: bool, indent: u32) -> String {
    let pretty = if pretty { Some((0usize, indent)) } else { None };
    let mut out = String::new();
    write_node_into(node, &mut out, &[], pretty);
    out
}

fn ns_covered(ancestors: &[Namespace], declarations: &[Namespace], ns: &Namespace) -> bool {
    ancestors
        .iter()
        .chain(declarations.iter())
        .any(|ancestor| ancestor.uri == ns.uri)
}

/// ECMA-357 `ToXMLString` (10.2.1): namespace declarations are
/// recomputed from the in-scope namespaces, skipping any already
/// declared by an ancestor, and name prefixes are resolved against
/// the in-scope declarations.
fn write_node_into(
    node: &NodeRef,
    out: &mut String,
    ancestors: &[Namespace],
    pretty: Option<(usize, u32)>,
) {
    let scope = in_scope_namespaces(node);
    let borrowed = node.borrow();
    if let Some((indent_level, _)) = pretty {
        for _ in 0..indent_level {
            out.push(' ');
        }
    }
    match borrowed.kind {
        NodeKind::Text => out.push_str(&escape_text(&borrowed.value)),
        NodeKind::CData => {
            out.push_str("<![CDATA[");
            out.push_str(&borrowed.value);
            out.push_str("]]>");
        }
        NodeKind::Comment => {
            out.push_str("<!--");
            out.push_str(&borrowed.value);
            out.push_str("-->");
        }
        NodeKind::ProcessingInstruction => {
            let target = borrowed.pi_target.as_deref().unwrap_or("");
            out.push_str("<?");
            out.push_str(target);
            out.push(' ');
            out.push_str(&borrowed.value);
            out.push_str("?>");
        }
        NodeKind::Attribute => out.push_str(&escape_attribute(&borrowed.value)),
        NodeKind::Element => {
            let mut declarations: Vec<Namespace> = Vec::new();
            for ns in scope {
                if !ancestors.contains(&ns) {
                    declarations.push(ns);
                }
            }
            let node_ns = borrowed.namespace();
            if let Some(ns) = &node_ns {
                if !ns_covered(ancestors, &declarations, ns) {
                    declarations.push(ns.clone());
                }
            }
            let attributes = borrowed.attributes.clone();
            for attribute in &attributes {
                if let Some(ns) = attribute.borrow().namespace() {
                    if !ns_covered(ancestors, &declarations, &ns) {
                        declarations.push(ns);
                    }
                }
            }
            let prefix_of = |ns: &Namespace| -> Option<String> {
                ancestors
                    .iter()
                    .chain(declarations.iter())
                    .find(|candidate| candidate.uri == ns.uri)
                    .and_then(|candidate| candidate.prefix.clone())
                    .filter(|prefix| !prefix.is_empty())
            };
            let local = borrowed.local_name().unwrap_or("").to_string();
            out.push('<');
            if let Some(ns) = &node_ns {
                if let Some(prefix) = prefix_of(ns) {
                    out.push_str(&prefix);
                    out.push(':');
                }
            }
            out.push_str(&local);
            for attribute in &attributes {
                let attribute = attribute.borrow();
                out.push(' ');
                if let Some(ns) = attribute.namespace() {
                    if let Some(prefix) = prefix_of(&ns) {
                        out.push_str(&prefix);
                        out.push(':');
                    }
                }
                out.push_str(attribute.local_name().unwrap_or(""));
                out.push_str("=\"");
                out.push_str(&escape_attribute(&attribute.value));
                out.push('"');
            }
            for ns in &declarations {
                out.push_str(" xmlns");
                if let Some(prefix) = ns.prefix.as_deref().filter(|prefix| !prefix.is_empty()) {
                    out.push(':');
                    out.push_str(prefix);
                }
                out.push_str("=\"");
                out.push_str(&escape_attribute(&ns.uri));
                out.push('"');
            }
            if borrowed.children.is_empty() {
                out.push_str("/>");
                return;
            }
            out.push('>');
            let children = borrowed.children.clone();
            drop(borrowed);
            let indent_children = children.len() > 1
                || (children.len() == 1 && !is_text_like(children[0].borrow().kind));
            let child_pretty = match pretty {
                Some((indent_level, indent)) if indent_children => {
                    Some((indent_level + indent as usize, indent))
                }
                _ => None,
            };
            let mut all_namespaces = ancestors.to_vec();
            all_namespaces.extend_from_slice(&declarations);
            for child in &children {
                if pretty.is_some() && indent_children {
                    out.push('\n');
                }
                write_node_into(child, out, &all_namespaces, child_pretty);
            }
            if let Some((indent_level, _)) = pretty {
                if indent_children {
                    out.push('\n');
                    for _ in 0..indent_level {
                        out.push(' ');
                    }
                }
            }
            out.push_str("</");
            if let Some(ns) = &node_ns {
                if let Some(prefix) = prefix_of(ns) {
                    out.push_str(&prefix);
                    out.push(':');
                }
            }
            out.push_str(&local);
            out.push('>');
        }
    }
}

// ---------------------------------------------------------------------------
// Querying
// ---------------------------------------------------------------------------

/// Resolve a query name string against the namespace scope of
/// `context`. Returns `None` for wildcards (`*`, `@*`).
pub fn resolve_query_name(context: &NodeRef, query: &str) -> Option<QName> {
    if query == "*" || query == "@*" {
        return None;
    }
    let raw = query.strip_prefix('@').unwrap_or(query);
    if let Some((prefix, local)) = raw.split_once(':') {
        // Walk up through parents collecting declarations.
        let mut scope: Vec<(Option<String>, String)> = Vec::new();
        let mut current = Some(context.clone());
        while let Some(node) = current {
            let borrowed = node.borrow();
            scope.extend(borrowed.ns_declarations.iter().cloned());
            current = borrowed.parent();
        }
        scope.reverse();
        let uri = scope
            .iter()
            .rev()
            .find(|(p, _)| p.as_deref() == Some(prefix))
            .map(|(_, uri)| uri.clone());
        Some(QName::with_prefix(uri.as_deref(), local, Some(prefix)))
    } else {
        Some(QName::new(None, raw))
    }
}

fn name_matches(node_name: &QName, query: &QName, explicit_use_namespace: bool) -> bool {
    if explicit_use_namespace {
        node_name.matches(query)
    } else {
        node_name.local_name == query.local_name
    }
}

fn is_text_like(kind: NodeKind) -> bool {
    matches!(kind, NodeKind::Text | NodeKind::CData)
}

/// `XmlList`: an ordered list of nodes.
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

    pub fn to_string(&self) -> String {
        if self.has_simple_content() {
            // Concatenate each item's string value, skipping
            // comments and PIs (ECMA-357 simple content).
            let mut out = String::new();
            for node in &self.0 {
                let kind = node.borrow().kind;
                if matches!(kind, NodeKind::Comment | NodeKind::ProcessingInstruction) {
                    continue;
                }
                out.push_str(&node_xml_to_string(node, false, 2));
            }
            out
        } else {
            self.0
                .iter()
                .map(|node| node_to_xml_string(node, false))
                .collect::<Vec<_>>()
                .join("\n")
        }
    }

    /// ECMA-357 list simple-content rule: an empty list or a single
    /// item with simple content is simple; otherwise every item must
    /// be a non-element.
    pub fn has_simple_content(&self) -> bool {
        match self.0.as_slice() {
            [] => true,
            [child] => has_simple_content(child),
            children => children
                .iter()
                .all(|child| child.borrow().kind != NodeKind::Element),
        }
    }

    pub fn has_complex_content(&self) -> bool {
        match self.0.as_slice() {
            [] => false,
            [child] => has_complex_content(child),
            children => children
                .iter()
                .any(|child| child.borrow().kind == NodeKind::Element),
        }
    }

    pub fn to_xml_string(&self, pretty: bool) -> String {
        self.0
            .iter()
            .map(|node| node_to_xml_string(node, pretty))
            .collect::<Vec<_>>()
            .join("\n")
    }

    /// Keep only nodes satisfying `predicate`.
    pub fn filter(&self, predicate: impl Fn(&NodeRef) -> bool) -> XmlList {
        XmlList(
            self.0
                .iter()
                .filter(|node| predicate(node))
                .cloned()
                .collect(),
        )
    }

    /// String search over the concatenated text of the list
    /// (ECMA-357 `XMLList.indexOf(String)` semantics).
    pub fn index_of(&self, needle: &str) -> i32 {
        let haystack = self.text_value();
        haystack.find(needle).map(|index| index as i32).unwrap_or(-1)
    }

    /// `XMLList.contains(value)`: true when any item is
    /// abstract-equal to `value` (ECMA-357 13.4.4.??).
    pub fn contains_value(&self, value: &XmlValue) -> bool {
        self.0.iter().any(|node| node_abstract_eq(node, value))
    }

    /// String-argument convenience wrapper around
    /// [`XmlList::contains_value`].
    pub fn contains(&self, needle: &str) -> bool {
        self.contains_value(&XmlValue::Str(needle.to_string()))
    }

    /// Concatenated direct text/CDATA content of all nodes
    /// (ECMA-357 `text()` semantics: no recursion into child
    /// elements).
    pub fn text_value(&self) -> String {
        let mut out = String::new();
        for node in &self.0 {
            match node.borrow().kind {
                NodeKind::Text | NodeKind::CData | NodeKind::Attribute => {
                    out.push_str(&node.borrow().value);
                }
                NodeKind::Element => {
                    for child in node.borrow().children.clone() {
                        if is_text_like(child.borrow().kind) {
                            out.push_str(&child.borrow().value);
                        }
                    }
                }
                _ => {}
            }
        }
        out
    }

    /// `text()` — the text/CDATA nodes of each element in the list.
    pub fn text(&self) -> XmlList {
        let mut out = Vec::new();
        for node in &self.0 {
            for child in node.borrow().children.clone() {
                if is_text_like(child.borrow().kind) {
                    out.push(child);
                }
            }
        }
        XmlList(out)
    }

    /// `children()` — all children of each node in the list
    /// (elements, text, CDATA, comments and PIs).
    pub fn children(&self) -> XmlList {
        let mut out = Vec::new();
        for node in &self.0 {
            out.extend(node.borrow().children.clone());
        }
        XmlList(out)
    }

    /// `child(name)` — child elements (or attributes for
    /// `@name`) matching `name`, or all children for `*` / `@*`.
    pub fn child(&self, query: &str) -> XmlList {
        if let Some(name) = query.strip_prefix('@') {
            return self.attributes_by_name(name);
        }
        let mut out = Vec::new();
        for node in &self.0 {
            let children = node.borrow().children.clone();
            for child in children {
                let (kind, child_name) = {
                    let child_node = child.borrow();
                    (child_node.kind, child_node.name.clone())
                };
                if kind != NodeKind::Element {
                    continue;
                }
                if query == "*" {
                    out.push(child);
                } else if let Some(qname) = resolve_query_name(node, query) {
                    if let Some(child_name) = &child_name {
                        if name_matches(child_name, &qname, false) {
                            out.push(child);
                        }
                    }
                }
            }
        }
        XmlList(out)
    }

    fn attributes_by_name(&self, query: &str) -> XmlList {
        let mut out = Vec::new();
        for node in &self.0 {
            let attributes = node.borrow().attributes.clone();
            for attribute in attributes {
                let attr_name = attribute.borrow().name.clone();
                if query == "*" {
                    out.push(attribute);
                } else if let Some(qname) = resolve_query_name(node, query) {
                    if let Some(attr_name) = &attr_name {
                        if name_matches(attr_name, &qname, false) {
                            out.push(attribute);
                        }
                    }
                }
            }
        }
        XmlList(out)
    }

    /// `attributes()` — all attributes of all nodes in the list.
    pub fn attributes(&self) -> XmlList {
        let mut out = Vec::new();
        for node in &self.0 {
            out.extend(node.borrow().attributes.clone());
        }
        XmlList(out)
    }

    /// `attribute(name)` — attributes matching `name`.
    pub fn attribute(&self, query: &str) -> XmlList {
        self.attributes_by_name(query.strip_prefix('@').unwrap_or(query))
    }

    /// `descendants(name)` — all descendant elements (depth-first
    /// document order), excluding the nodes themselves. `None`
    /// or `*` matches every element; `@name` / `@*` matches
    /// descendant attributes.
    pub fn descendants(&self, query: Option<&str>) -> XmlList {
        let mut out = Vec::new();
        for node in &self.0 {
            collect_descendants(node, query, &mut out);
        }
        XmlList(out)
    }

    /// Alias for `descendants` (ECMA-357 `elements()`).
    pub fn elements(&self, query: Option<&str>) -> XmlList {
        self.descendants(query)
    }

    /// `..name` descendant operator: all descendants matching
    /// `name` (element, attribute, or `*` / `@*`).
    pub fn descendants_operator(&self, query: &str) -> XmlList {
        if query.starts_with('@') {
            self.descendants(Some(query))
        } else {
            self.descendants(Some(query))
        }
    }

    /// `normalize()` — merge adjacent text nodes and drop empty
    /// text nodes, recursively, on every node in the list.
    pub fn normalize(&self) {
        for node in &self.0 {
            normalize_node(node);
        }
    }

    /// Whether any node in the list has a child element or
    /// attribute with the given local name.
    pub fn has_property(&self, name: &str) -> bool {
        self.child(name).len() > 0 || self.attributes_by_name(name).len() > 0
    }

    /// Deep-copy every node in the list.
    pub fn copy(&self) -> XmlList {
        XmlList(self.0.iter().map(|node| deep_copy(node)).collect())
    }
}

fn collect_descendants(node: &NodeRef, query: Option<&str>, out: &mut Vec<NodeRef>) {
    // Document order: an element's attributes precede its children.
    if let Some(query) = query {
        if query.starts_with('@') {
            let name = &query[1..];
            for attribute in node.borrow().attributes.clone() {
                let attr_name = attribute.borrow().name.clone();
                if name == "*" {
                    out.push(attribute);
                } else if let Some(qname) = resolve_query_name(node, name) {
                    if let Some(attr_name) = &attr_name {
                        if name_matches(attr_name, &qname, false) {
                            out.push(attribute);
                        }
                    }
                }
            }
        }
    }
    let children = node.borrow().children.clone();
    for child in children {
        if child.borrow().kind != NodeKind::Element {
            continue;
        }
        let include = match query {
            None | Some("*") => true,
            Some(q) if !q.starts_with('@') => resolve_query_name(node, q)
                .and_then(|qname| {
                    child.borrow().name.as_ref().map(|name| name_matches(name, &qname, false))
                })
                .unwrap_or(false),
            Some(_) => false,
        };
        if include {
            out.push(child.clone());
        }
        collect_descendants(&child, query, out);
    }
}

fn normalize_node(node: &NodeRef) {
    let children: Vec<NodeRef> = {
        let borrowed = node.borrow();
        if borrowed.kind == NodeKind::Element {
            borrowed.children.clone()
        } else {
            return;
        }
    };
    // ECMA-357 9.1.1.8 [[Normalize]]: recurse into element
    // children, merge runs of adjacent text/CDATA nodes, and drop
    // whitespace-only text nodes (avmplus behaviour). Removed
    // nodes are detached from the parent.
    let mut index = 0;
    let mut children = children;
    while index < children.len() {
        let child = children[index].clone();
        let kind = child.borrow().kind;
        if kind == NodeKind::Element {
            normalize_node(&child);
            index += 1;
        } else if is_text_like(kind) {
            while index + 1 < children.len() && is_text_like(children[index + 1].borrow().kind) {
                let next = children.remove(index + 1);
                let next_value = next.borrow().value.clone();
                next.borrow_mut().parent = None;
                let mut current = child.borrow_mut();
                current.value.push_str(&next_value);
            }
            let whitespace_only = child
                .borrow()
                .value
                .chars()
                .all(|c| matches!(c, '\t' | '\n' | '\r' | ' '));
            if whitespace_only {
                children.remove(index);
                child.borrow_mut().parent = None;
            } else {
                index += 1;
            }
        } else {
            index += 1;
        }
    }
    node.borrow_mut().children = children;
}

pub fn deep_copy(node: &NodeRef) -> NodeRef {
    let borrowed = node.borrow();
    let copy = Node {
        kind: borrowed.kind,
        name: borrowed.name.clone(),
        value: borrowed.value.clone(),
        pi_target: borrowed.pi_target.clone(),
        ns_declarations: borrowed.ns_declarations.clone(),
        ..Default::default()
    };
    let copy = NodeRef::new(RefCell::new(copy));
    for attribute in &borrowed.attributes {
        attach_attribute(&copy, deep_copy(attribute));
    }
    for child in &borrowed.children {
        attach(&copy, deep_copy(child));
    }
    copy
}

/// Query entry points on a single node (the `XML` view).
#[derive(Clone, Debug)]
pub struct Xml {
    pub node: NodeRef,
    pub settings: XmlSettings,
}

impl Xml {
    pub fn from_node(node: NodeRef, settings: XmlSettings) -> Xml {
        Xml { node, settings }
    }

    pub fn parse(input: &str) -> Result<Xml, XmlError> {
        let settings = XmlSettings::flash_defaults();
        Ok(Xml {
            node: parse_xml(input, &settings)?,
            settings,
        })
    }

    pub fn parse_with_settings(input: &str, settings: XmlSettings) -> Result<Xml, XmlError> {
        Ok(Xml {
            node: parse_xml(input, &settings)?,
            settings,
        })
    }

    pub fn as_list(&self) -> XmlList {
        XmlList::from_nodes(vec![self.node.clone()])
    }

    pub fn child(&self, query: &str) -> XmlList {
        self.as_list().child(query)
    }

    pub fn children(&self) -> XmlList {
        self.as_list().children()
    }

    pub fn descendants(&self, query: Option<&str>) -> XmlList {
        self.as_list().descendants(query)
    }

    pub fn elements(&self, query: Option<&str>) -> XmlList {
        self.as_list().elements(query)
    }

    pub fn attribute(&self, query: &str) -> XmlList {
        self.as_list().attribute(query)
    }

    pub fn attributes(&self) -> XmlList {
        self.as_list().attributes()
    }

    pub fn text(&self) -> XmlList {
        self.as_list().text()
    }

    pub fn text_value(&self) -> String {
        self.as_list().text_value()
    }

    pub fn name(&self) -> Option<String> {
        self.node.borrow().qualified_name()
    }

    pub fn local_name(&self) -> Option<String> {
        self.node.borrow().local_name().map(|name| name.to_string())
    }

    pub fn namespace(&self) -> Option<Namespace> {
        self.node.borrow().namespace()
    }

    pub fn node_kind(&self) -> NodeKind {
        self.node.borrow().kind
    }

    pub fn parent(&self) -> Option<Xml> {
        self.node.borrow().parent().map(|parent| Xml {
            node: parent,
            settings: self.settings.clone(),
        })
    }

    pub fn to_xml_string(&self) -> String {
        node_to_xml_string_indent(&self.node, self.settings.pretty_printing, self.settings.pretty_indent)
    }

    pub fn to_string(&self) -> String {
        node_xml_to_string(&self.node, self.settings.pretty_printing, self.settings.pretty_indent)
    }

    pub fn append_child(&self, child: NodeRef) {
        attach(&self.node, child);
    }

    pub fn set_attribute(&self, name: &str, value: &str) {
        let qname = resolve_query_name(&self.node, name)
            .unwrap_or_else(|| QName::new(None, name));
        let borrowed = self.node.borrow_mut();
        for attribute in &borrowed.attributes {
            if attribute.borrow().name.as_ref().map(|n| n.matches(&qname)).unwrap_or(false) {
                attribute.borrow_mut().value = value.to_string();
                return;
            }
        }
        drop(borrowed);
        attach_attribute(&self.node, Node::attribute(qname, value));
    }

    pub fn remove_child(&self, child: &NodeRef) {
        self.node
            .borrow_mut()
            .children
            .retain(|existing| !Rc::ptr_eq(existing, child));
    }

    pub fn normalize(&self) {
        normalize_node(&self.node);
    }

    pub fn copy(&self) -> Xml {
        Xml {
            node: deep_copy(&self.node),
            settings: self.settings.clone(),
        }
    }

    pub fn has_property(&self, name: &str) -> bool {
        self.as_list().has_property(name)
    }
}

// ---------------------------------------------------------------------------
// E4X values, mutation, properties, equality and constructors
// ---------------------------------------------------------------------------

/// A host-facing E4X value: an XML node, an XMLList, or a
/// primitive/object coercible to a string.
#[derive(Clone, Debug)]
pub enum XmlValue {
    Node(NodeRef),
    List(XmlList),
    Str(String),
    Num(f64),
    Bool(bool),
    Null,
    Undefined,
    /// An object with a known `toString()` result (e.g. a ByteArray's
    /// UTF-8 bytes). `None` models an object that cannot be
    /// converted and raises Error #1050.
    Other(Option<String>),
}

impl XmlValue {
    pub fn str(value: &str) -> XmlValue {
        XmlValue::Str(value.to_string())
    }

    pub fn is_xml(&self) -> bool {
        matches!(self, XmlValue::Node(_) | XmlValue::List(_))
    }

    /// ECMA-357 `ToString` for E4X values.
    pub fn to_xml_string(&self, settings: &XmlSettings) -> String {
        match self {
            XmlValue::Node(node) => {
                node_xml_to_string(node, settings.pretty_printing, settings.pretty_indent)
            }
            XmlValue::List(list) => list.to_string(),
            XmlValue::Str(string) => string.clone(),
            XmlValue::Num(number) => flash_number_to_string(*number),
            XmlValue::Bool(boolean) => {
                if *boolean { "true".to_string() } else { "false".to_string() }
            }
            XmlValue::Null => "null".to_string(),
            XmlValue::Undefined => "undefined".to_string(),
            XmlValue::Other(Some(string)) => string.clone(),
            XmlValue::Other(None) => String::new(),
        }
    }
}

/// Minimal ECMA-357 number-to-string conversion. Integers print
/// without a decimal point; non-finite values use the Flash spellings.
pub fn flash_number_to_string(number: f64) -> String {
    if number.is_nan() {
        return "NaN".to_string();
    }
    if number == f64::INFINITY {
        return "Infinity".to_string();
    }
    if number == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    if number == 0.0 {
        return "0".to_string();
    }
    if number.fract() == 0.0 && number.abs() < 1e21 {
        return format!("{number:.0}");
    }
    format!("{number}")
}

/// avmplus `is_xml_name`, approximated with Unicode alphabetic /
/// alphanumeric classes instead of the XML 1.0 (2004) Letter, Digit,
/// CombiningChar and Extender tables.
pub fn is_xml_name(name: &str) -> bool {
    let mut chars = name.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if first != '_' && !first.is_alphabetic() {
        return false;
    }
    chars.all(|c| c == '.' || c == '-' || c == '_' || c.is_alphanumeric())
}

/// `E4XNode::parse`: convert a value to the list of nodes obtained
/// by parsing its string form. Null/Undefined parse as the empty
/// string; XML nodes and lists are re-serialized through
/// `toXMLString` and re-parsed (so constructors copy).
pub fn parse_value_nodes(value: &XmlValue, settings: &XmlSettings) -> Result<Vec<NodeRef>, XmlError> {
    let string = match value {
        XmlValue::Null | XmlValue::Undefined => String::new(),
        XmlValue::Node(node) => {
            node_to_xml_string_indent(node, settings.pretty_printing, settings.pretty_indent)
        }
        XmlValue::List(list) => {
            list.to_xml_string_indent(settings.pretty_printing, settings.pretty_indent)
        }
        XmlValue::Other(None) => {
            return Err(error(
                ERR_CANNOT_CONVERT,
                "Cannot convert Object to primitive.",
            ));
        }
        other => other.to_xml_string(settings),
    };
    parse_xml_nodes(&string, settings)
}

/// `new XML(value)`.
pub fn xml_new(value: &XmlValue, settings: &XmlSettings) -> Result<NodeRef, XmlError> {
    if let XmlValue::List(list) = value {
        if list.len() != 1 {
            return Err(error(
                ERR_MARKUP_AFTER_ROOT,
                "The markup in the document following the root element must be well-formed.",
            ));
        }
    }
    single_root_node(parse_value_nodes(value, settings)?)
}

/// `XML(value)` without `new`: nodes and single-item lists keep
/// their identity; everything else goes through the constructor.
pub fn xml_cast(value: &XmlValue, settings: &XmlSettings) -> Result<NodeRef, XmlError> {
    match value {
        XmlValue::Node(node) => Ok(node.clone()),
        XmlValue::List(list) if list.len() == 1 => Ok(list.get(0).expect("length checked")),
        XmlValue::List(_) => Err(error(
            ERR_MARKUP_AFTER_ROOT,
            "The markup in the document following the root element must be well-formed.",
        )),
        other => xml_new(other, settings),
    }
}

/// `new XMLList(value)`: an XML node becomes a shared single-item
/// list; everything else is parsed.
pub fn xml_list_new(value: &XmlValue, settings: &XmlSettings) -> Result<XmlList, XmlError> {
    if let XmlValue::Node(node) = value {
        return Ok(XmlList::from_nodes(vec![node.clone()]));
    }
    Ok(XmlList::from_nodes(parse_value_nodes(value, settings)?))
}

/// `XMLList(value)` without `new`: a list keeps its identity.
pub fn xml_list_cast(value: &XmlValue, settings: &XmlSettings) -> Result<XmlList, XmlError> {
    match value {
        XmlValue::List(list) => Ok(list.clone()),
        other => xml_list_new(other, settings),
    }
}

/// The `+` operator on XML/XMLList operands: a new XMLList of deep
/// copies of the left items followed by the right items.
pub fn xml_add(left: &XmlValue, right: &XmlValue) -> XmlList {
    let mut items: Vec<NodeRef> = Vec::new();
    for value in [left, right] {
        match value {
            XmlValue::Node(node) => items.push(deep_copy(node)),
            XmlValue::List(list) => items.extend(list.0.iter().map(deep_copy)),
            other => items.push(Node::text(&other.to_xml_string(&XmlSettings::compact()))),
        }
    }
    XmlList::from_nodes(items)
}

/// Detach a node from its parent (child or attribute list).
pub fn detach(node: &NodeRef) {
    if let Some(parent) = node.borrow().parent() {
        let mut borrowed = parent.borrow_mut();
        borrowed.children.retain(|child| !Rc::ptr_eq(child, node));
        borrowed.attributes.retain(|attribute| !Rc::ptr_eq(attribute, node));
    }
    node.borrow_mut().parent = None;
}

fn clear_children(node: &NodeRef) {
    let children = std::mem::take(&mut node.borrow_mut().children);
    for child in children {
        child.borrow_mut().parent = None;
    }
}

/// Insert `child` into `parent` at `index`. With
/// `move_semantics == false` (SWF version <= 20, corpus
/// `xml_appendchild_swf_v21`) a deep copy is inserted instead of
/// moving the node. Returns the inserted node.
pub fn insert_child_at(
    parent: &NodeRef,
    index: usize,
    child: &NodeRef,
    move_semantics: bool,
) -> NodeRef {
    let child = if move_semantics {
        detach(child);
        child.clone()
    } else {
        deep_copy(child)
    };
    let index = index.min(parent.borrow().children.len());
    child.borrow_mut().parent = Some(Rc::downgrade(parent));
    parent.borrow_mut().children.insert(index, child.clone());
    child
}

pub fn append_child_node(parent: &NodeRef, child: &NodeRef, move_semantics: bool) -> NodeRef {
    let length = parent.borrow().children.len();
    insert_child_at(parent, length, child, move_semantics)
}

pub fn prepend_child_node(parent: &NodeRef, child: &NodeRef, move_semantics: bool) -> NodeRef {
    insert_child_at(parent, 0, child, move_semantics)
}

