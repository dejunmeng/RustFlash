#[derive(Clone, Copy)]
enum LegacyLinkKind {
    Parent,
    FirstChild,
    LastChild,
    PreviousSibling,
    NextSibling,
}

impl Avm2 {
    fn legacy_key(node: &avm2_e4x::NodeRef) -> usize {
        Rc::as_ptr(node) as usize
    }

    fn legacy_node_from_state(state: &XmlObjectState) -> Option<avm2_e4x::NodeRef> {
        match &state.value {
            avm2_e4x::XmlValue::Node(node) => Some(node.clone()),
            _ => None,
        }
    }

    fn legacy_node_from_key(&self, key: usize) -> Option<avm2_e4x::NodeRef> {
        let id = self.legacy_wrappers.get(&key).copied()?;
        let state = self.xml_state(id)?;
        Self::legacy_node_from_state(&state)
    }

    fn legacy_node_from_value(&self, value: &Value) -> Option<(avm2_e4x::NodeRef, XmlObjectState)> {
        let Value::Object(id) = value else {
            return None;
        };
        let state = self.xml_state(*id)?;
        if !state.legacy {
            return None;
        }
        Some((Self::legacy_node_from_state(&state)?, state))
    }

    fn legacy_info(
        node: &avm2_e4x::NodeRef,
        document: bool,
        ignore_white: bool,
    ) -> (u32, Option<String>, Option<String>) {
        if document {
            return (1, None, None);
        }
        let borrowed = node.borrow();
        match borrowed.kind {
            avm2_e4x::NodeKind::Element => {
                let name = borrowed.name.as_ref().map(|name| {
                    if let Some(prefix) = name.prefix.as_deref().filter(|p| !p.is_empty()) {
                        format!("{prefix}:{}", name.local_name)
                    } else {
                        name.local_name.clone()
                    }
                });
                (1, name, None)
            }
            avm2_e4x::NodeKind::Attribute => (
                2,
                borrowed.name.as_ref().map(|name| name.local_name.clone()),
                Some(borrowed.value.clone()),
            ),
            avm2_e4x::NodeKind::Text | avm2_e4x::NodeKind::CData => {
                (3, None, Some(borrowed.value.clone()))
            }
            avm2_e4x::NodeKind::Comment => (8, None, Some(borrowed.value.clone())),
            avm2_e4x::NodeKind::ProcessingInstruction => {
                (7, None, Some(borrowed.value.clone()))
            }
        }
    }

    fn legacy_wrapper_with_info(
        &mut self,
        node: avm2_e4x::NodeRef,
        document: bool,
        ignore_white: bool,
        node_type: u32,
        node_name: Option<String>,
        node_value: Option<String>,
    ) -> Value {
        let key = Self::legacy_key(&node);
        if let Some(id) = self.legacy_wrappers.get(&key) {
            return Value::Object(*id);
        }
        let class_name = if document { "XMLDocument" } else { "XMLNode" };
        let prototype = self
            .class_proto_obj(class_name)
            .or_else(|| self.class_proto_obj("Object"));
        let id = self.heap.allocate(ScriptObject {
            prototype,
            xml: Some(XmlObjectState {
                value: avm2_e4x::XmlValue::Node(node.clone()),
                settings: self.xml_settings.clone(),
                legacy: true,
                document,
                node_type,
                node_name,
                node_value,
                ignore_white,
                xml_decl: None,
                doc_type_decl: None,
            }),
            ..Default::default()
        });
        self.legacy_wrappers.insert(key, id);
        Value::Object(id)
    }

    fn legacy_node_wrapper(
        &mut self,
        node: avm2_e4x::NodeRef,
        document: bool,
        ignore_white: bool,
    ) -> Value {
        let (node_type, node_name, node_value) =
            Self::legacy_info(&node, document, ignore_white);
        self.legacy_wrapper_with_info(
            node,
            document,
            ignore_white,
            node_type,
            node_name,
            node_value,
        )
    }

    fn legacy_sync_children(&mut self, node: &avm2_e4x::NodeRef) {
        let key = Self::legacy_key(node);
        let Some(array_id) = self.legacy_children.get(&key).copied() else {
            return;
        };
        let children = node.borrow().children.clone();
        let values: Vec<Value> = children
            .iter()
            .map(|child| self.legacy_node_wrapper(child.clone(), false, false))
            .collect();
        let entries: Vec<(usize, Value)> = values
            .into_iter()
            .enumerate()
            .map(|(index, value)| (index, value))
            .collect();
        self.array_write_sparse(array_id, entries, children.len());
    }

    fn legacy_children_array(&mut self, node: &avm2_e4x::NodeRef) -> ObjId {
        let key = Self::legacy_key(node);
        self.legacy_sync_children(node);
        if let Some(id) = self.legacy_children.get(&key) {
            return *id;
        }
        let children = node.borrow().children.clone();
        let values: Vec<Value> = children
            .iter()
            .map(|child| self.legacy_node_wrapper(child.clone(), false, false))
            .collect();
        let length = values.len();
        let array = self.new_array_with(values, Some(length));
        let Value::Object(array_id) = array else {
            unreachable!();
        };
        self.legacy_children.insert(key, array_id);
        self.legacy_child_owner.insert(array_id, key);
        array_id
    }

