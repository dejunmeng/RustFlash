/// `appendChild(value)`: values are converted through `ToXML`
/// (strings are parsed; nodes and lists are inserted directly);
/// SWF <= 20 copies instead of moving.
pub fn append_child_value(
    parent: &NodeRef,
    value: &XmlValue,
    settings: &XmlSettings,
    move_semantics: bool,
) -> Result<NodeRef, XmlError> {
    let nodes = value_nodes_for_insert(value, settings)?;
    let mut last = parent.clone();
    for node in nodes {
        last = append_child_node(parent, &node, move_semantics);
    }
    Ok(last)
}

pub fn prepend_child_value(
    parent: &NodeRef,
    value: &XmlValue,
    settings: &XmlSettings,
    move_semantics: bool,
) -> Result<(), XmlError> {
    let nodes = value_nodes_for_insert(value, settings)?;
    for (index, node) in nodes.into_iter().enumerate() {
        insert_child_at(parent, index, &node, move_semantics);
    }
    Ok(())
}

/// Nodes to insert for a value: XML nodes and list items are used
/// directly (the insert helpers move or copy them); other values
/// are parsed from their string form.
fn value_nodes_for_insert(value: &XmlValue, settings: &XmlSettings) -> Result<Vec<NodeRef>, XmlError> {
    match value {
        XmlValue::Node(node) => Ok(vec![node.clone()]),
        XmlValue::List(list) => Ok(list.0.clone()),
        other => parse_value_nodes(other, settings),
    }
}

/// `insertChildBefore(name, value)`: insert before the first child
/// element matching `name`, or append when there is no match.
pub fn insert_child_before(
    parent: &NodeRef,
    name: &str,
    value: &XmlValue,
    settings: &XmlSettings,
    move_semantics: bool,
) -> Result<(), XmlError> {
    insert_child_relative(parent, name, value, settings, move_semantics, false)
}

/// `insertChildAfter(name, value)`.
pub fn insert_child_after(
    parent: &NodeRef,
    name: &str,
    value: &XmlValue,
    settings: &XmlSettings,
    move_semantics: bool,
) -> Result<(), XmlError> {
    insert_child_relative(parent, name, value, settings, move_semantics, true)
}

fn insert_child_relative(
    parent: &NodeRef,
    name: &str,
    value: &XmlValue,
    settings: &XmlSettings,
    move_semantics: bool,
    after: bool,
) -> Result<(), XmlError> {
    let query = resolve_query_name(parent, name).unwrap_or_else(|| QName::new(None, name));
    let position = parent.borrow().children.iter().position(|child| {
        let borrowed = child.borrow();
        borrowed.kind == NodeKind::Element
            && borrowed
                .name
                .as_ref()
                .map(|child_name| name_matches(child_name, &query, false))
                .unwrap_or(false)
    });
    let nodes = value_nodes_for_insert(value, settings)?;
    let base = match position {
        Some(index) => index + usize::from(after),
        None => parent.borrow().children.len(),
    };
    for (offset, node) in nodes.into_iter().enumerate() {
        insert_child_at(parent, base + offset, &node, move_semantics);
    }
    Ok(())
}

/// `removeChild(name)`: remove the first matching child element (or,
/// for `@name`, the matching attribute) and detach it.
pub fn remove_child(parent: &NodeRef, name: &str) -> bool {
    if let Some(attribute_name) = name.strip_prefix('@') {
        let query = resolve_query_name(parent, attribute_name)
            .unwrap_or_else(|| QName::new(None, attribute_name));
        let position = parent.borrow().attributes.iter().position(|attribute| {
            attribute
                .borrow()
                .name
                .as_ref()
                .map(|attr_name| name_matches(attr_name, &query, false))
                .unwrap_or(false)
        });
        if let Some(index) = position {
            let removed = parent.borrow_mut().attributes.remove(index);
            removed.borrow_mut().parent = None;
            return true;
        }
        return false;
    }
    let query = resolve_query_name(parent, name).unwrap_or_else(|| QName::new(None, name));
    let position = parent.borrow().children.iter().position(|child| {
        let borrowed = child.borrow();
        borrowed.kind == NodeKind::Element
            && borrowed
                .name
                .as_ref()
                .map(|child_name| name_matches(child_name, &query, false))
                .unwrap_or(false)
    });
    if let Some(index) = position {
        let removed = parent.borrow_mut().children.remove(index);
        removed.borrow_mut().parent = None;
        return true;
    }
    false
}

/// ECMA-357 [[AddInScopeNamespace]]: elements only. A declaration
/// with the same prefix (or the default declaration) but a different
/// URI is replaced.
pub fn add_in_scope_namespace(node: &NodeRef, ns: &Namespace) {
    let mut borrowed = node.borrow_mut();
    if borrowed.kind != NodeKind::Element {
        return;
    }
    match &ns.prefix {
        None => {
            if let Some(position) = borrowed
                .ns_declarations
                .iter()
                .position(|(prefix, _)| prefix.is_none())
            {
                if borrowed.ns_declarations[position].1 != ns.uri {
                    borrowed.ns_declarations.remove(position);
                }
            }
            borrowed
                .ns_declarations
                .push((None, ns.uri.clone()));
        }
        Some(prefix) => {
            if prefix.is_empty()
                && borrowed
                    .namespace()
                    .map(|current| current.uri.is_empty())
                    .unwrap_or(true)
            {
                return;
            }
            if let Some(position) = borrowed
                .ns_declarations
                .iter()
                .position(|(current, _)| current.as_deref() == Some(prefix.as_str()))
            {
                if borrowed.ns_declarations[position].1 != ns.uri {
                    borrowed.ns_declarations.remove(position);
                }
            }
            borrowed
                .ns_declarations
                .push((Some(prefix.clone()), ns.uri.clone()));
        }
    }
}

/// `setName(name)`: text, CDATA and comment nodes are no-ops; PIs
/// get an empty namespace; invalid names raise Error #1117;
/// namespaced elements and attributes gain an in-scope declaration.
pub fn node_set_name(node: &NodeRef, new_name: &QName) -> Result<(), XmlError> {
    let kind = node.borrow().kind;
    if matches!(kind, NodeKind::Text | NodeKind::CData | NodeKind::Comment) {
        return Ok(());
    }
    if !is_xml_name(&new_name.local_name) {
        return Err(error(
            ERR_INVALID_XML_NAME,
            format!("Invalid XML name: {}.", new_name.local_name),
        ));
    }
    let ns = if kind == NodeKind::ProcessingInstruction {
        None
    } else {
        new_name.uri.as_ref().filter(|uri| !uri.is_empty()).map(|uri| Namespace {
            uri: uri.clone(),
            prefix: new_name.prefix.clone(),
        })
    };
    {
        let mut borrowed = node.borrow_mut();
        borrowed.name = Some(QName {
            uri: ns.as_ref().map(|ns| ns.uri.clone()),
            local_name: new_name.local_name.clone(),
            prefix: ns.as_ref().and_then(|ns| ns.prefix.clone()),
        });
    }
    if let Some(ns) = ns {
        if kind == NodeKind::Attribute {
            if let Some(parent) = node.borrow().parent() {
                add_in_scope_namespace(&parent, &ns);
            }
        } else if kind == NodeKind::Element {
            add_in_scope_namespace(node, &ns);
        }
    }
    Ok(())
}

pub fn node_name(node: &NodeRef) -> Option<QName> {
    node.borrow().name.clone()
}

pub fn node_local_name(node: &NodeRef) -> Option<String> {
    node.borrow().local_name().map(|name| name.to_string())
}

pub fn node_namespace(node: &NodeRef) -> Option<Namespace> {
    node.borrow().namespace()
}

/// The element's own `namespaceDeclarations()`.
pub fn namespace_declarations(node: &NodeRef) -> Vec<Namespace> {
    node.borrow()
        .ns_declarations
        .iter()
        .map(|(prefix, uri)| Namespace::with_prefix(prefix.as_deref(), uri))
        .collect()
}

/// Resolve a prefix through the node's in-scope namespaces.
pub fn namespace_for_prefix(node: &NodeRef, prefix: &str) -> Option<Namespace> {
    in_scope_namespaces(node)
        .into_iter()
        .find(|ns| ns.prefix.as_deref() == Some(prefix))
}

/// `childIndex()`: the node's index among its parent's children,
/// or -1 for roots and attributes.
pub fn node_child_index(node: &NodeRef) -> i64 {
    let parent = node.borrow().parent();
    let Some(parent) = parent else {
        return -1;
    };
    if node.borrow().kind == NodeKind::Attribute {
        return -1;
    }
    let index = parent
        .borrow()
        .children
        .iter()
        .position(|child| Rc::ptr_eq(child, node))
        .map(|index| index as i64)
        .unwrap_or(-1);
    index
}

/// `parent()`.
pub fn node_parent(node: &NodeRef) -> Option<NodeRef> {
    node.borrow().parent()
}