    fn legacy_qname(name: &str) -> avm2_e4x::QName {
        if let Some((prefix, local)) = name.split_once(':') {
            avm2_e4x::QName::with_prefix(None, local, Some(prefix))
        } else {
            avm2_e4x::QName::new(None, name)
        }
    }

    fn legacy_attribute_name(name: &avm2_e4x::QName) -> String {
        if let Some(prefix) = name.prefix.as_deref().filter(|p| !p.is_empty()) {
            format!("{prefix}:{}", name.local_name)
        } else {
            name.local_name.clone()
        }
    }

    fn legacy_refresh_attributes(&mut self, node: &avm2_e4x::NodeRef) {
        let key = Self::legacy_key(node);
        let Some(array_id) = self.legacy_attributes.get(&key).copied() else {
            return;
        };
        let attributes = node.borrow().attributes.clone();
        let declarations = node.borrow().ns_declarations.clone();
        if let Some(obj) = self.heap.get_mut(array_id) {
            obj.props.clear();
        }
        for attribute in attributes {
            let borrowed = attribute.borrow();
            let (Some(name), value) = (borrowed.name.clone(), borrowed.value.clone()) else {
                continue;
            };
            self.heap.set_prop(
                array_id,
                Rc::from(Self::legacy_attribute_name(&name)),
                Value::String(Rc::from(value)),
            );
        }
        for (prefix, uri) in declarations {
            let name = match prefix.as_deref().filter(|p| !p.is_empty()) {
                Some(prefix) => format!("xmlns:{prefix}"),
                None => "xmlns".to_string(),
            };
            self.heap
                .set_prop(array_id, Rc::from(name), Value::String(Rc::from(uri)));
        }
    }

    fn legacy_attributes_object(&mut self, node: &avm2_e4x::NodeRef) -> ObjId {
        let key = Self::legacy_key(node);
        if let Some(id) = self.legacy_attributes.get(&key) {
            return *id;
        }
        let prototype = self.class_proto_obj("Object");
        let id = self.heap.allocate(ScriptObject {
            prototype,
            ..Default::default()
        });
        self.legacy_attributes.insert(key, id);
        self.legacy_refresh_attributes(node);
        id
    }

    fn legacy_escape_xml(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
            .replace('"', "&quot;")
            .replace('\'', "&apos;")
    }

    fn legacy_namespace_for_prefix(
        &mut self,
        node: &avm2_e4x::NodeRef,
        prefix: &str,
    ) -> Option<String> {
        let attributes = self.legacy_attributes_object(node);
        let props = self
            .heap
            .get(attributes)
            .map(|obj| obj.props.clone())
            .unwrap_or_default();
        for (name, value) in props {
            if let Some(candidate) = name.strip_prefix("xmlns:") {
                if candidate == prefix {
                    return Some(self.value_to_string(&value));
                }
            }
        }
        let parent = node.borrow().parent();
        parent.and_then(|parent| self.legacy_namespace_for_prefix(&parent, prefix))
    }

    fn legacy_prefix_for_namespace(
        &mut self,
        node: &avm2_e4x::NodeRef,
        namespace: &str,
    ) -> Option<String> {
        let attributes = self.legacy_attributes_object(node);
        let props = self
            .heap
            .get(attributes)
            .map(|obj| obj.props.clone())
            .unwrap_or_default();
        for (name, value) in props {
            if let Some(prefix) = name.strip_prefix("xmlns:") {
                if self.value_to_string(&value) == namespace {
                    return Some(prefix.to_string());
                }
            }
        }
        let parent = node.borrow().parent();
        parent.and_then(|parent| self.legacy_prefix_for_namespace(&parent, namespace))
    }

    fn legacy_namespace_uri(&mut self, node: &avm2_e4x::NodeRef, state: &XmlObjectState) -> Option<String> {
        if let Some(name) = state.node_name.as_deref() {
            if let Some((prefix, _)) = name.split_once(':') {
                if !prefix.is_empty() {
                    return self.legacy_namespace_for_prefix(node, prefix);
                }
            }
        }
        let mut current = Some(node.clone());
        while let Some(current_node) = current {
            let attributes = self.legacy_attributes_object(&current_node);
            if let Some(value) = self.heap.lookup(attributes, "xmlns") {
                let uri = self.value_to_string(&value);
                if !uri.is_empty() {
                    return Some(uri);
                }
            }
            current = current_node.borrow().parent();
        }
        None
    }

    fn legacy_child_state(&mut self, node: &avm2_e4x::NodeRef) -> XmlObjectState {
        let wrapper = self.legacy_node_wrapper(node.clone(), false, false);
        let Value::Object(id) = wrapper else {
            unreachable!();
        };
        self.xml_state(id).unwrap_or_else(|| XmlObjectState {
            value: avm2_e4x::XmlValue::Node(node.clone()),
            settings: self.xml_settings.clone(),
            legacy: true,
            document: false,
            node_type: 1,
            node_name: None,
            node_value: None,
            ignore_white: false,
            xml_decl: None,
            doc_type_decl: None,
        })
    }