/// `xml.name = value` (ECMA-357 [[Put]] with an element name):
/// non-element targets and invalid names are no-ops. Primitive
/// values replace the matching child's content with text; XML and
/// XMLList values replace the matching child with deep copies.
pub fn node_set_children(
    parent: &NodeRef,
    name: &QName,
    value: &XmlValue,
    settings: &XmlSettings,
) -> Result<(), XmlError> {
    if parent.borrow().kind != NodeKind::Element || !is_xml_name(&name.local_name) {
        return Ok(());
    }
    let existing = parent.borrow().children.iter().position(|child| {
        let borrowed = child.borrow();
        borrowed.kind == NodeKind::Element
            && borrowed
                .name
                .as_ref()
                .map(|child_name| child_name.matches(name))
                .unwrap_or(false)
    });
    match value {
        XmlValue::Node(node) => {
            // Replace the matching child with a deep copy of the
            // value, or append the copy when there is no match.
            let copy = deep_copy(node);
            match existing {
                Some(index) => {
                    let removed = parent.borrow_mut().children.remove(index);
                    removed.borrow_mut().parent = None;
                    copy.borrow_mut().parent = Some(Rc::downgrade(parent));
                    parent.borrow_mut().children.insert(index, copy);
                }
                None => attach(parent, copy),
            }
        }
        XmlValue::List(list) => {
            let copies: Vec<NodeRef> = list.0.iter().map(deep_copy).collect();
            match existing {
                Some(index) => {
                    let removed = parent.borrow_mut().children.remove(index);
                    removed.borrow_mut().parent = None;
                    for (offset, copy) in copies.into_iter().enumerate() {
                        copy.borrow_mut().parent = Some(Rc::downgrade(parent));
                        parent.borrow_mut().children.insert(index + offset, copy);
                    }
                }
                None => {
                    for copy in copies {
                        attach(parent, copy);
                    }
                }
            }
        }
        primitive => {
            // Ensure the child element exists, clear its content and
            // set the primitive's string form as its text.
            let target = match existing {
                Some(index) => parent.borrow().children[index].clone(),
                None => {
                    let child = Node::element(name.clone());
                    attach(parent, child.clone());
                    child
                }
            };
            clear_children(&target);
            let text = primitive.to_xml_string(settings);
            if !text.is_empty() {
                attach(&target, Node::text(&text));
            }
        }
    }
    Ok(())
}

/// `xml.@name = value`: the value is coerced to a string (lists
/// join their items with a single space) and the matching attribute
/// is updated in place or appended.
pub fn node_set_attribute(
    parent: &NodeRef,
    name: &QName,
    value: &XmlValue,
    settings: &XmlSettings,
) -> Result<(), XmlError> {
    if parent.borrow().kind != NodeKind::Element {
        return Ok(());
    }
    let text = match value {
        XmlValue::List(list) => list
            .0
            .iter()
            .map(|node| {
                node_xml_to_string(node, settings.pretty_printing, settings.pretty_indent)
            })
            .collect::<Vec<_>>()
            .join(" "),
        other => other.to_xml_string(settings),
    };
    let matching: Vec<usize> = parent
        .borrow()
        .attributes
        .iter()
        .enumerate()
        .filter(|(_, attribute)| {
            let borrowed = attribute.borrow();
            borrowed
                .name
                .as_ref()
                .map(|attr_name| {
                    attr_name.local_name == name.local_name
                        && (name.uri.is_none() || attr_name.uri == name.uri)
                })
                .unwrap_or(false)
        })
        .map(|(index, _)| index)
        .collect();
    if let Some(&first) = matching.first() {
        let attribute = parent.borrow().attributes[first].clone();
        attribute.borrow_mut().value = text;
        // Remove any additional matches, highest index first.
        for index in matching.iter().skip(1).rev() {
            let removed = parent.borrow_mut().attributes.remove(*index);
            removed.borrow_mut().parent = None;
        }
    } else {
        attach_attribute(parent, Node::attribute(name.clone(), &text));
    }
    Ok(())
}

/// `xml[name]` get: numeric `"0"` yields the node itself, `@name`
/// yields matching attributes, `*` yields all children, otherwise
/// matching child elements are returned as a list.
pub fn node_get_property(node: &NodeRef, query: &str) -> XmlList {
    if let Ok(index) = query.parse::<usize>() {
        return if index == 0 {
            XmlList::from_nodes(vec![node.clone()])
        } else {
            XmlList::new()
        };
    }
    if let Some(attribute_name) = query.strip_prefix('@') {
        if attribute_name == "*" {
            return XmlList::from_nodes(node.borrow().attributes.clone());
        }
        let resolved = resolve_query_name(node, attribute_name)
            .unwrap_or_else(|| QName::new(None, attribute_name));
        return XmlList::from_nodes(
            node.borrow()
                .attributes
                .iter()
                .filter(|attribute| {
                    attribute
                        .borrow()
                        .name
                        .as_ref()
                        .map(|attr_name| name_matches(attr_name, &resolved, false))
                        .unwrap_or(false)
                })
                .cloned()
                .collect(),
        );
    }
    if query == "*" {
        return XmlList::from_nodes(node.borrow().children.clone());
    }
    let resolved = resolve_query_name(node, query).unwrap_or_else(|| QName::new(None, query));
    XmlList::from_nodes(
        node.borrow()
            .children
            .iter()
            .filter(|child| {
                let borrowed = child.borrow();
                borrowed.kind == NodeKind::Element
                    && borrowed
                        .name
                        .as_ref()
                        .map(|child_name| name_matches(child_name, &resolved, false))
                        .unwrap_or(false)
            })
            .cloned()
            .collect(),
    )
}

/// `xml[name] = value`: indexed assignment raises Error #1087;
/// `@name` sets an attribute, anything else sets children.
pub fn node_set_property(
    node: &NodeRef,
    query: &str,
    value: &XmlValue,
    settings: &XmlSettings,
) -> Result<(), XmlError> {
    if query.parse::<usize>().is_ok() {
        return Err(error(
            ERR_INDEXED_ASSIGN,
            "Assignment to indexed XML is not allowed.",
        ));
    }
    let (attribute, raw) = match query.strip_prefix('@') {
        Some(raw) => (true, raw),
        None => (false, query),
    };
    let resolved = resolve_query_name(node, raw).unwrap_or_else(|| QName::new(None, raw));
    if attribute {
        node_set_attribute(node, &resolved, value, settings)
    } else {
        node_set_children(node, &resolved, value, settings)
    }
}

/// `delete xml[name]`: numeric names are no-ops; `@name` removes
/// matching attributes (`*` removes all); other names remove
/// matching child elements (any-name removes all children).
pub fn node_delete_property(node: &NodeRef, query: &str) -> bool {
    if query.parse::<usize>().is_ok() {
        return true;
    }
    if let Some(attribute_name) = query.strip_prefix('@') {
        let resolved = resolve_query_name(node, attribute_name)
            .unwrap_or_else(|| QName::new(None, attribute_name));
        let mut borrowed = node.borrow_mut();
        let before = borrowed.attributes.len();
        borrowed.attributes.retain(|attribute| {
            let keep = if attribute_name == "*" {
                false
            } else {
                !attribute
                    .borrow()
                    .name
                    .as_ref()
                    .map(|attr_name| name_matches(attr_name, &resolved, false))
                    .unwrap_or(false)
            };
            if !keep {
                attribute.borrow_mut().parent = None;
            }
            keep
        });
        return before != borrowed.attributes.len() || before == 0;
    }
    let mut borrowed = node.borrow_mut();
    if borrowed.kind != NodeKind::Element {
        return true;
    }
    let resolved = resolve_query_name(node, query).unwrap_or_else(|| QName::new(None, query));
    let any = query == "*";
    borrowed.children.retain(|child| {
        let keep = if any {
            false
        } else if child.borrow().kind == NodeKind::Element {
            !child
                .borrow()
                .name
                .as_ref()
                .map(|child_name| name_matches(child_name, &resolved, false))
                .unwrap_or(false)
        } else {
            true
        };
        if !keep {
            child.borrow_mut().parent = None;
        }
        keep
    });
    true
}

/// `xml.hasOwnProperty(name)` / `name in xml`: numeric names match
/// only `"0"`; `@name` checks attributes; other names check child
/// elements. Prototype methods are not own properties.
pub fn node_has_own_property(node: &NodeRef, query: &str) -> bool {
    if let Ok(index) = query.parse::<usize>() {
        return index == 0;
    }
    if let Some(attribute_name) = query.strip_prefix('@') {
        if attribute_name == "*" {
            return !node.borrow().attributes.is_empty();
        }
        let resolved = resolve_query_name(node, attribute_name)
            .unwrap_or_else(|| QName::new(None, attribute_name));
        return node.borrow().attributes.iter().any(|attribute| {
            attribute
                .borrow()
                .name
                .as_ref()
                .map(|attr_name| name_matches(attr_name, &resolved, false))
                .unwrap_or(false)
        });
    }
    if query == "*" {
        return !node.borrow().children.is_empty();
    }
    let resolved = resolve_query_name(node, query).unwrap_or_else(|| QName::new(None, query));
    node.borrow().children.iter().any(|child| {
        let borrowed = child.borrow();
        borrowed.kind == NodeKind::Element
            && borrowed
                .name
                .as_ref()
                .map(|child_name| name_matches(child_name, &resolved, false))
                .unwrap_or(false)
    })
}

/// Enumeration of a single XML object yields exactly one entry,
/// the index `"0"` (Ruffle `get_next_enumerant`).
pub fn node_enumerate(_node: &NodeRef) -> Vec<String> {
    vec!["0".to_string()]
}

/// Structural node equality (Ruffle `E4XNode::equals`): names
/// compare by namespace URI and local name; text and CDATA compare
/// by value across kinds; element children compare in order and
/// attributes order-insensitively. Namespace declarations are not
/// compared directly.
pub fn node_equals(a: &NodeRef, b: &NodeRef) -> bool {
    if Rc::ptr_eq(a, b) {
        return true;
    }
    let a_borrowed = a.borrow();
    let b_borrowed = b.borrow();
    if a_borrowed.local_name() != b_borrowed.local_name() {
        return false;
    }
    if a_borrowed.namespace().map(|ns| ns.uri) != b_borrowed.namespace().map(|ns| ns.uri) {
        return false;
    }
    match (a_borrowed.kind, b_borrowed.kind) {
        (NodeKind::Text | NodeKind::CData, NodeKind::Text | NodeKind::CData)
        | (NodeKind::Comment, NodeKind::Comment)
        | (NodeKind::ProcessingInstruction, NodeKind::ProcessingInstruction)
        | (NodeKind::Attribute, NodeKind::Attribute) => a_borrowed.value == b_borrowed.value,
        (NodeKind::Element, NodeKind::Element) => {
            if a_borrowed.children.len() != b_borrowed.children.len()
                || a_borrowed.attributes.len() != b_borrowed.attributes.len()
            {
                return false;
            }
            for attribute_a in &a_borrowed.attributes {
                if !b_borrowed
                    .attributes
                    .iter()
                    .any(|attribute_b| node_equals(attribute_a, attribute_b))
                {
                    return false;
                }
            }
            a_borrowed
                .children
                .iter()
                .zip(b_borrowed.children.iter())
                .all(|(child_a, child_b)| node_equals(child_a, child_b))
        }
        _ => false,
    }
}

/// Abstract equality with one XML side (ECMA-357): XML vs XML is
/// structural equality; XML vs a single-item list recurses into the
/// item; XML vs a primitive compares string representations when
/// the node has simple content.
pub fn node_abstract_eq(node: &NodeRef, value: &XmlValue) -> bool {
    match value {
        XmlValue::Node(other) => node_equals(node, other),
        XmlValue::List(list) => match list.len() {
            0 => has_simple_content(node) && node_xml_to_string(node, false, 2).is_empty(),
            1 => node_abstract_eq(node, &XmlValue::Node(list.get(0).expect("length checked"))),
            _ => false,
        },
        primitive => {
            has_simple_content(node)
                && node_xml_to_string(node, false, 2) == primitive.to_xml_string(&XmlSettings::compact())
        }
    }
}

/// Strict equality: node identity, list item-wise identity, and
/// primitive value equality (NaN is not equal to itself).
pub fn value_strict_eq(a: &XmlValue, b: &XmlValue) -> bool {
    match (a, b) {
        (XmlValue::Node(x), XmlValue::Node(y)) => Rc::ptr_eq(x, y),
        (XmlValue::List(x), XmlValue::List(y)) => {
            x.0.len() == y.0.len()
                && x.0
                    .iter()
                    .zip(y.0.iter())
                    .all(|(item_a, item_b)| Rc::ptr_eq(item_a, item_b))
        }
        (XmlValue::Str(x), XmlValue::Str(y)) => x == y,
        (XmlValue::Num(x), XmlValue::Num(y)) => x == y,
        (XmlValue::Bool(x), XmlValue::Bool(y)) => x == y,
        (XmlValue::Null, XmlValue::Null) | (XmlValue::Undefined, XmlValue::Undefined) => true,
        _ => false,
    }
}

/// `XML.prototype.contains(value)`: structural equality with an
/// XML argument, false for everything else (corpus `xml_contains`).
pub fn xml_contains(node: &NodeRef, value: &XmlValue) -> bool {
    match value {
        XmlValue::Node(other) => node_equals(node, other),
        _ => false,
    }
}

impl XmlList {
    pub fn to_xml_string_indent(&self, pretty: bool, indent: u32) -> String {
        self.0
            .iter()
            .map(|node| node_to_xml_string_indent(node, pretty, indent))
            .collect::<Vec<_>>()
            .join("\n")
    }

    pub fn length(&self) -> usize {
        self.0.len()
    }

    /// `list1.concat(list2)` / `+`: deep copies of both sides.
    pub fn concat(&self, other: &XmlList) -> XmlList {
        let mut items: Vec<NodeRef> = self.0.iter().map(deep_copy).collect();
        items.extend(other.0.iter().map(deep_copy));
        XmlList::from_nodes(items)
    }

    /// `list + value`.
    pub fn add_value(&self, other: &XmlValue) -> XmlList {
        let mut items: Vec<NodeRef> = self.0.iter().map(deep_copy).collect();
        match other {
            XmlValue::Node(node) => items.push(deep_copy(node)),
            XmlValue::List(list) => items.extend(list.0.iter().map(deep_copy)),
            primitive => items.push(Node::text(&primitive.to_xml_string(&XmlSettings::compact()))),
        }
        XmlList::from_nodes(items)
    }

    /// `delete list[i]`: remove the item and detach it from its
    /// parent (child or attribute list). Always returns true.
    pub fn delete_index(&mut self, index: usize) -> bool {
        if index < self.0.len() {
            let removed = self.0.remove(index);
            detach(&removed);
        }
        true
    }

    /// `list[i] = value` for an existing index: replace the item
    /// with deep copies of the value's nodes. Indices at or beyond
    /// the length are no-ops (the live target-object reevaluation
    /// of Flash is a host concern).
    pub fn set_index(
        &mut self,
        index: usize,
        value: &XmlValue,
        settings: &XmlSettings,
    ) -> Result<(), XmlError> {
        if index >= self.0.len() {
            return Ok(());
        }
        let replacements: Vec<NodeRef> = match value {
            XmlValue::Node(node) => vec![deep_copy(node)],
            XmlValue::List(list) => list.0.iter().map(deep_copy).collect(),
            primitive => vec![Node::text(&primitive.to_xml_string(settings))],
        };
        self.0.splice(index..=index, replacements);
        Ok(())
    }

    /// Enumeration names: `"0"` .. `"len-1"`.
    pub fn enumerate(&self) -> Vec<String> {
        (0..self.0.len()).map(|index| index.to_string()).collect()
    }