    fn legacy_wrapper_id(&mut self, node: &avm2_e4x::NodeRef, state: &XmlObjectState) -> ObjId {
        let key = Self::legacy_key(node);
        if let Some(id) = self.legacy_wrappers.get(&key) {
            return *id;
        }
        let value = self.legacy_node_wrapper(node.clone(), state.document, state.ignore_white);
        let Value::Object(id) = value else {
            unreachable!();
        };
        id
    }

    fn legacy_call_script_override(
        &mut self,
        abc: &abc::AbcFile,
        wrapper: ObjId,
        name: &str,
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        let Some(function) = self.heap.lookup(wrapper, name) else {
            return Ok(None);
        };
        let is_script_override = match &function {
            Value::Object(function_id) => self
                .heap
                .get(*function_id)
                .map(|obj| obj.script_method.is_some() && obj.legacy_op.is_none())
                .unwrap_or(false),
            _ => false,
        };
        if !is_script_override {
            return Ok(None);
        }
        Ok(Some(self.call_value(
            abc,
            function,
            Value::Object(wrapper),
            Vec::new(),
            offset,
        )?))
    }

    fn legacy_node_to_string(
        &mut self,
        abc: &abc::AbcFile,
        node: &avm2_e4x::NodeRef,
        state: &XmlObjectState,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        let wrapper = self.legacy_wrapper_id(node, state);
        if let Some(result) =
            self.legacy_call_script_override(abc, wrapper, "toString", offset)?
        {
            return Ok(self.value_to_string(&result));
        }
        self.legacy_node_to_string_native(abc, node, state, offset)
    }

    fn legacy_node_to_string_native(
        &mut self,
        abc: &abc::AbcFile,
        node: &avm2_e4x::NodeRef,
        state: &XmlObjectState,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        if state.document {
            let mut result = String::new();
            if let Some(decl) = &state.xml_decl {
                result.push_str(decl);
            }
            if let Some(decl) = &state.doc_type_decl {
                result.push_str(decl);
            }
            let wrapper = self.legacy_wrapper_id(node, state);
            let has_children = if let Some(value) = self
                .legacy_call_script_override(abc, wrapper, "hasChildNodes", offset)?
            {
                value.as_bool()
            } else {
                self.legacy_first_child_node(node).is_some()
            };
            if !has_children {
                result.push_str("<>");
                return Ok(result);
            }
            let mut child = self.legacy_first_child_node(node);
            let mut count = 0;
            while let Some(current) = child {
                let child_state = self.legacy_child_state(&current);
                result.push_str(&self.legacy_node_to_string(
                    abc, &current, &child_state, offset,
                )?);
                child = self.legacy_next_sibling_node(&current);
                count += 1;
                if count > 1024 {
                    break;
                }
            }
            return Ok(result);
        }
        if state.node_type != 1 {
            return Ok(Self::legacy_escape_xml(
                state.node_value.as_deref().unwrap_or(""),
            ));
        }
        let mut result = String::new();
        if let Some(name) = state.node_name.as_deref() {
            result.push('<');
            result.push_str(name);
        }
        let attributes = self.legacy_attributes_object(node);
        let props = self
            .heap
            .get(attributes)
            .map(|obj| obj.props.clone())
            .unwrap_or_default();
        for (name, value) in props {
            if name.is_empty() {
                continue;
            }
            result.push(' ');
            result.push_str(&name);
            result.push_str("=\"");
            result.push_str(&Self::legacy_escape_xml(&self.value_to_string(&value)));
            result.push('"');
        }
        let wrapper = self.legacy_wrapper_id(node, state);
        let has_children = if let Some(value) = self
            .legacy_call_script_override(abc, wrapper, "hasChildNodes", offset)?
        {
            value.as_bool()
        } else {
            self.legacy_first_child_node(node).is_some()
        };
        if !has_children {
            if state.node_name.is_some() {
                result.push_str(" />");
            }
            return Ok(result);
        }
        if state.node_name.is_some() {
            result.push('>');
        }
        let children = node.borrow().children.clone();
        for child in children {
            let child_state = self.legacy_child_state(&child);
            result.push_str(&self.legacy_node_to_string(
                abc, &child, &child_state, offset,
            )?);
        }
        if let Some(name) = state.node_name.as_deref() {
            result.push_str("</");
            result.push_str(name);
            result.push('>');
        }
        Ok(result)
    }

    fn legacy_link_override(
        &self,
        node: &avm2_e4x::NodeRef,
        kind: LegacyLinkKind,
    ) -> Option<Option<avm2_e4x::NodeRef>> {
        let overrides = self.legacy_links.get(&Self::legacy_key(node))?;
        match kind {
            LegacyLinkKind::Parent => overrides.parent_node.clone(),
            LegacyLinkKind::FirstChild => overrides.first_child.clone(),
            LegacyLinkKind::LastChild => overrides.last_child.clone(),
            LegacyLinkKind::PreviousSibling => overrides.previous_sibling.clone(),
            LegacyLinkKind::NextSibling => overrides.next_sibling.clone(),
        }
    }