    /// `list.hasOwnProperty(name)`: numeric indices only (dynamic
    /// properties are not modeled).
    pub fn has_own_property(&self, name: &str) -> bool {
        name.parse::<usize>().map(|index| index < self.0.len()).unwrap_or(false)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings() -> XmlSettings {
        XmlSettings::flash_defaults()
    }

    #[test]
    fn parse_and_serialize_roundtrip() {
        let xml = Xml::parse_with_settings(
            "<foo><bar a=\"x\" b=\"y\" c=\"z\"/></foo>",
            XmlSettings::compact(),
        )
        .unwrap();
        assert_eq!(xml.to_xml_string(), "<foo><bar a=\"x\" b=\"y\" c=\"z\"/></foo>");
        let xml = Xml::parse_with_settings("<animal id=\"1\">Cow</animal>", XmlSettings::compact()).unwrap();
        assert_eq!(xml.to_xml_string(), "<animal id=\"1\">Cow</animal>");
    }

    #[test]
    fn escaping_roundtrip() {
        let xml = Xml::parse_with_settings(
            "<foo><bar x=\"a&quot;b\">&gt;&amp;&lt;</bar></foo>",
            XmlSettings::compact(),
        )
        .unwrap();
        assert_eq!(
            xml.to_xml_string(),
            "<foo><bar x=\"a&quot;b\">&gt;&amp;&lt;</bar></foo>"
        );
        let xml = Xml::parse("<a>ABC</a>").unwrap();
        assert_eq!(xml.text_value(), "ABC");
    }

    #[test]
    fn text_nodes_and_children() {
        let xml = Xml::parse("<a>Before<b/>After</a>").unwrap();
        assert_eq!(xml.text_value(), "BeforeAfter");
        assert_eq!(xml.text().len(), 2);
        assert_eq!(xml.children().len(), 3);
        assert_eq!(xml.children().to_string(), "Before\n<b/>\nAfter");
        let xml = Xml::parse("<a>Before<b>Middle</b>After</a>").unwrap();
        // text() covers direct text children only.
        assert_eq!(xml.text_value(), "BeforeAfter");
        let xml = Xml::parse("<a>A<!-- bla -->B<?something ?>C<b>D</b></a>").unwrap();
        assert_eq!(xml.text_value(), "ABC");
    }

    #[test]
    fn child_queries() {
        let xml = Xml::parse("<x><foo>foo1</foo><bar>bar1</bar><foo>foo2</foo></x>").unwrap();
        assert_eq!(xml.child("foo").len(), 2);
        assert_eq!(xml.child("bar").len(), 1);
        assert_eq!(xml.child("XXX").len(), 0);
        assert_eq!(xml.child("*").len(), 3);
        assert_eq!(xml.child("foo").to_string(), "<foo>foo1</foo>\n<foo>foo2</foo>");
        let nested = Xml::parse("<x><a b='c'><b>bbb</b></a></x>").unwrap();
        assert_eq!(nested.child("a").len(), 1);
        assert_eq!(nested.child("b").len(), 0);
        assert_eq!(nested.child("a").get(0).unwrap().borrow().attributes[0].borrow().value, "c");
    }

    #[test]
    fn attribute_queries() {
        let xml = Xml::parse("<xml hello=\"world\" foo=\"bar\"/>").unwrap();
        assert_eq!(xml.child("@unknown").len(), 0);
        assert_eq!(xml.child("@hello").to_string(), "world");
        assert_eq!(xml.child("@*").to_string(), "worldbar");
        assert_eq!(xml.attributes().len(), 2);
        assert_eq!(xml.attribute("hello").to_string(), "world");
        assert_eq!(xml.attribute("missing").len(), 0);
    }

    #[test]
    fn descendants_queries() {
        let xml = Xml::parse(
            "<enrollees><student id=\"239\"><myClass name=\"Algebra\" student=\"Algebra Student attribute\"/><myClass name=\"Spanish 2\"/></student><student id=\"206\"><myClass name=\"Trigonometry\" student=\"Trigonometry Student attribute\"/><myClass name=\"Spanish 2\"/></student></enrollees>",
        )
        .unwrap();
        assert_eq!(xml.descendants(Some("myClass")).len(), 4);
        assert_eq!(xml.descendants(Some("*")).len(), 6);
        assert_eq!(xml.descendants(None).len(), 6);
        assert_eq!(xml.descendants(Some("missingName")).len(), 0);
        assert_eq!(xml.descendants(Some("student")).len(), 2);
        assert_eq!(xml.descendants(Some("@student")).to_string(), "Algebra Student attributeTrigonometry Student attribute");
        assert_eq!(xml.descendants(Some("@*")).to_string(), "239AlgebraAlgebra Student attributeSpanish 2206TrigonometryTrigonometry Student attributeSpanish 2");
    }

    #[test]
    fn namespaces() {
        let xml = Xml::parse(
            "<soap:Envelope xmlns:soap=\"http://www.w3.org/2001/12/soap-envelope\" soap:encodingStyle=\"http://www.w3.org/2001/12/soap-encoding\"><soap:Body xmlns:wx=\"http://example.com/weather\"><wx:forecast><wx:city>Quito</wx:city></wx:forecast></soap:Body></soap:Envelope>",
        )
        .unwrap();
        assert_eq!(xml.local_name().unwrap(), "Envelope");
        assert_eq!(xml.namespace().unwrap().uri, "http://www.w3.org/2001/12/soap-envelope");
        assert_eq!(xml.to_xml_string().contains("xmlns:soap=\"http://www.w3.org/2001/12/soap-envelope\""), true);
        assert_eq!(
            xml.descendants(Some("city")).len(),
            1
        );
        let city = xml.descendants(Some("city")).get(0).unwrap();
        assert_eq!(city.borrow().local_name().unwrap(), "city");
        assert_eq!(city.borrow().namespace().unwrap().uri, "http://example.com/weather");
        // Prefixed query resolves via in-scope declarations.
        let body = xml.child("soap:Body");
        assert_eq!(body.len(), 1);
    }

    #[test]
    fn default_namespace_and_unprefixed_attributes() {
        let xml = Xml::parse_with_settings(
            "<a xmlns=\"http://example.com\" id=\"1\" b:x=\"2\" xmlns:b=\"http://other\"><c/></a>",
            XmlSettings::compact(),
        )
        .unwrap();
        assert_eq!(xml.namespace().unwrap().uri, "http://example.com");
        // Unprefixed attribute is in no namespace.
        let id = xml.attribute("id").get(0).unwrap();
        assert_eq!(id.borrow().name.as_ref().unwrap().uri, None);
        // Attributes are serialized before the namespace declarations.
        assert_eq!(
            xml.to_xml_string(),
            "<a id=\"1\" b:x=\"2\" xmlns=\"http://example.com\" xmlns:b=\"http://other\"><c/></a>"
        );
    }

    #[test]
    fn xml_list_parsing() {
        let list = parse_xml_list("<p>First</p><p>Second</p>", &settings()).unwrap();
        assert_eq!(list.len(), 2);
        assert_eq!(list.get(0).unwrap().borrow().children[0].borrow().value, "First");
        assert_eq!(list.to_string(), "<p>First</p>\n<p>Second</p>");
    }

    #[test]
    fn plain_text_xml() {
        let xml = Xml::parse("Hello").unwrap();
        assert_eq!(xml.to_string(), "Hello");
        assert_eq!(xml.node_kind(), NodeKind::Text);
    }

    #[test]
    fn comments_and_pi_kept_when_visible() {
        let settings = XmlSettings::all_visible();
        let xml = Xml::parse_with_settings("<a>A<!-- bla -->B<?something ?>C<b>D</b></a>", settings).unwrap();
        assert_eq!(xml.text_value(), "ABC");
        assert_eq!(xml.children().len(), 6);
        assert_eq!(xml.to_xml_string(), "<a>A<!-- bla -->B<?something ?>C<b>D</b></a>");
    }

    #[test]
    fn cdata_roundtrip() {
        let xml = Xml::parse_with_settings("<a><![CDATA[My\nMultiline\nCDATA]]></a>", XmlSettings::all_visible()).unwrap();
        assert_eq!(xml.to_xml_string(), "<a><![CDATA[My\nMultiline\nCDATA]]></a>");
        assert_eq!(xml.text_value(), "My\nMultiline\nCDATA");
    }

    #[test]
    fn entity_decoding() {
        let xml = Xml::parse("<a>&#65;&#x42;&amp;&lt;&gt;&quot;&apos;</a>").unwrap();
        assert_eq!(xml.text_value(), "AB&<>\"'");
    }

    #[test]
    fn parse_errors() {
        let err = parse_xml("<a></b>", &settings()).unwrap_err();
        assert_eq!(err.error_id(), ERR_UNTERMINATED_TAG);
        assert_eq!(
            err.message,
            "The element type \"a\" must be terminated by the matching end-tag \"</a>\"."
        );
        assert_eq!(parse_xml("<a><b></a>", &settings()).unwrap_err().error_id(), ERR_UNTERMINATED_TAG);
        let dup = parse_xml("<a x='1' x='2'/>", &settings()).unwrap_err();
        assert_eq!(dup.error_id(), ERR_DUPLICATE_ATTRIBUTE);
        assert_eq!(dup.message, "Attribute \"x\" was already specified for element \"a\".");
        assert_eq!(parse_xml("<a><b>", &settings()).unwrap_err().error_id(), ERR_UNTERMINATED_TAG);
        // Unknown entities and dangling ampersands are kept literally.
        let lenient = parse_xml("<a>&bogus; &</a>", &settings()).unwrap();
        assert_eq!(lenient.borrow().children[0].borrow().value, "&bogus; &");
        assert_eq!(
            parse_xml("<a><b/></a><c/>", &settings()).unwrap_err().error_id(),
            ERR_MARKUP_AFTER_ROOT
        );
        assert_eq!(parse_xml("<p:root/>", &settings()).unwrap_err().error_id(), ERR_MALFORMED);
        assert_eq!(parse_xml("<xm", &settings()).unwrap_err().error_id(), ERR_MALFORMED);
        assert_eq!(parse_xml("<a/><![CDATA[", &settings()).unwrap_err().error_id(), ERR_UNTERMINATED_CDATA);
        assert_eq!(parse_xml("<!DOCTYPE ", &settings()).unwrap_err().error_id(), ERR_UNTERMINATED_DOCTYPE);
        assert_eq!(parse_xml("<a><!--", &settings()).unwrap_err().error_id(), ERR_UNTERMINATED_COMMENT);
    }

    #[test]
    fn normalize_merges_text() {
        let xml = Xml::parse("<root><child>First Text</child></root>").unwrap();
        // Build a tree with adjacent text nodes via append_child.
        xml.append_child(Node::text("A"));
        xml.append_child(Node::text("B"));
        xml.append_child(Node::text(""));
        xml.normalize();
        let texts: Vec<String> = xml
            .children()
            .0
            .iter()
            .filter(|node| node.borrow().kind == NodeKind::Text)
            .map(|node| node.borrow().value.clone())
            .collect();
        assert_eq!(texts, vec!["AB"]);
    }

    #[test]
    fn mutations() {
        let xml = Xml::parse("<outer></outer>").unwrap();
        let child = Xml::parse("<child kind=\"D\">Custom child</child>").unwrap().node;
        xml.append_child(child);
        assert_eq!(xml.children().len(), 1);
        assert_eq!(xml.children().get(0).unwrap().borrow().children[0].borrow().value, "Custom child");
        xml.set_attribute("@kind", "X");
        assert_eq!(xml.attribute("kind").to_string(), "X");
        xml.set_attribute("newAttr", "Some value");
        assert_eq!(xml.attribute("newAttr").to_string(), "Some value");
        let parent = xml.children().get(0).unwrap().borrow().parent().unwrap();
        assert!(Rc::ptr_eq(&parent, &xml.node));
    }

    #[test]
    fn filter_index_of_contains() {
        let list = parse_xml_list(
            "<child kind=\"A\">First Child</child><child kind=\"B\">Second Child</child><child kind=\"A\">Third</child>",
            &settings(),
        )
        .unwrap();
        let filtered = list.filter(|node| {
            node.borrow()
                .attributes
                .iter()
                .any(|attr| attr.borrow().value == "A")
        });
        assert_eq!(filtered.len(), 2);
        let b = list.filter(|node| {
            node.borrow()
                .attributes
                .iter()
                .any(|attr| attr.borrow().value == "B")
        });
        assert_eq!(b.index_of("e"), 1);
        // `contains` uses abstract equality: the single item's simple
        // content ("Second Child") must match exactly.
        assert!(b.contains("Second Child"));
        assert!(!b.contains("Second"));
        assert!(!b.contains("First"));
    }

    #[test]
    fn has_property_and_copy() {
        let xml = Xml::parse("<outer><child kind=\"A\">First Child</child></outer>").unwrap();
        assert!(xml.has_property("child"));
        assert!(!xml.has_property("missing"));
        let copy = xml.copy();
        assert_eq!(copy.to_xml_string(), xml.to_xml_string());
        assert!(!Rc::ptr_eq(&copy.node, &xml.node));
    }

    #[test]
    fn node_kind_and_name() {
        let xml = Xml::parse("<myelem/>").unwrap();
        assert_eq!(xml.node_kind(), NodeKind::Element);
        assert_eq!(xml.name().unwrap(), "myelem");
        assert_eq!(xml.local_name().unwrap(), "myelem");
        let attr = xml.attribute("x");
        assert_eq!(attr.len(), 0);
    }

    #[test]
    fn child_of_list() {
        let complex = Xml::parse(
            "<xml><a><b>a1-b1</b><b>a1-b2</b></a><a><b>a2-b</b><c>a2-c</c></a><a/></xml>",
        )
        .unwrap();
        let xml_list = complex.child("a");
        assert_eq!(xml_list.child("b").len(), 3);
        assert_eq!(xml_list.child("c").len(), 1);
        assert_eq!(xml_list.child("unknown").len(), 0);
        assert_eq!(xml_list.child("b").to_string(), "<b>a1-b1</b>\n<b>a1-b2</b>\n<b>a2-b</b>");
    }

    #[test]
    fn constructor_string_conversions() {
        let s = XmlSettings::compact();
        let node = xml_new(&XmlValue::str("Hello"), &s).unwrap();
        assert_eq!(node.borrow().kind, NodeKind::Text);
        assert_eq!(node.borrow().value, "Hello");
        let empty = xml_new(&XmlValue::str(""), &s).unwrap();
        assert_eq!(empty.borrow().kind, NodeKind::Text);
        assert_eq!(empty.borrow().value, "");
        assert_eq!(xml_new(&XmlValue::Null, &s).unwrap().borrow().value, "");
        assert_eq!(xml_new(&XmlValue::Undefined, &s).unwrap().borrow().value, "");
        assert_eq!(xml_new(&XmlValue::Num(42.0), &s).unwrap().borrow().value, "42");
        assert_eq!(xml_new(&XmlValue::Bool(true), &s).unwrap().borrow().value, "true");
    }

    #[test]
    fn constructor_identity_and_copies() {
        let s = XmlSettings::compact();
        let original = parse_xml("<outer/>", &s).unwrap();
        let copy = xml_new(&XmlValue::Node(original.clone()), &s).unwrap();
        assert!(!Rc::ptr_eq(&copy, &original));
        assert!(node_equals(&copy, &original));
        let cast = xml_cast(&XmlValue::Node(original.clone()), &s).unwrap();
        assert!(Rc::ptr_eq(&cast, &original));
        let list = xml_list_new(&XmlValue::Node(original.clone()), &s).unwrap();
        assert!(Rc::ptr_eq(&list.get(0).unwrap(), &original));
        let cast_list = xml_list_cast(&XmlValue::List(list.clone()), &s).unwrap();
        assert!(value_strict_eq(
            &XmlValue::List(cast_list),
            &XmlValue::List(list.clone())
        ));
        let new_list = xml_list_new(&XmlValue::List(list.clone()), &s).unwrap();
        assert!(!value_strict_eq(
            &XmlValue::List(new_list),
            &XmlValue::List(list.clone())
        ));
        let single = xml_list_new(&XmlValue::Node(original.clone()), &s).unwrap();
        let from_cast = xml_cast(&XmlValue::List(single.clone()), &s).unwrap();
        assert!(Rc::ptr_eq(&from_cast, &original));
        let from_new = xml_new(&XmlValue::List(single.clone()), &s).unwrap();
        assert!(!Rc::ptr_eq(&from_new, &original));
    }

    #[test]
    fn constructor_errors() {
        let s = XmlSettings::compact();
        let multi = parse_xml_list("<first>Hello</first><second>World</second>", &s).unwrap();
        let err = xml_new(&XmlValue::List(multi.clone()), &s).unwrap_err();
        assert_eq!(err.error_id(), ERR_MARKUP_AFTER_ROOT);
        assert_eq!(
            err.message,
            "The markup in the document following the root element must be well-formed."
        );
        assert_eq!(
            xml_new(&XmlValue::List(XmlList::new()), &s).unwrap_err().error_id(),
            ERR_MARKUP_AFTER_ROOT
        );
        assert_eq!(
            xml_new(&XmlValue::str("<a/><b/>"), &s).unwrap_err().error_id(),
            ERR_MARKUP_AFTER_ROOT
        );
        assert_eq!(multi.len(), 2);
        let err = xml_new(&XmlValue::Other(None), &s).unwrap_err();
        assert_eq!(err.error_id(), ERR_CANNOT_CONVERT);
        assert_eq!(err.message, "Cannot convert Object to primitive.");
        let node = xml_new(&XmlValue::str("  <a/>  "), &s).unwrap();
        assert_eq!(node.borrow().kind, NodeKind::Element);
        assert_eq!(
            xml_new(&XmlValue::str("text <a/>"), &s).unwrap_err().error_id(),
            ERR_MARKUP_AFTER_ROOT
        );
    }

    #[test]
    fn to_string_simple_content() {
        let s = XmlSettings::compact();
        let xml = Xml::parse_with_settings("<animal id=\"1\">Cow</animal>", s.clone()).unwrap();
        assert_eq!(xml.to_string(), "Cow");
        assert_eq!(xml.to_xml_string(), "<animal id=\"1\">Cow</animal>");
        let complex = Xml::parse_with_settings(
            "<animals><animal id=\"1\">Cow</animal><animal id=\"2\">Pig</animal></animals>",
            s.clone(),
        )
        .unwrap();
        assert_eq!(
            complex.to_string(),
            "<animals><animal id=\"1\">Cow</animal><animal id=\"2\">Pig</animal></animals>"
        );
        let visible = XmlSettings::all_visible();
        let comment = parse_xml("<!-- some comment -->", &visible).unwrap();
        assert_eq!(node_xml_to_string(&comment, false, 2), "<!-- some comment -->");
        let pi = parse_xml("<?processing instruction!?>", &visible).unwrap();
        assert_eq!(node_xml_to_string(&pi, false, 2), "<?processing instruction!?>");
        assert!(has_simple_content(&xml.node));
        assert!(!has_complex_content(&xml.node));
        assert!(has_complex_content(&complex.node));
    }

    #[test]
    fn pretty_printing_indent() {
        let mut s = XmlSettings::flash_defaults();
        assert!(s.pretty_printing);
        assert_eq!(s.pretty_indent, 2);
        let xml = Xml::parse_with_settings("<root><item>A</item></root>", s.clone()).unwrap();
        assert_eq!(xml.to_xml_string(), "<root>\n  <item>A</item>\n</root>");
        s.pretty_indent = 4;
        let xml = Xml::parse_with_settings("<root><item>A</item></root>", s).unwrap();
        assert_eq!(xml.to_xml_string(), "<root>\n    <item>A</item>\n</root>");
        let xml = Xml::parse_with_settings(
            "<root><item>A</item><item>B</item></root>",
            XmlSettings::flash_defaults(),
        )
        .unwrap();
        assert_eq!(xml.to_xml_string(), "<root>\n  <item>A</item>\n  <item>B</item>\n</root>");
    }

    #[test]
    fn pi_empty_target_roundtrip() {
        let s = XmlSettings::all_visible();
        let xml = Xml::parse_with_settings("<? processing instruction! ?>", s).unwrap();
        assert_eq!(xml.to_xml_string(), "<? processing instruction! ?>");
        assert_eq!(xml.node.borrow().pi_target.as_deref(), Some(""));
        assert_eq!(xml.node.borrow().value, "processing instruction! ");
    }

    #[test]
    fn xml_declaration_always_dropped() {
        let s = XmlSettings::all_visible();
        let xml = Xml::parse_with_settings("<?xml version=\"1.0\"?><a/>", s).unwrap();
        assert_eq!(xml.to_xml_string(), "<a/>");
        let err = parse_xml("<?xml version=\"1.0\"", &XmlSettings::compact()).unwrap_err();
        assert_eq!(err.error_id(), ERR_UNTERMINATED_XML_DECL);
    }

    #[test]
    fn unescaping_lenient_entities() {
        let s = XmlSettings::compact();
        let text = |input: &str| -> String {
            let node = parse_xml(input, &s).unwrap();
            let children = node.borrow().children.clone();
            let value = children[0].borrow().value.clone();
            value
        };
        assert_eq!(text("<data>A &amp; &#39; B</data>"), "A & ' B");
        assert_eq!(text("<data>A & &thing; B</data>"), "A & &thing; B");
        assert_eq!(text("<data>A &&amp; B</data>"), "A && B");
        assert_eq!(text("<data>A &&&thing; B</data>"), "A &&&thing; B");
        let node = parse_xml("<data>&#0;A</data>", &s).unwrap();
        assert_eq!(node.borrow().children[0].borrow().value, "\0A");
        let node = parse_xml("<data label=\"&#x0;A\"></data>", &s).unwrap();
        assert_eq!(node.borrow().attributes[0].borrow().value, "\0A");
    }

    #[test]
    fn attribute_escaping_exact() {
        let s = XmlSettings::compact();
        let node = Node::element(QName::new(None, "a"));
        node_set_attribute(
            &node,
            &QName::new(None, "v"),
            &XmlValue::str("a\"b<c>d&e\n\t\r\0"),
            &s,
        )
        .unwrap();
        assert_eq!(
            node_to_xml_string(&node, false),
            "<a v=\"a&quot;b&lt;c>d&amp;e&#xA;&#x9;&#xD;&#x0;\"/>"
        );
    }

    #[test]
    fn text_escaping_exact() {
        let node = Node::element(QName::new(None, "a"));
        attach(&node, Node::text("<>&\0\n"));
        assert_eq!(node_to_xml_string(&node, false), "<a>&lt;&gt;&amp;&#x0;\n</a>");
    }

    #[test]
    fn duplicate_attribute_variants() {
        let s = XmlSettings::compact();
        for input in [
            "<root a=\"\" a=\"\" />",
            "<root a = \"\" a = \"\" />",
            "<root a=\"\" b=\"\" a=\"\" />",
            "<root abc=\"\" abc=\"\">",
        ] {
            let err = parse_xml(input, &s).unwrap_err();
            assert_eq!(err.error_id(), ERR_DUPLICATE_ATTRIBUTE, "input: {input}");
        }
        let err = parse_xml("<root abc=\"\" abc=\"\">", &s).unwrap_err();
        assert_eq!(
            err.message,
            "Attribute \"abc\" was already specified for element \"root\"."
        );
        // An unclosed start tag fails as malformed before the
        // duplicate check runs.
        assert_eq!(
            parse_xml("<root a=\"\" a=\"\"", &s).unwrap_err().error_id(),
            ERR_MALFORMED
        );
    }

    #[test]
    fn mismatched_and_unclosed_tags() {
        let s = XmlSettings::compact();
        let err = parse_xml("<a></b>", &s).unwrap_err();
        assert_eq!(err.error_id(), ERR_UNTERMINATED_TAG);
        assert_eq!(
            err.message,
            "The element type \"a\" must be terminated by the matching end-tag \"</a>\"."
        );
        assert_eq!(parse_xml("<a><b>", &s).unwrap_err().error_id(), ERR_UNTERMINATED_TAG);
        assert_eq!(parse_xml("<a><b></a>", &s).unwrap_err().error_id(), ERR_UNTERMINATED_TAG);
        for malformed in ["<xm", "><", "<"] {
            assert_eq!(
                parse_xml(malformed, &s).unwrap_err().error_id(),
                ERR_MALFORMED,
                "input: {malformed}"
            );
        }
    }

    #[test]
    fn append_child_move_and_swf20_copy() {
        let s = XmlSettings::compact();
        let x = parse_xml("<root></root>", &s).unwrap();
        let x1 = parse_xml("<a>Test</a>", &s).unwrap();
        append_child_node(&x, &x1, true);
        assert_eq!(node_to_xml_string(&x, false), "<root><a>Test</a></root>");
        let own = x.borrow().children[0].clone();
        append_child_node(&x, &own, true);
        assert_eq!(node_to_xml_string(&x, false), "<root><a>Test</a></root>");
        assert!(Rc::ptr_eq(&own.borrow().parent().unwrap(), &x));
        let y = parse_xml("<root></root>", &s).unwrap();
        let y1 = parse_xml("<a>Test</a>", &s).unwrap();
        append_child_node(&y, &y1, false);
        let own_y = y.borrow().children[0].clone();
        append_child_node(&y, &own_y, false);
        assert_eq!(
            node_to_xml_string(&y, false),
            "<root><a>Test</a><a>Test</a></root>"
        );
        assert!(Rc::ptr_eq(&own_y.borrow().parent().unwrap(), &y));
    }

    #[test]
    fn prepend_insert_before_after_remove() {
        let s = XmlSettings::compact();
        let root = parse_xml("<root><b/><d/></root>", &s).unwrap();
        let a = parse_xml("<a/>", &s).unwrap();
        prepend_child_node(&root, &a, true);
        assert_eq!(node_to_xml_string(&root, false), "<root><a/><b/><d/></root>");
        let c = parse_xml("<c/>", &s).unwrap();
        insert_child_before(&root, "b", &XmlValue::Node(c), &s, true).unwrap();
        assert_eq!(node_to_xml_string(&root, false), "<root><a/><c/><b/><d/></root>");
        let e = parse_xml("<e/>", &s).unwrap();
        insert_child_after(&root, "d", &XmlValue::Node(e), &s, true).unwrap();
        assert_eq!(
            node_to_xml_string(&root, false),
            "<root><a/><c/><b/><d/><e/></root>"
        );
        let f = parse_xml("<f/>", &s).unwrap();
        insert_child_before(&root, "zzz", &XmlValue::Node(f), &s, true).unwrap();
        assert_eq!(
            node_to_xml_string(&root, false),
            "<root><a/><c/><b/><d/><e/><f/></root>"
        );
        assert!(remove_child(&root, "c"));
        assert_eq!(node_to_xml_string(&root, false), "<root><a/><b/><d/><e/><f/></root>");
        let rooted = parse_xml("<root attr=\"1\"><k/></root>", &s).unwrap();
        assert!(remove_child(&rooted, "@attr"));
        assert_eq!(node_to_xml_string(&rooted, false), "<root><k/></root>");
        assert!(!remove_child(&rooted, "@missing"));
    }

    #[test]
    fn set_children_primitive_and_xml() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<root><a>1</a><b>2</b></root>", &s).unwrap();
        node_set_children(&xml, &QName::new(None, "c"), &XmlValue::str("text"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<root><a>1</a><b>2</b><c>text</c></root>"
        );
        node_set_children(&xml, &QName::new(None, "a"), &XmlValue::str("updated"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<root><a>updated</a><b>2</b><c>text</c></root>"
        );
        let replacement = parse_xml("<x>9</x>", &s).unwrap();
        node_set_children(&xml, &QName::new(None, "b"), &XmlValue::Node(replacement), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<root><a>updated</a><x>9</x><c>text</c></root>"
        );
        node_set_children(&xml, &QName::new(None, "1bad"), &XmlValue::str("x"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<root><a>updated</a><x>9</x><c>text</c></root>"
        );
        let text_node = Node::text("t");
        node_set_children(&text_node, &QName::new(None, "a"), &XmlValue::str("x"), &s).unwrap();
        assert_eq!(text_node.borrow().value, "t");
    }

    #[test]
    fn set_attribute_values() {
        let s = XmlSettings::compact();
        let main = parse_xml("<root><item>A</item></root>", &s).unwrap();
        let item = main.borrow().children[0].clone();
        node_set_attribute(&item, &QName::new(None, "name"), &XmlValue::str("Hello"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&main, false),
            "<root><item name=\"Hello\">A</item></root>"
        );
        node_set_attribute(&item, &QName::new(None, "name"), &XmlValue::str("World"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&main, false),
            "<root><item name=\"World\">A</item></root>"
        );
        // An XML value is serialized with the current pretty
        // printing setting and then escaped (corpus xml_as_attribute).
        let pretty = XmlSettings::flash_defaults();
        let part = parse_xml("<hello><a>B</a><b>C</b></hello>", &s).unwrap();
        node_set_attribute(&item, &QName::new(None, "name2"), &XmlValue::Node(part), &pretty).unwrap();
        assert_eq!(
            node_to_xml_string(&main, false),
            "<root><item name=\"World\" name2=\"&lt;hello>&#xA;  &lt;a>B&lt;/a>&#xA;  &lt;b>C&lt;/b>&#xA;&lt;/hello>\">A</item></root>"
        );
        // A list value joins its items' string values with a space.
        let list = parse_xml_list("<i>one</i><i>two</i>", &s).unwrap();
        node_set_attribute(&item, &QName::new(None, "n3"), &XmlValue::List(list), &s).unwrap();
        assert!(item
            .borrow()
            .attributes
            .iter()
            .any(|attribute| attribute.borrow().value == "one two"));
    }

    #[test]
    fn property_access_and_indexed_assignment() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<a attr=\"1\"><b>bbb</b></a>", &s).unwrap();
        let zero = node_get_property(&xml, "0");
        assert_eq!(zero.len(), 1);
        assert!(Rc::ptr_eq(&zero.get(0).unwrap(), &xml));
        assert_eq!(node_get_property(&xml, "1").len(), 0);
        let err = node_set_property(&xml, "0", &XmlValue::str("x"), &s).unwrap_err();
        assert_eq!(err.error_id(), ERR_INDEXED_ASSIGN);
        assert_eq!(err.message, "Assignment to indexed XML is not allowed.");
        assert_eq!(node_get_property(&xml, "b").len(), 1);
        assert_eq!(node_get_property(&xml, "@attr").to_string(), "1");
        assert_eq!(node_get_property(&xml, "*").len(), 1);
    }

    #[test]
    fn delete_property_semantics() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<a attr=\"1\" other=\"2\"><b>bbb</b>text<c/></a>", &s).unwrap();
        assert!(node_delete_property(&xml, "@attr"));
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<a other=\"2\"><b>bbb</b>text<c/></a>"
        );
        assert!(node_delete_property(&xml, "b"));
        assert_eq!(node_to_xml_string(&xml, false), "<a other=\"2\">text<c/></a>");
        assert!(node_delete_property(&xml, "0"));
        assert!(node_delete_property(&xml, "*"));
        assert_eq!(node_to_xml_string(&xml, false), "<a other=\"2\"/>");
        let xml2 = parse_xml("<a x=\"1\" y=\"2\"/>", &s).unwrap();
        assert!(node_delete_property(&xml2, "@*"));
        assert_eq!(node_to_xml_string(&xml2, false), "<a/>");
    }

    #[test]
    fn has_own_property_and_in() {
        let s = XmlSettings::compact();
        let a = parse_xml("<item val=\"example\"><a/></item>", &s).unwrap();
        assert!(node_has_own_property(&a, "@val"));
        assert!(!node_has_own_property(&a, "@unknown"));
        assert!(node_has_own_property(&a, "a"));
        assert!(!node_has_own_property(&a, "val"));
        assert!(!node_has_own_property(&a, "item"));
        assert!(!node_has_own_property(&a, "toXMLString"));
        assert!(!node_has_own_property(&a, "isPropertyEnumerable"));
        assert!(node_has_own_property(&a, "0"));
        assert!(!node_has_own_property(&a, "1"));
    }

    #[test]
    fn enumeration_names() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<a><b/><c/></a>", &s).unwrap();
        assert_eq!(node_enumerate(&xml), vec!["0".to_string()]);
        let list = parse_xml_list("<p>1</p><p>2</p><p>3</p>", &s).unwrap();
        assert_eq!(
            list.enumerate(),
            vec!["0".to_string(), "1".to_string(), "2".to_string()]
        );
        assert!(list.has_own_property("2"));
        assert!(!list.has_own_property("3"));
        assert!(!list.has_own_property("name"));
    }

    #[test]
    fn list_index_set_and_delete() {
        let s = XmlSettings::compact();
        let root = parse_xml("<root><a/><b/></root>", &s).unwrap();
        let mut children = XmlList::from_nodes(root.borrow().children.clone());
        let a = children.get(0).unwrap();
        assert!(children.delete_index(0));
        assert_eq!(children.len(), 1);
        assert!(a.borrow().parent().is_none());
        assert_eq!(node_child_index(&a), -1);
        assert_eq!(node_to_xml_string(&root, false), "<root><b/></root>");
        let replacement = parse_xml("<c/>", &s).unwrap();
        children.set_index(0, &XmlValue::Node(replacement.clone()), &s).unwrap();
        assert_eq!(children.len(), 1);
        assert!(!Rc::ptr_eq(&children.get(0).unwrap(), &replacement));
        children.set_index(5, &XmlValue::str("x"), &s).unwrap();
        assert_eq!(children.len(), 1);
    }

    #[test]
    fn list_concat_and_add_copies() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<a><b>A</b></a>", &s).unwrap();
        let list = parse_xml_list("<c><d>B</d></c>", &s).unwrap();
        let out = xml_add(&XmlValue::Node(xml.clone()), &XmlValue::List(list.clone()));
        assert_eq!(out.len(), 2);
        assert_eq!(out.to_string(), "<a><b>A</b></a>\n<c><d>B</d></c>");
        assert!(out.get(0).unwrap().borrow().parent().is_none());
        assert!(!Rc::ptr_eq(&out.get(0).unwrap(), &xml));
        assert!(!Rc::ptr_eq(&out.get(1).unwrap(), &list.get(0).unwrap()));
        let reversed = xml_add(&XmlValue::List(list.clone()), &XmlValue::Node(xml.clone()));
        assert_eq!(reversed.to_string(), "<c><d>B</d></c>\n<a><b>A</b></a>");
        let both = list.concat(&parse_xml_list("<e/>", &s).unwrap());
        assert_eq!(both.len(), 2);
    }

    #[test]
    fn list_contains_abstract_equality() {
        let s = XmlSettings::compact();
        let list1 = parse_xml_list("<item>A</item>", &s).unwrap();
        let list2 = parse_xml_list("<item>A</item>", &s).unwrap();
        let list3 = parse_xml_list("<item>B</item>", &s).unwrap();
        let x = parse_xml("<item>A</item>", &s).unwrap();
        let x1 = parse_xml("<item>A</item>", &s).unwrap();
        let x2 = parse_xml("<item>B</item>", &s).unwrap();
        assert!(list3.contains_value(&XmlValue::str("B")));
        assert!(!list3.contains_value(&XmlValue::str("A")));
        assert!(list3.contains_value(&XmlValue::List(list3.clone())));
        assert!(!list3.contains_value(&XmlValue::List(list2.clone())));
        assert!(list3.contains_value(&XmlValue::Node(x2.clone())));
        assert!(!list3.contains_value(&XmlValue::Node(x.clone())));
        assert!(!list3.contains_value(&XmlValue::Null));
        assert!(!list3.contains_value(&XmlValue::Undefined));
        assert!(xml_contains(&x, &XmlValue::Node(x.clone())));
        assert!(xml_contains(&x, &XmlValue::Node(x1.clone())));
        assert!(!xml_contains(&x, &XmlValue::Node(x2.clone())));
        assert!(!xml_contains(&x, &XmlValue::str("A")));
        assert!(!xml_contains(&x, &XmlValue::List(list1.clone())));
    }

    #[test]
    fn equality_namespaces_and_kinds() {
        let s = XmlSettings::compact();
        let a = parse_xml("<n xmlns=\"u1\"><x>1</x></n>", &s).unwrap();
        let b = parse_xml("<n xmlns=\"u2\"><x>1</x></n>", &s).unwrap();
        assert!(!node_equals(&a, &b));
        let c = parse_xml("<n xmlns=\"u1\"><x>1</x></n>", &s).unwrap();
        assert!(node_equals(&a, &c));
        let d = parse_xml("<n p=\"1\" q=\"2\"/>", &s).unwrap();
        let e = parse_xml("<n q=\"2\" p=\"1\"/>", &s).unwrap();
        assert!(node_equals(&d, &e));
        let text = Node::text("v");
        let cdata = Node::cdata("v");
        assert!(node_equals(&text, &cdata));
        let other = Node::text("w");
        assert!(!node_equals(&text, &other));
    }

    #[test]
    fn strict_equality_identity() {
        let s = XmlSettings::compact();
        let a = parse_xml("<a/>", &s).unwrap();
        let b = parse_xml("<a/>", &s).unwrap();
        assert!(value_strict_eq(
            &XmlValue::Node(a.clone()),
            &XmlValue::Node(a.clone())
        ));
        assert!(!value_strict_eq(
            &XmlValue::Node(a.clone()),
            &XmlValue::Node(b.clone())
        ));
        assert!(!value_strict_eq(&XmlValue::Num(f64::NAN), &XmlValue::Num(f64::NAN)));
        assert!(value_strict_eq(&XmlValue::Num(1.0), &XmlValue::Num(1.0)));
        assert!(value_strict_eq(&XmlValue::Null, &XmlValue::Null));
        assert!(!value_strict_eq(&XmlValue::Null, &XmlValue::Undefined));
    }

    #[test]
    fn abstract_equality_with_primitives() {
        let s = XmlSettings::compact();
        let one = parse_xml("<a>1</a>", &s).unwrap();
        assert!(node_abstract_eq(&one, &XmlValue::Num(1.0)));
        assert!(node_abstract_eq(&one, &XmlValue::str("1")));
        assert!(!node_abstract_eq(&one, &XmlValue::str("2")));
        let complex = parse_xml("<a><b>1</b></a>", &s).unwrap();
        assert!(!node_abstract_eq(&complex, &XmlValue::str("<a><b>1</b></a>")));
        let empty = parse_xml("<a></a>", &s).unwrap();
        assert!(node_abstract_eq(&empty, &XmlValue::List(XmlList::new())));
    }

    #[test]
    fn name_local_name_and_set_name() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<root attrib=\"value\"><inner>innerText</inner></root>", &s).unwrap();
        assert_eq!(node_local_name(&xml), Some("root".to_string()));
        assert_eq!(node_name(&xml).unwrap().local_name, "root");
        node_set_name(&xml, &QName::new(None, "newOuterName")).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<newOuterName attrib=\"value\"><inner>innerText</inner></newOuterName>"
        );
        node_set_name(&xml, &QName::new(Some("http://example.org"), "nameWithNs")).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<nameWithNs attrib=\"value\" xmlns=\"http://example.org\"><inner>innerText</inner></nameWithNs>"
        );
        let text = Node::text("justText");
        node_set_name(&text, &QName::new(None, "whatever")).unwrap();
        assert_eq!(text.borrow().value, "justText");
        assert!(text.borrow().name.is_none());
        let err = node_set_name(&xml, &QName::new(None, "1bad")).unwrap_err();
        assert_eq!(err.error_id(), ERR_INVALID_XML_NAME);
        assert_eq!(err.message, "Invalid XML name: 1bad.");
    }

    #[test]
    fn set_name_attribute_adds_parent_namespace() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<simpleName attrib=\"value\"><inner>innerText</inner></simpleName>", &s).unwrap();
        let attr = xml.borrow().attributes[0].clone();
        node_set_name(&attr, &QName::new(Some("http://foo.bar"), "otherattribname")).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<simpleName otherattribname=\"value\" xmlns=\"http://foo.bar\"><inner>innerText</inner></simpleName>"
        );
    }

    #[test]
    fn child_index_and_parent() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<root><a/><b><c/></b></root>", &s).unwrap();
        assert_eq!(node_child_index(&xml), -1);
        let a = xml.borrow().children[0].clone();
        let b = xml.borrow().children[1].clone();
        let c = b.borrow().children[0].clone();
        assert_eq!(node_child_index(&a), 0);
        assert_eq!(node_child_index(&b), 1);
        assert_eq!(node_child_index(&c), 0);
        assert!(Rc::ptr_eq(&node_parent(&c).unwrap(), &b));
        assert!(node_parent(&xml).is_none());
        let attr = Node::attribute(QName::new(None, "x"), "1");
        attach_attribute(&xml, attr.clone());
        assert_eq!(node_child_index(&attr), -1);
        assert!(Rc::ptr_eq(&node_parent(&attr).unwrap(), &xml));
    }

    #[test]
    fn normalize_merges_and_drops() {
        let root = Node::element(QName::new(None, "root"));
        attach(&root, Node::text("A"));
        attach(&root, Node::cdata("B"));
        attach(&root, Node::text("   "));
        attach(&root, Node::text("C"));
        let inner = Node::element(QName::new(None, "inner"));
        attach(&inner, Node::text("x"));
        attach(&inner, Node::text("y"));
        attach(&root, inner.clone());
        normalize_node(&root);
        let values: Vec<String> = root
            .borrow()
            .children
            .iter()
            .map(|child| child.borrow().value.clone())
            .collect();
        assert_eq!(values, vec!["AB   C".to_string(), "".to_string()]);
        assert_eq!(root.borrow().children[0].borrow().kind, NodeKind::Text);
        assert_eq!(inner.borrow().children.len(), 1);
        assert_eq!(inner.borrow().children[0].borrow().value, "xy");
        let root2 = Node::element(QName::new(None, "r2"));
        attach(&root2, Node::text("   "));
        normalize_node(&root2);
        assert!(root2.borrow().children.is_empty());
    }

    #[test]
    fn namespace_scope_helpers() {
        let s = XmlSettings::compact();
        let xml = parse_xml(
            "<root xmlns=\"urn:def\" xmlns:p=\"urn:p\"><child xmlns:q=\"urn:q\"><q:item/></child></root>",
            &s,
        )
        .unwrap();
        let child = xml.borrow().children[0].clone();
        let item = child.borrow().children[0].clone();
        let decls = namespace_declarations(&xml);
        assert_eq!(decls.len(), 2);
        assert_eq!(decls[0].prefix, None);
        assert_eq!(decls[0].uri, "urn:def");
        assert_eq!(decls[1].prefix.as_deref(), Some("p"));
        let scope = in_scope_namespaces(&item);
        assert!(scope
            .iter()
            .any(|ns| ns.prefix.as_deref() == Some("q") && ns.uri == "urn:q"));
        assert!(scope.iter().any(|ns| ns.uri == "urn:def"));
        assert!(scope.iter().any(|ns| ns.uri == "urn:p"));
        let q = namespace_for_prefix(&item, "q").unwrap();
        assert_eq!(q.uri, "urn:q");
        assert!(namespace_for_prefix(&item, "missing").is_none());
        assert_eq!(node_namespace(&item).unwrap().uri, "urn:q");
    }

    #[test]
    fn settings_flash_defaults() {
        let s = XmlSettings::flash_defaults();
        assert!(s.ignore_comments);
        assert!(s.ignore_whitespace);
        assert!(s.ignore_processing_instructions);
        assert!(s.pretty_printing);
        assert_eq!(s.pretty_indent, 2);
        assert!(!s.explicit_use_namespace);
    }

    #[test]
    fn ignore_whitespace_keeps_cdata() {
        let data = "<outer><first>  \t</first><second><![CDATA[\t]]></second><third><![CDATA[]]></third></outer>";
        let mut s = XmlSettings::compact();
        s.ignore_whitespace = true;
        let xml = Xml::parse_with_settings(data, s.clone()).unwrap();
        assert_eq!(
            xml.to_xml_string(),
            "<outer><first/><second><![CDATA[\t]]></second><third><![CDATA[]]></third></outer>"
        );
        s.ignore_whitespace = false;
        let xml = Xml::parse_with_settings(data, s).unwrap();
        assert_eq!(
            xml.to_xml_string(),
            "<outer><first>  \t</first><second><![CDATA[\t]]></second><third><![CDATA[]]></third></outer>"
        );
    }

    #[test]
    fn list_to_string_modes() {
        let s = XmlSettings::compact();
        let simple = parse_xml_list("<a>1</a>", &s).unwrap();
        assert_eq!(simple.to_string(), "1");
        let multi = parse_xml_list("<a>1</a><b>2</b>", &s).unwrap();
        assert_eq!(multi.to_string(), "<a>1</a>\n<b>2</b>");
        let attrs = Xml::parse_with_settings("<r x=\"1\" y=\"2\"/>", s.clone()).unwrap();
        assert_eq!(attrs.attributes().to_string(), "12");
        assert_eq!(XmlList::new().to_string(), "");
        assert_eq!(XmlList::new().to_xml_string(false), "");
    }

    #[test]
    fn list_attribute_queries() {
        let s = XmlSettings::compact();
        let outer = Xml::parse_with_settings(
            "<outer firstAttr=\"Hello\" sharedAttr=\"Outer level\"><firstChild sharedAttr=\"First child\" uniqueAttr=\"My unique string\"><nested sharedAttr=\"Nested elemeent\"/></firstChild><child sharedAttr=\"Second child\" secondChildAttr=\"Second child attr\"/><child sharedAttr=\"Third child\" thirdChildAttr=\"Third child attr\"/></outer>",
            s.clone(),
        )
        .unwrap();
        assert_eq!(outer.attribute("firstAttr").to_string(), "Hello");
        assert_eq!(outer.attribute("missingAttr").to_string(), "");
        assert_eq!(outer.attributes().to_string(), "HelloOuter level");
        assert_eq!(outer.attributes().len(), 2);
        let children = outer.child("child");
        assert_eq!(children.attributes().len(), 4);
        assert_eq!(
            children.attribute("sharedAttr").to_string(),
            "Second childThird child"
        );
        assert_eq!(XmlList::new().attributes().len(), 0);
    }

    #[test]
    fn wildcard_queries() {
        let s = XmlSettings::compact();
        let xml = Xml::parse_with_settings(
            "<animals x=\"y\" a=\"b\"><animal id=\"1\"><name>toto</name></animal><animal id=\"2\"><name>piggy</name></animal></animals>",
            s.clone(),
        )
        .unwrap();
        let attrs = xml.attribute("*");
        assert_eq!(attrs.len(), 2);
        let names: Vec<String> = attrs
            .0
            .iter()
            .map(|attribute| node_local_name(attribute).unwrap())
            .collect();
        assert_eq!(names, vec!["x".to_string(), "a".to_string()]);
        assert_eq!(xml.child("@*").len(), 2);
        assert_eq!(xml.child("*").len(), 2);
        let animals = xml.child("animal");
        let names_list = animals.child("*");
        assert_eq!(
            node_xml_to_string(&names_list.get(0).unwrap(), false, 2),
            "toto"
        );
        assert_eq!(
            node_xml_to_string(&names_list.get(1).unwrap(), false, 2),
            "piggy"
        );
    }

    #[test]
    fn descendants_document_order() {
        let s = XmlSettings::compact();
        let xml = Xml::parse_with_settings("<r a=\"1\"><x b=\"2\"><y/></x><z/></r>", s.clone()).unwrap();
        let all = xml.descendants(Some("*"));
        let names: Vec<String> = all
            .0
            .iter()
            .map(|node| node_local_name(node).unwrap())
            .collect();
        assert_eq!(names, vec!["x".to_string(), "y".to_string(), "z".to_string()]);
        let attrs = xml.descendants(Some("@*"));
        let attr_names: Vec<String> = attrs
            .0
            .iter()
            .map(|node| node_local_name(node).unwrap())
            .collect();
        assert_eq!(attr_names, vec!["a".to_string(), "b".to_string()]);
    }

    #[test]
    fn copy_is_deep_and_detached() {
        let s = XmlSettings::compact();
        let xml = Xml::parse_with_settings(
            "<xml><a test=\"it\">a</a><b><c>c1</c><c>c2</c></b></xml>",
            s.clone(),
        )
        .unwrap();
        let a = xml.child("a").get(0).unwrap();
        let copy = deep_copy(&a);
        assert!(!Rc::ptr_eq(&copy, &a));
        assert!(copy.borrow().parent().is_none());
        assert_eq!(node_to_xml_string(&copy, false), "<a test=\"it\">a</a>");
        let attr = copy.borrow().attributes[0].clone();
        assert!(Rc::ptr_eq(&attr.borrow().parent().unwrap(), &copy));
        let b = xml.child("b").get(0).unwrap();
        let b_copy = deep_copy(&b);
        let c_copy = b_copy.borrow().children[0].clone();
        assert!(Rc::ptr_eq(&c_copy.borrow().parent().unwrap(), &b_copy));
        assert!(!node_equals(&a, &b));
    }

    #[test]
    fn number_formatting_and_name_validation() {
        assert_eq!(flash_number_to_string(f64::NAN), "NaN");
        assert_eq!(flash_number_to_string(f64::INFINITY), "Infinity");
        assert_eq!(flash_number_to_string(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(flash_number_to_string(0.0), "0");
        assert_eq!(flash_number_to_string(-0.0), "0");
        assert_eq!(flash_number_to_string(42.0), "42");
        assert_eq!(flash_number_to_string(1.5), "1.5");
        assert!(is_xml_name("valid"));
        assert!(is_xml_name("_ok-1.2"));
        assert!(!is_xml_name(""));
        assert!(!is_xml_name("1bad"));
        assert!(!is_xml_name("has space"));
    }

    #[test]
    fn xml_list_constructor_from_string() {
        let s = XmlSettings::compact();
        let list = xml_list_new(&XmlValue::str("<a/><b/>"), &s).unwrap();
        assert_eq!(list.len(), 2);
        let single = xml_list_new(&XmlValue::str("<outer><inner>Hello</inner></outer>"), &s).unwrap();
        assert_eq!(single.len(), 1);
        assert_eq!(
            node_to_xml_string(&single.get(0).unwrap(), false),
            "<outer><inner>Hello</inner></outer>"
        );
        let empty = xml_list_new(&XmlValue::Null, &s).unwrap();
        assert_eq!(empty.len(), 0);
    }

    #[test]
    fn text_excludes_comments_and_pis() {
        let s = XmlSettings::all_visible();
        let xml = Xml::parse_with_settings("<a>A<!-- bla -->B<?something ?>C<b>D</b></a>", s).unwrap();
        assert_eq!(xml.text_value(), "ABC");
        assert_eq!(xml.text().len(), 3);
        assert_eq!(xml.children().len(), 6);
        assert_eq!(xml.child("unknown").text().to_string(), "");
    }

    #[test]
    fn cdata_counts_as_text() {
        let s = XmlSettings::all_visible();
        let xml = Xml::parse_with_settings("<a><![CDATA[x]]>y</a>", s).unwrap();
        assert_eq!(xml.text().len(), 2);
        assert_eq!(xml.text_value(), "xy");
        let cdata = xml.text().get(0).unwrap();
        node_set_name(&cdata, &QName::new(None, "renamed")).unwrap();
        assert_eq!(cdata.borrow().value, "x");
    }

    #[test]
    fn append_prepend_values_parse_strings() {
        let s = XmlSettings::compact();
        let root = parse_xml("<root/>", &s).unwrap();
        append_child_value(&root, &XmlValue::str("<a>1</a>"), &s, true).unwrap();
        prepend_child_value(&root, &XmlValue::str("<b>2</b>"), &s, true).unwrap();
        assert_eq!(node_to_xml_string(&root, false), "<root><b>2</b><a>1</a></root>");
        let a = root.borrow().children[1].clone();
        append_child_value(&root, &XmlValue::Node(a), &s, true).unwrap();
        assert_eq!(node_to_xml_string(&root, false), "<root><b>2</b><a>1</a></root>");
    }

    #[test]
    fn set_property_dispatches_attribute_and_children() {
        let s = XmlSettings::compact();
        let xml = parse_xml("<root><item>A</item></root>", &s).unwrap();
        node_set_property(&xml, "@name", &XmlValue::str("Hello"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<root name=\"Hello\"><item>A</item></root>"
        );
        node_set_property(&xml, "extra", &XmlValue::str("text"), &s).unwrap();
        assert_eq!(
            node_to_xml_string(&xml, false),
            "<root name=\"Hello\"><item>A</item><extra>text</extra></root>"
        );
    }

    #[test]
    fn comment_and_pi_serialization() {
        let comment = Node::comment(" some comment ");
        assert_eq!(node_to_xml_string(&comment, false), "<!-- some comment -->");
        let pi = Node::processing_instruction("target", "data");
        assert_eq!(node_to_xml_string(&pi, false), "<?target data?>");
        let empty_target = Node::processing_instruction("", "processing instruction! ");
        assert_eq!(
            node_to_xml_string(&empty_target, false),
            "<? processing instruction! ?>"
        );
    }
}