    fn legacy_set_link(
        &mut self,
        node: &avm2_e4x::NodeRef,
        kind: LegacyLinkKind,
        value: Option<avm2_e4x::NodeRef>,
    ) {
        let key = Self::legacy_key(node);
        let mut overrides = self.legacy_links.get(&key).cloned().unwrap_or_default();
        match kind {
            LegacyLinkKind::Parent => overrides.parent_node = Some(value),
            LegacyLinkKind::FirstChild => overrides.first_child = Some(value),
            LegacyLinkKind::LastChild => overrides.last_child = Some(value),
            LegacyLinkKind::PreviousSibling => overrides.previous_sibling = Some(value),
            LegacyLinkKind::NextSibling => overrides.next_sibling = Some(value),
        }
        self.legacy_links.insert(key, overrides);
    }

    fn legacy_first_child_node(&self, node: &avm2_e4x::NodeRef) -> Option<avm2_e4x::NodeRef> {
        if let Some(override_value) = self.legacy_link_override(node, LegacyLinkKind::FirstChild) {
            return override_value;
        }
        node.borrow().children.first().cloned()
    }

    fn legacy_next_sibling_node(&self, node: &avm2_e4x::NodeRef) -> Option<avm2_e4x::NodeRef> {
        if let Some(override_value) = self.legacy_link_override(node, LegacyLinkKind::NextSibling) {
            return override_value;
        }
        let parent = node.borrow().parent()?;
        let siblings = parent.borrow().children.clone();
        let index = siblings.iter().position(|candidate| Rc::ptr_eq(candidate, node))?;
        siblings.get(index + 1).cloned()
    }

    fn legacy_sibling(&mut self, node: &avm2_e4x::NodeRef, next: bool) -> Value {
        let kind = if next {
            LegacyLinkKind::NextSibling
        } else {
            LegacyLinkKind::PreviousSibling
        };
        if let Some(override_value) = self.legacy_link_override(node, kind) {
            return match override_value {
                Some(sibling) => self.legacy_node_wrapper(sibling, false, false),
                None => Value::Null,
            };
        }
        let Some(parent) = node.borrow().parent() else {
            return Value::Null;
        };
        let siblings = parent.borrow().children.clone();
        let Some(index) = siblings
            .iter()
            .position(|candidate| Rc::ptr_eq(candidate, node))
        else {
            return Value::Null;
        };
        let sibling = if next {
            index.checked_add(1).and_then(|i| siblings.get(i))
        } else {
            index.checked_sub(1).and_then(|i| siblings.get(i))
        };
        match sibling {
            Some(sibling) => self.legacy_node_wrapper(sibling.clone(), false, false),
            None => Value::Null,
        }
    }

    fn legacy_xml_get_property(
        &mut self,
        id: ObjId,
        state: &XmlObjectState,
        name: &str,
    ) -> Result<Option<Value>, Avm2Error> {
        let Some(node) = Self::legacy_node_from_state(state) else {
            return Ok(None);
        };
        let value = match name {
            "nodeType" => Value::Number(state.node_type as f64),
            "nodeName" => state
                .node_name
                .as_ref()
                .map(|name| Value::String(Rc::from(name.as_str())))
                .unwrap_or(Value::Null),
            "nodeValue" => state
                .node_value
                .as_ref()
                .map(|value| Value::String(Rc::from(value.as_str())))
                .unwrap_or(Value::Null),
            "childNodes" => Value::Object(self.legacy_children_array(&node)),
            "attributes" => Value::Object(self.legacy_attributes_object(&node)),
            "firstChild" => match self.legacy_first_child_node(&node) {
                Some(child) => self.legacy_node_wrapper(child, false, false),
                None => Value::Null,
            },
            "lastChild" => {
                if let Some(override_value) =
                    self.legacy_link_override(&node, LegacyLinkKind::LastChild)
                {
                    match override_value {
                        Some(child) => self.legacy_node_wrapper(child, false, false),
                        None => Value::Null,
                    }
                } else {
                    match node.borrow().children.last() {
                        Some(child) => self.legacy_node_wrapper(child.clone(), false, false),
                        None => Value::Null,
                    }
                }
            }
            "parentNode" => {
                if let Some(override_value) =
                    self.legacy_link_override(&node, LegacyLinkKind::Parent)
                {
                    match override_value {
                        Some(parent) => self.legacy_node_wrapper(parent, false, false),
                        None => Value::Null,
                    }
                } else {
                    match node.borrow().parent() {
                        Some(parent) => self.legacy_node_wrapper(parent, false, false),
                        None => Value::Null,
                    }
                }
            }
            "previousSibling" => self.legacy_sibling(&node, false),
            "nextSibling" => self.legacy_sibling(&node, true),
            "localName" => match state.node_name.as_deref() {
                Some(name) => Value::String(Rc::from(
                    name.rsplit_once(':')
                        .map(|(_, local)| local)
                        .unwrap_or(name),
                )),
                None => Value::Null,
            },
            "prefix" => match state.node_name.as_deref() {
                Some(name) => Value::String(Rc::from(
                    name.split_once(':')
                        .map(|(prefix, _)| prefix)
                        .unwrap_or(""),
                )),
                None => Value::Null,
            },
            "namespaceURI" => match self.legacy_namespace_uri(&node, state) {
                Some(uri) => Value::String(Rc::from(uri)),
                None => Value::Null,
            },
            "ignoreWhite" if state.document => Value::Bool(state.ignore_white),
            "xmlDecl" if state.document => state
                .xml_decl
                .as_ref()
                .map(|value| Value::String(Rc::from(value.as_str())))
                .unwrap_or(Value::Null),
            "docTypeDecl" if state.document => state
                .doc_type_decl
                .as_ref()
                .map(|value| Value::String(Rc::from(value.as_str())))
                .unwrap_or(Value::Null),
            _ => return Ok(None),
        };
        let _ = id;
        Ok(Some(value))
    }

    fn legacy_xml_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        state: &XmlObjectState,
        name: &str,
        value: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let Some(node) = Self::legacy_node_from_state(state) else {
            return Ok(false);
        };
        macro_rules! set_legacy_link {
            ($kind:expr) => {{
                let new_node = if matches!(&value, Value::Null | Value::Undefined) {
                    None
                } else {
                    self.legacy_node_from_value(&value).map(|(node, _)| node)
                };
                self.legacy_set_link(&node, $kind, new_node);
            }};
        }
        match name {
            "nodeName" => {
                let new_name = if matches!(value, Value::Null | Value::Undefined) {
                    None
                } else {
                    Some(self.coerce_to_string_vm(abc, &value, offset, 0)?)
                };
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(state) = obj.xml.as_mut() {
                        state.node_name = new_name.clone();
                    }
                }
                if state.node_type == 1 && !state.document {
                    let mut borrowed = node.borrow_mut();
                    borrowed.name = new_name.map(|name| {
                        if let Some((prefix, local)) = name.split_once(':') {
                            avm2_e4x::QName {
                                uri: borrowed
                                    .name
                                    .as_ref()
                                    .and_then(|old| old.uri.clone()),
                                local_name: local.to_string(),
                                prefix: Some(prefix.to_string()),
                            }
                        } else {
                            avm2_e4x::QName {
                                uri: borrowed
                                    .name
                                    .as_ref()
                                    .and_then(|old| old.uri.clone()),
                                local_name: name,
                                prefix: None,
                            }
                        }
                    });
                }
            }
            "nodeValue" => {
                let new_value = if matches!(value, Value::Null | Value::Undefined) {
                    None
                } else {
                    Some(self.coerce_to_string_vm(abc, &value, offset, 0)?)
                };
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(state) = obj.xml.as_mut() {
                        state.node_value = new_value.clone();
                    }
                }
                if let Some(value) = new_value {
                    node.borrow_mut().value = value;
                }
            }
            "attributes" => {
                if let Value::Object(attributes) = value {
                    self.legacy_attributes
                        .insert(Self::legacy_key(&node), attributes);
                }
            }
            "ignoreWhite" if state.document => {
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(state) = obj.xml.as_mut() {
                        state.ignore_white = value.as_bool();
                    }
                }
            }
            "xmlDecl" if state.document => {
                let decl = if matches!(value, Value::Null | Value::Undefined) {
                    None
                } else {
                    Some(self.coerce_to_string_vm(abc, &value, offset, 0)?)
                };
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(state) = obj.xml.as_mut() {
                        state.xml_decl = decl;
                    }
                }
            }
            "docTypeDecl" if state.document => {
                let decl = if matches!(value, Value::Null | Value::Undefined) {
                    None
                } else {
                    Some(self.coerce_to_string_vm(abc, &value, offset, 0)?)
                };
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(state) = obj.xml.as_mut() {
                        state.doc_type_decl = decl;
                    }
                }
            }
            "parentNode" => set_legacy_link!(LegacyLinkKind::Parent),
            "firstChild" => set_legacy_link!(LegacyLinkKind::FirstChild),
            "lastChild" => set_legacy_link!(LegacyLinkKind::LastChild),
            "previousSibling" => set_legacy_link!(LegacyLinkKind::PreviousSibling),
            "nextSibling" => set_legacy_link!(LegacyLinkKind::NextSibling),
            "childNodes" => {}
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn legacy_detach_node(&mut self, node: &avm2_e4x::NodeRef) {
        let parent = node.borrow().parent();
        if let Some(parent) = parent {
            parent.borrow_mut().children.retain(|child| !Rc::ptr_eq(child, node));
            self.legacy_sync_children(&parent);
        }
        node.borrow_mut().parent = None;
    }

    fn legacy_append_node(
        &mut self,
        parent: &avm2_e4x::NodeRef,
        child: &avm2_e4x::NodeRef,
    ) {
        if child.borrow().parent().is_some_and(|old| Rc::ptr_eq(&old, parent)) {
            return;
        }
        self.legacy_detach_node(child);
        child.borrow_mut().parent = Some(Rc::downgrade(parent));
        parent.borrow_mut().children.push(child.clone());
        self.legacy_sync_children(parent);
    }

    fn legacy_insert_node(
        &mut self,
        parent: &avm2_e4x::NodeRef,
        child: &avm2_e4x::NodeRef,
        before: Option<&avm2_e4x::NodeRef>,
    ) {
        let Some(before) = before else {
            self.legacy_append_node(parent, child);
            return;
        };
        self.legacy_detach_node(child);
        let index = parent
            .borrow()
            .children
            .iter()
            .position(|candidate| Rc::ptr_eq(candidate, before))
            .unwrap_or_else(|| parent.borrow().children.len());
        child.borrow_mut().parent = Some(Rc::downgrade(parent));
        parent.borrow_mut().children.insert(index, child.clone());
        self.legacy_sync_children(parent);
    }

    fn legacy_remove_node(&mut self, node: &avm2_e4x::NodeRef) {
        self.legacy_detach_node(node);
    }

    fn legacy_clone_node(
        &mut self,
        node: &avm2_e4x::NodeRef,
        state: &XmlObjectState,
        deep: bool,
    ) -> Value {
        let cloned = if deep {
            avm2_e4x::deep_copy(node)
        } else {
            let mut data = node.borrow().clone();
            data.children.clear();
            data.parent = None;
            data.attributes = data
                .attributes
                .iter()
                .map(avm2_e4x::deep_copy)
                .collect();
            Rc::new(RefCell::new(data))
        };
        cloned.borrow_mut().parent = None;
        self.legacy_wrapper_with_info(
            cloned,
            false,
            state.ignore_white,
            state.node_type,
            state.node_name.clone(),
            state.node_value.clone(),
        )
    }

    fn legacy_parse_xml(
        &mut self,
        id: ObjId,
        input: &str,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let state = self.xml_state(id).ok_or(Avm2Error::NotAnObject { offset })?;
        let node = Self::legacy_node_from_state(&state)
            .ok_or(Avm2Error::NotAnObject { offset })?;
        let mut settings = avm2_e4x::XmlSettings::flash_defaults();
        settings.ignore_whitespace = state.ignore_white;
        settings.pretty_printing = false;
        let wrapped = format!(
            "<xml xmlns:xml=\"http://www.w3.org/XML/1998/namespace\">{input}</xml>"
        );
        let root = avm2_e4x::parse_xml(&wrapped, &settings)
            .map_err(|error| self.xml_error(error, offset))?;
        let children = root.borrow().children.clone();
        {
            let mut borrowed = node.borrow_mut();
            borrowed.children.clear();
            borrowed.attributes.clear();
            borrowed.ns_declarations.clear();
        }
        for child in children {
            child.borrow_mut().parent = Some(Rc::downgrade(&node));
            node.borrow_mut().children.push(child);
        }
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(state) = obj.xml.as_mut() {
                state.node_type = 1;
                state.node_name = None;
                state.node_value = None;
            }
        }
        self.legacy_sync_children(&node);
        self.legacy_refresh_attributes(&node);
        Ok(())
    }

    fn legacy_new_element(&mut self, name: &str) -> Value {
        let qname = Self::legacy_qname(name);
        let node = avm2_e4x::Node::element(qname);
        self.legacy_wrapper_with_info(
            node,
            false,
            false,
            1,
            Some(name.to_string()),
            None,
        )
    }

    fn legacy_new_text(&mut self, node_type: u32, input: &str) -> Value {
        let node = match node_type {
            4 => avm2_e4x::Node::cdata(input),
            7 => avm2_e4x::Node::processing_instruction("", input),
            8 => avm2_e4x::Node::comment(input),
            _ => avm2_e4x::Node::text(input),
        };
        self.legacy_wrapper_with_info(
            node,
            false,
            false,
            node_type,
            None,
            Some(input.to_string()),
        )
    }

    fn init_legacy_instance(
        &mut self,
        abc: &abc::AbcFile,
        ci: usize,
        instance: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let class_name = if self.class_is_kind(ci, "XMLDocument") {
            "XMLDocument"
        } else if self.class_is_kind(ci, "XMLNode") {
            "XMLNode"
        } else {
            return Ok(());
        };
        let value = self.construct_legacy_xml(abc, class_name, args, offset)?;
        let Value::Object(source) = value else {
            return Ok(());
        };
        let Some(state) = self.xml_state(source) else {
            return Ok(());
        };
        let Some(node) = Self::legacy_node_from_state(&state) else {
            return Ok(());
        };
        if let Some(obj) = self.heap.get_mut(instance) {
            obj.xml = Some(state);
        }
        self.legacy_wrappers
            .insert(Self::legacy_key(&node), instance);
        Ok(())
    }

    fn construct_legacy_xml(
        &mut self,
        abc: &abc::AbcFile,
        class_name: &str,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if class_name == "XMLDocument" {
            let node = avm2_e4x::Node::element(avm2_e4x::QName::new(None, "#document"));
            let value = self.legacy_wrapper_with_info(node, true, false, 1, None, None);
            let input = args.first().cloned().unwrap_or(Value::Null);
            if !matches!(input, Value::Null | Value::Undefined) {
                let input = self.coerce_to_string_vm(abc, &input, offset, 0)?;
                let Value::Object(id) = value else {
                    unreachable!();
                };
                self.legacy_parse_xml(id, &input, offset)?;
            }
            return Ok(value);
        }
        let node_type = args.first().map(Value::as_uint32).unwrap_or(1);
        let input = args
            .get(1)
            .cloned()
            .unwrap_or_else(|| Value::String(Rc::from("")));
        let input = self.coerce_to_string_vm(abc, &input, offset, 0)?;
        if node_type == 1 {
            return Ok(self.legacy_new_element(&input));
        }
        Ok(self.legacy_new_text(node_type, &input))
    }

    fn call_legacy_xml_op(
        &mut self,
        abc: &abc::AbcFile,
        op: LegacyXmlOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = this else {
            return Ok(Value::Undefined);
        };
        let Some(state) = self.xml_state(*id) else {
            return Ok(Value::Undefined);
        };
        let Some(node) = Self::legacy_node_from_state(&state) else {
            return Ok(Value::Undefined);
        };
        macro_rules! arg_string {
            ($index:expr) => {
                match args.get($index) {
                    Some(value) => self.coerce_to_string_vm(abc, value, offset, 0),
                    None => Ok(String::new()),
                }
            };
        }
        match op {
            LegacyXmlOp::ToString | LegacyXmlOp::ToXmlString => Ok(Value::String(Rc::from(
                self.legacy_node_to_string(abc, &node, &state, offset)?,
            ))),
            LegacyXmlOp::HasChildNodes => Ok(Value::Bool(
                self.legacy_first_child_node(&node).is_some(),
            )),
            LegacyXmlOp::CloneNode => {
                let deep = args.first().map(Value::as_bool).unwrap_or(false);
                Ok(self.legacy_clone_node(&node, &state, deep))
            }
            LegacyXmlOp::RemoveNode => {
                self.legacy_remove_node(&node);
                Ok(Value::Undefined)
            }
            LegacyXmlOp::AppendChild => {
                if let Some((child, _)) = args.first().and_then(|value| self.legacy_node_from_value(value)) {
                    self.legacy_append_node(&node, &child);
                }
                Ok(Value::Undefined)
            }
            LegacyXmlOp::InsertBefore => {
                if let Some((child, _)) = args.first().and_then(|value| self.legacy_node_from_value(value)) {
                    let before = args.get(1).and_then(|value| self.legacy_node_from_value(value)).map(|(node, _)| node);
                    self.legacy_insert_node(&node, &child, before.as_ref());
                }
                Ok(Value::Undefined)
            }
            LegacyXmlOp::ReplaceChild => {
                if let Some((child, _)) = args.first().and_then(|value| self.legacy_node_from_value(value)) {
                    if let Some((old, _)) = args.get(1).and_then(|value| self.legacy_node_from_value(value)) {
                        self.legacy_detach_node(&old);
                        self.legacy_insert_node(&node, &child, Some(&old));
                    }
                }
                Ok(Value::Undefined)
            }
            LegacyXmlOp::GetNamespaceForPrefix => {
                let prefix = arg_string!(0)?;
                Ok(self
                    .legacy_namespace_for_prefix(&node, &prefix)
                    .map(|uri| Value::String(Rc::from(uri)))
                    .unwrap_or(Value::Null))
            }
            LegacyXmlOp::GetPrefixForNamespace => {
                let namespace = arg_string!(0)?;
                Ok(self
                    .legacy_prefix_for_namespace(&node, &namespace)
                    .map(|prefix| Value::String(Rc::from(prefix)))
                    .unwrap_or(Value::Null))
            }
            LegacyXmlOp::CreateElement => {
                let name = arg_string!(0)?;
                Ok(self.legacy_new_element(&name))
            }
            LegacyXmlOp::CreateTextNode => {
                let text = arg_string!(0)?;
                Ok(self.legacy_new_text(3, &text))
            }
            LegacyXmlOp::CreateCDATASection => {
                let text = arg_string!(0)?;
                Ok(self.legacy_new_text(4, &text))
            }
            LegacyXmlOp::CreateComment => {
                let text = arg_string!(0)?;
                Ok(self.legacy_new_text(8, &text))
            }
            LegacyXmlOp::ParseXml => {
                let input = arg_string!(0)?;
                self.legacy_parse_xml(*id, &input, offset)?;
                Ok(Value::Undefined)
            }
            LegacyXmlOp::GetAttribute => {
                let name = arg_string!(0)?;
                let attributes = self.legacy_attributes_object(&node);
                Ok(self
                    .heap
                    .lookup(attributes, &name)
                    .unwrap_or(Value::Null))
            }
            LegacyXmlOp::SetAttribute => {
                let name = arg_string!(0)?;
                let value = arg_string!(1)?;
                let attributes = self.legacy_attributes_object(&node);
                self.heap
                    .set_prop(attributes, Rc::from(name.clone()), Value::String(Rc::from(value.clone())));
                let qname = Self::legacy_qname(&name);
                let mut borrowed = node.borrow_mut();
                if let Some(attribute) = borrowed.attributes.iter_mut().find(|attribute| {
                    attribute.borrow().name.as_ref() == Some(&qname)
                }) {
                    attribute.borrow_mut().value = value;
                } else {
                    let attribute = avm2_e4x::Node::attribute(qname, &value);
                    attribute.borrow_mut().parent = Some(Rc::downgrade(&node));
                    borrowed.attributes.push(attribute);
                }
                drop(borrowed);
                self.legacy_refresh_attributes(&node);
                Ok(Value::Undefined)
            }
            LegacyXmlOp::RemoveAttribute => {
                let name = arg_string!(0)?;
                let attributes = self.legacy_attributes_object(&node);
                self.heap.delete_prop(attributes, &name);
                node.borrow_mut().attributes.retain(|attribute| {
                    attribute.borrow().name.as_ref().map(|qname| {
                        Self::legacy_attribute_name(qname) != name
                    }).unwrap_or(true)
                });
                self.legacy_refresh_attributes(&node);
                Ok(Value::Undefined)
            }
            LegacyXmlOp::HasAttribute => {
                let name = arg_string!(0)?;
                let attributes = self.legacy_attributes_object(&node);
                Ok(Value::Bool(self.heap.lookup(attributes, &name).is_some()))
            }
            LegacyXmlOp::SetNotification => {
                let key = Self::legacy_key(&node);
                match args.first() {
                    Some(Value::Object(_)) => {
                        self.xml_notifications
                            .insert(key, args.first().cloned().unwrap());
                    }
                    _ => {
                        self.xml_notifications.remove(&key);
                    }
                }
                Ok(Value::Undefined)
            }
        }
    }

    fn add_legacy_xml_method(&mut self, class_name: &str, name: &str, op: LegacyXmlOp) {
        let Some(prototype) = self.class_proto_obj(class_name) else {
            return;
        };
        let id = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::XmlDispatch),
            legacy_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(prototype) {
            obj.non_enumerable.push(Rc::from(name));
        }
        self.heap
            .set_prop(prototype, Rc::from(name), Value::Object(id));
    }

    fn register_legacy_xml_builtins(&mut self) {
        let methods = [
            ("toString", LegacyXmlOp::ToString),
            ("toXMLString", LegacyXmlOp::ToXmlString),
            ("hasChildNodes", LegacyXmlOp::HasChildNodes),
            ("cloneNode", LegacyXmlOp::CloneNode),
            ("removeNode", LegacyXmlOp::RemoveNode),
            ("insertBefore", LegacyXmlOp::InsertBefore),
            ("appendChild", LegacyXmlOp::AppendChild),
            ("replaceChild", LegacyXmlOp::ReplaceChild),
            ("getNamespaceForPrefix", LegacyXmlOp::GetNamespaceForPrefix),
            ("getPrefixForNamespace", LegacyXmlOp::GetPrefixForNamespace),
            ("createElement", LegacyXmlOp::CreateElement),
            ("createTextNode", LegacyXmlOp::CreateTextNode),
            ("createCDATASection", LegacyXmlOp::CreateCDATASection),
            ("createComment", LegacyXmlOp::CreateComment),
            ("parseXML", LegacyXmlOp::ParseXml),
            ("getAttribute", LegacyXmlOp::GetAttribute),
            ("setAttribute", LegacyXmlOp::SetAttribute),
            ("removeAttribute", LegacyXmlOp::RemoveAttribute),
            ("hasAttribute", LegacyXmlOp::HasAttribute),
            ("setNotification", LegacyXmlOp::SetNotification),
        ];
        for class_name in ["XMLNode", "XMLDocument"] {
            for (name, op) in methods {
                self.add_legacy_xml_method(class_name, name, op);
            }
        }
        for class_name in ["XML", "XMLList"] {
            self.add_legacy_xml_method(class_name, "setNotification", LegacyXmlOp::SetNotification);
        }
        for (name, value) in [
            ("ELEMENT_NODE", 1),
            ("ATTRIBUTE_NODE", 2),
            ("TEXT_NODE", 3),
            ("CDATA_NODE", 4),
            ("ENTITY_REFERENCE_NODE", 5),
            ("ENTITY_NODE", 6),
            ("PROCESSING_INSTRUCTION_NODE", 7),
            ("COMMENT_NODE", 8),
            ("DOCUMENT_NODE", 9),
            ("DOCUMENT_TYPE_NODE", 10),
            ("DOCUMENT_FRAGMENT_NODE", 11),
            ("NOTATION_NODE", 12),
            ("XML_DECLARATION", 13),
        ] {
            self.add_builtin_static_prop("XMLNodeType", name, Value::Number(value as f64));
        }
    }

    /// Reverse a legacy childNodes array and apply its order to the tree.
    fn sync_legacy_child_array(&mut self, _array_id: ObjId) {
        // flash.xml's childNodes array and its first/next links are separate.
        // Reversing the array does not rewrite those links or the document's
        // traversal order.
    }
}
