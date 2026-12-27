#[derive(Clone)]
struct XmlPropertyQuery {
    local: String,
    uri: Option<String>,
    any_namespace: bool,
    attribute: bool,
    all: bool,
    default_namespace: bool,
    default_uri: String,
}

impl Avm2 {
    fn xml_state(&self, id: ObjId) -> Option<XmlObjectState> {
        self.heap.get(id).and_then(|o| o.xml.clone())
    }

    fn xml_wrapper(
        &mut self,
        value: avm2_e4x::XmlValue,
        settings: avm2_e4x::XmlSettings,
        class_name: &str,
    ) -> Value {
        let prototype = self
            .class_proto_obj(class_name)
            .or_else(|| self.class_proto_obj("Object"));
        let is_list = matches!(&value, avm2_e4x::XmlValue::List(_));
        let id = self.heap.allocate(ScriptObject {
            prototype,
            xml: Some(XmlObjectState {
                value,
                settings,
                legacy: false,
                document: false,
                node_type: 0,
                node_name: None,
                node_value: None,
                ignore_white: false,
                xml_decl: None,
                doc_type_decl: None,
            }),
            xml_list_target: is_list,
            ..Default::default()
        });
        Value::Object(id)
    }

    fn xml_node_wrapper(
        &mut self,
        node: avm2_e4x::NodeRef,
        settings: avm2_e4x::XmlSettings,
    ) -> Value {
        self.xml_wrapper(avm2_e4x::XmlValue::Node(node), settings, "XML")
    }

    fn xml_list_wrapper(
        &mut self,
        list: avm2_e4x::XmlList,
        settings: avm2_e4x::XmlSettings,
    ) -> Value {
        self.xml_wrapper(avm2_e4x::XmlValue::List(list), settings, "XMLList")
    }

    fn xml_caller_swf_version(&self) -> u8 {
        let Some(base) = self.loader_base_dir.as_ref() else {
            return self.swf_version;
        };
        let url = self.current_movie_url.split('?').next().unwrap_or("");
        let Some(file_name) = url.rsplit('/').next().filter(|name| !name.is_empty()) else {
            return self.swf_version;
        };
        let path = std::path::Path::new(base).join(file_name);
        let Ok(bytes) = std::fs::read(path) else {
            return self.swf_version;
        };
        if bytes.len() > 3
            && (bytes.starts_with(b"FWS")
                || bytes.starts_with(b"CWS")
                || bytes.starts_with(b"ZWS"))
        {
            bytes[3]
        } else {
            self.swf_version
        }
    }

    fn xml_error(&mut self, error: avm2_e4x::XmlError, offset: usize) -> Avm2Error {
        let message = format!("Error #{}: {}", error.id, error.message);
        let value = self.new_error_obj("TypeError", &message, error.id as i32);
        if let Value::Object(id) = &value {
            if let Some(obj) = self.heap.get_mut(*id) {
                if let Some(stack) = obj.captured_stack.clone() {
                    obj.captured_stack = Some(Rc::from(format!("\n{stack}")));
                }
            }
            return Avm2Error::Threw {
                value: Value::Object(*id),
                offset,
            };
        }
        Avm2Error::Threw { value, offset }
    }

    fn xml_strict_object_string(
        &mut self,
        abc: &abc::AbcFile,
        value: &Value,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        let Value::Object(id) = value else {
            return Ok(self.value_to_string(value));
        };
        if self.class_idx_by_obj.contains_key(id) {
            return Ok(self.value_to_string(value));
        }
        for name in ["toString", "valueOf"] {
            if let Some(function) = self.heap.lookup(*id, name) {
                if self.is_function_value(&function) {
                    let result = self.call_value(
                        abc,
                        function,
                        Value::Object(*id),
                        Vec::new(),
                        offset,
                    )?;
                    if !matches!(result, Value::Object(_)) {
                        return Ok(self.value_to_string(&result));
                    }
                }
            }
        }
        let error = self.new_error_obj(
            "TypeError",
            "Error #1050: Cannot convert Object to primitive.",
            1050,
        );
        Err(Avm2Error::Threw { value: error, offset })
    }

    fn xml_value_from_avm(
        &mut self,
        abc: &abc::AbcFile,
        value: &Value,
        offset: usize,
    ) -> Result<avm2_e4x::XmlValue, Avm2Error> {
        use avm2_e4x::XmlValue;
        Ok(match value {
            Value::Object(id) => {
                if let Some(state) = self.xml_state(*id) {
                    state.value
                } else {
                    let text = self.xml_strict_object_string(abc, value, offset)?;
                    XmlValue::Other(Some(text))
                }
            }
            Value::String(s) => XmlValue::Str(s.to_string()),
            Value::Number(n) => XmlValue::Num(*n),
            Value::Bool(b) => XmlValue::Bool(*b),
            Value::Null => XmlValue::Null,
            Value::Undefined => XmlValue::Undefined,
        })
    }

    fn xml_entity_is_valid(after: &str) -> bool {
        let Some(semi) = after.find(';') else {
            return false;
        };
        let entity = &after[..semi];
        if matches!(entity, "amp" | "lt" | "gt" | "quot" | "apos") {
            return true;
        }
        if let Some(hex) = entity
            .strip_prefix("#x")
            .or_else(|| entity.strip_prefix("#X"))
        {
            return u32::from_str_radix(hex, 16)
                .ok()
                .and_then(char::from_u32)
                .is_some();
        }
        if let Some(decimal) = entity.strip_prefix('#') {
            return decimal
                .parse::<u32>()
                .ok()
                .and_then(char::from_u32)
                .is_some();
        }
        false
    }

    fn xml_closing_suffix_allowed(suffix: &str) -> bool {
        let suffix = suffix.trim();
        suffix.is_empty()
            || suffix == "/"
            || (!suffix.starts_with('/') && suffix.contains('='))
    }

    /// Accept the same-name end-tag suffixes tolerated by Flash without
    /// hiding mismatched-tag errors. The stack is only a lightweight tag
    /// scanner; the E4X parser remains the authority for well-formedness.
    fn xml_normalize_closing_tags(raw: &str) -> String {
        let bytes = raw.as_bytes();
        let mut stack: Vec<String> = Vec::new();
        let mut out = String::with_capacity(raw.len());
        let mut copied = 0;
        let mut pos = 0;
        while pos < bytes.len() {
            if bytes[pos] != b'<' {
                pos += 1;
                continue;
            }
            if raw[pos..].starts_with("<!--") {
                let Some(end) = raw[pos + 4..].find("-->") else { break };
                pos += 4 + end + 3;
                continue;
            }
            if raw[pos..].starts_with("<![CDATA[") {
                let Some(end) = raw[pos + 9..].find("]]>") else { break };
                pos += 9 + end + 3;
                continue;
            }
            if raw[pos..].starts_with("<?") {
                let Some(end) = raw[pos + 2..].find("?>") else { break };
                pos += 2 + end + 2;
                continue;
            }
            if raw[pos..].starts_with("<!") {
                let Some(end) = raw[pos + 2..].find('>') else { break };
                pos += 2 + end + 1;
                continue;
            }
            if raw[pos..].starts_with("</") {
                let Some(end) = raw[pos + 2..].find('>') else { break };
                let end = pos + 2 + end;
                let inside = &raw[pos + 2..end];
                let name_end = inside
                    .find(|c: char| c.is_whitespace() || c == '/')
                    .unwrap_or(inside.len());
                let name = &inside[..name_end];
                let matches = stack.last().map(String::as_str) == Some(name);
                if matches && Self::xml_closing_suffix_allowed(&inside[name_end..]) {
                    out.push_str(&raw[copied..pos]);
                    out.push_str("</");
                    out.push_str(name);
                    out.push('>');
                    copied = end + 1;
                } else if !matches && !inside[name_end..].trim().is_empty() {
                    // Keep the mismatched name, but remove malformed suffixes
                    // so the parser reports the matching-end-tag error (#1085).
                    out.push_str(&raw[copied..pos]);
                    out.push_str("</");
                    out.push_str(name);
                    out.push('>');
                    copied = end + 1;
                }
                if matches {
                    stack.pop();
                }
                pos = end + 1;
                continue;
            }
            let Some(end) = raw[pos + 1..].find('>') else { break };
            let end = pos + 1 + end;
            let inside = &raw[pos + 1..end];
            let name_end = inside
                .find(|c: char| c.is_whitespace() || c == '/')
                .unwrap_or(inside.len());
            let name = &inside[..name_end];
            if !name.is_empty() && !inside.trim_end().ends_with('/') {
                stack.push(name.to_string());
            }
            pos = end + 1;
        }
        if copied == 0 {
            raw.to_string()
        } else {
            out.push_str(&raw[copied..]);
            out
        }
    }

    /// Protect the remainder after the first malformed ampersand. The E4X
    /// parser intentionally decodes valid entities but leaves the rest of a
    /// malformed sequence untouched (notably `&&amp;`).
    fn xml_protect_invalid_entities(raw: &str) -> String {
        if !raw.contains('&') {
            return raw.to_string();
        }
        let mut out = String::with_capacity(raw.len());
        let mut rest = raw;
        while let Some(amp) = rest.find('&') {
            out.push_str(&rest[..amp]);
            let after = &rest[amp + 1..];
            if Self::xml_entity_is_valid(after) {
                out.push('&');
                rest = after;
            } else {
                out.push_str(&rest[amp..].replace('&', "&amp;"));
                return out;
            }
        }
        out.push_str(rest);
        out
    }

    fn xml_value_for_parse(value: avm2_e4x::XmlValue) -> avm2_e4x::XmlValue {
        use avm2_e4x::XmlValue;
        match value {
            XmlValue::Str(text) => XmlValue::Str(Self::xml_protect_invalid_entities(
                &Self::xml_normalize_closing_tags(&text),
            )),
            XmlValue::Other(Some(text)) => XmlValue::Other(Some(Self::xml_protect_invalid_entities(
                &Self::xml_normalize_closing_tags(&text),
            ))),
            other => other,
        }
    }

    fn xml_constructor_settings(&self, args: &[Value]) -> avm2_e4x::XmlSettings {
        let defaults = self.xml_settings.clone();
        let mut settings = defaults.clone();
        // Unspecified constructor flags inherit the current global settings;
        // explicit arguments override them for this constructed value.
        settings.ignore_comments = args
            .get(1)
            .map(|v| v.as_bool())
            .unwrap_or(defaults.ignore_comments);
        settings.ignore_processing_instructions = args
            .get(2)
            .map(|v| v.as_bool())
            .unwrap_or(defaults.ignore_processing_instructions);
        settings.ignore_whitespace = args
            .get(3)
            .map(|v| v.as_bool())
            .unwrap_or(defaults.ignore_whitespace);
        settings
    }

    fn xml_trim_parsed_text(node: &avm2_e4x::NodeRef) {
        let children = node.borrow().children.clone();
        for child in children {
            let is_text = child.borrow().kind == avm2_e4x::NodeKind::Text;
            if is_text {
                let trimmed = child
                    .borrow()
                    .value
                    .trim_matches(|c: char| c.is_ascii_whitespace())
                    .to_string();
                child.borrow_mut().value = trimmed;
            }
            Self::xml_trim_parsed_text(&child);
        }
    }

    fn construct_xml_value(
        &mut self,
        abc: &abc::AbcFile,
        class_name: &str,
        args: &[Value],
        offset: usize,
        cast: bool,
    ) -> Result<Value, Avm2Error> {
        use avm2_e4x::{xml_cast, xml_list_cast, xml_list_new, xml_new, XmlValue};
        let input = args.first().cloned().unwrap_or(Value::Undefined);
        if cast {
            if let Value::Object(id) = &input {
                if let Some(state) = self.xml_state(*id) {
                    let same_kind = (class_name == "XMLList"
                        && matches!(state.value, XmlValue::List(_)))
                        || (class_name == "XML"
                            && matches!(state.value, XmlValue::Node(_)));
                    if same_kind {
                        return Ok(Value::Object(*id));
                    }
                }
            }
        }
        let input_is_xml = matches!(&input, Value::Object(id) if self.xml_state(*id).is_some());
        let value = self.xml_value_from_avm(abc, &input, offset)?;
        let value = Self::xml_value_for_parse(value);
        let settings = self.xml_constructor_settings(args);
        if class_name == "XMLList" {
            let list = if cast {
                xml_list_cast(&value, &settings)
            } else {
                xml_list_new(&value, &settings)
            }
            .map_err(|e| self.xml_error(e, offset))?;
            if settings.ignore_whitespace && !input_is_xml {
                for node in &list.0 {
                    Self::xml_trim_parsed_text(node);
                }
            }
            let has_target = !list.is_empty();
            let result = self.xml_list_wrapper(list, settings);
            if let Value::Object(id) = result {
                if let Some(obj) = self.heap.get_mut(id) {
                    obj.xml_list_target = has_target;
                }
                return Ok(Value::Object(id));
            }
            unreachable!()
        }
        let node = if cast {
            xml_cast(&value, &settings)
        } else {
            xml_new(&value, &settings)
        }
        .map_err(|e| self.xml_error(e, offset))?;
        if settings.ignore_whitespace && !input_is_xml {
            Self::xml_trim_parsed_text(&node);
        }
        let class = if class_name == "XMLDocument" {
            "XMLDocument"
        } else {
            "XML"
        };
        Ok(self.xml_wrapper(XmlValue::Node(node), settings, class))
    }

    fn add_xml_method(&mut self, class_name: &str, name: &str, op: XmlOp) {
        let Some(proto) = self.class_proto_obj(class_name) else {
            return;
        };
        let id = self.heap.allocate(ScriptObject {
            builtin: Some(BuiltinFn::XmlDispatch),
            xml_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(proto) {
            obj.non_enumerable.push(Rc::from(name));
        }
        self.heap.set_prop(proto, Rc::from(name), Value::Object(id));
    }

    fn register_xml_builtins(&mut self) {
        self.register_legacy_xml_builtins();
        self.register_xml_socket_builtins();
        let common = [
            ("toString", XmlOp::ToString),
            ("toXMLString", XmlOp::ToXmlString),
            ("nodeKind", XmlOp::NodeKind),
            ("name", XmlOp::Name),
            ("localName", XmlOp::LocalName),
            ("namespace", XmlOp::Namespace),
            ("prefix", XmlOp::Prefix),
            ("attributes", XmlOp::Attributes),
            ("attribute", XmlOp::Attribute),
            ("children", XmlOp::Children),
            ("child", XmlOp::Child),
            ("elements", XmlOp::Elements),
            ("descendants", XmlOp::Descendants),
            ("text", XmlOp::Text),
            ("length", XmlOp::Length),
            ("hasSimpleContent", XmlOp::HasSimpleContent),
            ("hasComplexContent", XmlOp::HasComplexContent),
            ("parent", XmlOp::Parent),
            ("childIndex", XmlOp::ChildIndex),
            ("normalize", XmlOp::Normalize),
            ("copy", XmlOp::Copy),
            ("contains", XmlOp::Contains),
            ("concat", XmlOp::Concat),
            ("indexOf", XmlOp::IndexOf),
            ("namespaceDeclarations", XmlOp::NamespaceDeclarations),
            ("inScopeNamespaces", XmlOp::InScopeNamespaces),
            ("setName", XmlOp::SetName),
            ("setLocalName", XmlOp::SetLocalName),
            ("addNamespace", XmlOp::AddNamespace),
            ("removeNamespace", XmlOp::RemoveNamespace),
            ("appendChild", XmlOp::AppendChild),
            ("prependChild", XmlOp::PrependChild),
            ("insertChildBefore", XmlOp::InsertChildBefore),
            ("insertChildAfter", XmlOp::InsertChildAfter),
            ("removeChild", XmlOp::RemoveChild),
            ("replace", XmlOp::Replace),
            ("notification", XmlOp::Notification),
            ("setNotification", XmlOp::SetNotification),
        ];
        for class_name in ["XML", "XMLList"] {
            for (name, op) in common {
                self.add_xml_method(class_name, name, op);
            }
            self.add_xml_method(class_name, "settings", XmlOp::Settings);
            // The method above belongs on the prototype for XMLList in some
            // playerglobal versions; the static settings function is installed
            // separately below as well.
            self.add_xml_method(class_name, "settings", XmlOp::Settings);
        }
        for class_name in ["XML", "XMLList"] {
            let Some(class_obj) = self
                .class_by_name
                .get(class_name)
                .map(|&ci| self.classes[ci].class_obj)
            else {
                continue;
            };
            for (name, op) in [
                ("settings", XmlOp::Settings),
                ("setSettings", XmlOp::SetSettings),
                ("defaultSettings", XmlOp::DefaultSettings),
            ] {
                let settings_id = self.heap.allocate(ScriptObject {
                    builtin: Some(BuiltinFn::XmlDispatch),
                    xml_op: Some(op),
                    ..Default::default()
                });
                self.ensure_function_object(settings_id, 0);
                self.heap
                    .set_prop(class_obj, Rc::from(name), Value::Object(settings_id));
            }
            for (name, value) in [
                ("ignoreComments", Value::Bool(self.xml_settings.ignore_comments)),
                (
                    "ignoreProcessingInstructions",
                    Value::Bool(self.xml_settings.ignore_processing_instructions),
                ),
                ("ignoreWhitespace", Value::Bool(self.xml_settings.ignore_whitespace)),
                ("prettyPrinting", Value::Bool(self.xml_settings.pretty_printing)),
                ("prettyIndent", Value::Number(self.xml_settings.pretty_indent as f64)),
                (
                    "explicitUseNamespace",
                    Value::Bool(self.xml_settings.explicit_use_namespace),
                ),
            ] {
                self.heap.set_prop(class_obj, Rc::from(name), value);
            }
        }
    }

    fn xml_method_for_name(name: &str) -> Option<XmlOp> {
        Some(match name {
            "toString" => XmlOp::ToString,
            "toXMLString" => XmlOp::ToXmlString,
            "nodeKind" => XmlOp::NodeKind,
            "name" => XmlOp::Name,
            "localName" => XmlOp::LocalName,
            "namespace" => XmlOp::Namespace,
            "prefix" => XmlOp::Prefix,
            "attributes" => XmlOp::Attributes,
            "attribute" => XmlOp::Attribute,
            "children" => XmlOp::Children,
            "child" => XmlOp::Child,
            "elements" => XmlOp::Elements,
            "descendants" => XmlOp::Descendants,
            "text" => XmlOp::Text,
            "length" => XmlOp::Length,
            "hasSimpleContent" => XmlOp::HasSimpleContent,
            "hasComplexContent" => XmlOp::HasComplexContent,
            "parent" => XmlOp::Parent,
            "childIndex" => XmlOp::ChildIndex,
            "normalize" => XmlOp::Normalize,
            "copy" => XmlOp::Copy,
            "contains" => XmlOp::Contains,
            "concat" => XmlOp::Concat,
            "indexOf" => XmlOp::IndexOf,
            "namespaceDeclarations" => XmlOp::NamespaceDeclarations,
            "inScopeNamespaces" => XmlOp::InScopeNamespaces,
            "setName" => XmlOp::SetName,
            "setLocalName" => XmlOp::SetLocalName,
            "addNamespace" => XmlOp::AddNamespace,
            "removeNamespace" => XmlOp::RemoveNamespace,
            "appendChild" => XmlOp::AppendChild,
            "prependChild" => XmlOp::PrependChild,
            "insertChildBefore" => XmlOp::InsertChildBefore,
            "insertChildAfter" => XmlOp::InsertChildAfter,
            "removeChild" => XmlOp::RemoveChild,
            "replace" => XmlOp::Replace,
            "notification" => XmlOp::Notification,
            "setNotification" => XmlOp::SetNotification,
            "settings" => XmlOp::Settings,
            _ => return None,
        })
    }

    fn xml_query_name(name: &str, attribute: bool) -> String {
        if name
            .rsplit_once("::")
            .map(|(namespace, _)| namespace == "*")
            .unwrap_or(false)
        {
            return name.to_string();
        }
        let local = name
            .rsplit_once("::")
            .map(|(_, local)| local)
            .unwrap_or(name);
        match (local, attribute) {
            ("", true) => "@*".to_string(),
            ("", false) => "*".to_string(),
            _ if attribute && !local.starts_with('@') => format!("@{local}"),
            _ => local.to_string(),
        }
    }

    fn xml_property_query(
        node: &avm2_e4x::NodeRef,
        name: &str,
        attribute: bool,
        explicit_use_namespace: bool,
        default_uri: &str,
    ) -> XmlPropertyQuery {
        let (attribute, mut name) = if let Some(rest) = name.strip_prefix('@') {
            (true, rest)
        } else {
            (attribute, name)
        };
        if name.is_empty() || name == "*" {
            return XmlPropertyQuery {
                local: "*".to_string(),
                uri: None,
                any_namespace: true,
                attribute,
                all: true,
                default_namespace: false,
                default_uri: String::new(),
            };
        }
        let (uri, any_namespace, local) = if let Some((namespace, local)) = name.rsplit_once("::") {
            if namespace == "*" {
                (None, true, local)
            } else {
                (Some(namespace.to_string()), false, local)
            }
        } else if let Some((prefix, local)) = name.split_once(':') {
            let uri = avm2_e4x::in_scope_namespaces(node)
                .into_iter()
                .find(|ns| ns.prefix.as_deref().unwrap_or("") == prefix)
                .map(|ns| ns.uri)
                .unwrap_or_else(|| "\0unknown-prefix".to_string());
            (Some(uri), false, local)
        } else {
            (None, !explicit_use_namespace, name)
        };
        let default_namespace =
            !explicit_use_namespace && !name.contains("::") && !name.contains(':');
        let all = local.is_empty();
        let local = if all { "*" } else { local };
        name = local;
        XmlPropertyQuery {
            local: name.to_string(),
            uri,
            any_namespace,
            attribute,
            all,
            default_namespace,
            default_uri: default_uri.to_string(),
        }
    }

    fn xml_query_nodes(
        &self,
        nodes: &[avm2_e4x::NodeRef],
        name: &str,
        attribute: bool,
    ) -> avm2_e4x::XmlList {
        let mut result = Vec::new();
        let explicit_use_namespace = self.xml_settings.explicit_use_namespace;
        for node in nodes {
            let query = Self::xml_property_query(
                node,
                name,
                attribute,
                explicit_use_namespace,
                &self.default_xml_namespace,
            );
            if query.all {
                if query.attribute {
                    result.extend(node.borrow().attributes.clone());
                } else {
                    result.extend(node.borrow().children.clone());
                }
                continue;
            }
            if query.attribute {
                result.extend(node.borrow().attributes.iter().filter(|attribute| {
                    let Some(name) = attribute.borrow().name.clone() else {
                        return false;
                    };
                    name.local_name == query.local
                        && (query.any_namespace
                            || name.uri.as_deref().unwrap_or("") == query.uri.as_deref().unwrap_or(""))
                        && (!query.default_namespace
                            || (name.prefix.is_none()
                                && name.uri.as_deref().unwrap_or("").is_empty()))
                }).cloned());
            } else {
                result.extend(node.borrow().children.iter().filter(|child| {
                    if child.borrow().kind != avm2_e4x::NodeKind::Element {
                        return false;
                    }
                    let Some(name) = child.borrow().name.clone() else {
                        return false;
                    };
                    name.local_name == query.local
                        && (query.any_namespace
                            || name.uri.as_deref().unwrap_or("") == query.uri.as_deref().unwrap_or(""))
                        && (!query.default_namespace
                            || (name.prefix.is_none()
                                && name.uri.as_deref().unwrap_or("") == query.default_uri))
                }).cloned());
            }
        }
        avm2_e4x::XmlList::from_nodes(result)
    }

    fn xml_node_matches_query(
        node: &avm2_e4x::NodeRef,
        query: &XmlPropertyQuery,
    ) -> bool {
        let borrowed = node.borrow();
        if query.attribute {
            if borrowed.kind != avm2_e4x::NodeKind::Attribute {
                return false;
            }
        } else if borrowed.kind != avm2_e4x::NodeKind::Element {
            return false;
        }
        if query.all {
            return true;
        }
        let Some(name) = borrowed.name.clone() else {
            return false;
        };
        name.local_name == query.local
            && (query.any_namespace
                || name.uri.as_deref().unwrap_or("") == query.uri.as_deref().unwrap_or(""))
            && (!query.default_namespace
                || (name.prefix.is_none()
                    && if query.attribute {
                        name.uri.as_deref().unwrap_or("").is_empty()
                    } else {
                        name.uri.as_deref().unwrap_or("") == query.default_uri
                    }))
    }

    fn xml_descendant_nodes(
        &self,
        nodes: &[avm2_e4x::NodeRef],
        name: &str,
        attribute: bool,
        include_text: bool,
    ) -> avm2_e4x::XmlList {
        fn walk(
            node: &avm2_e4x::NodeRef,
            query: &XmlPropertyQuery,
            include_text: bool,
            explicit_use_namespace: bool,
            out: &mut Vec<avm2_e4x::NodeRef>,
        ) {
            if query.attribute {
                for attribute in node.borrow().attributes.clone() {
                    if Avm2::xml_node_matches_query(&attribute, query) {
                        out.push(attribute);
                    }
                }
            }
            for child in node.borrow().children.clone() {
                if child.borrow().kind == avm2_e4x::NodeKind::Element {
                    if Avm2::xml_node_matches_query(&child, query) {
                        out.push(child.clone());
                    }
                    walk(&child, query, include_text, explicit_use_namespace, out);
                } else if include_text && query.all {
                    out.push(child);
                }
            }
        }
        let mut out = Vec::new();
        let explicit_use_namespace = self.xml_settings.explicit_use_namespace;
        for node in nodes {
            let query = Self::xml_property_query(
                node,
                name,
                attribute,
                explicit_use_namespace,
                &self.default_xml_namespace,
            );
            walk(node, &query, include_text, explicit_use_namespace, &mut out);
        }
        avm2_e4x::XmlList::from_nodes(out)
    }

    fn xml_query_value(
        &mut self,
        abc: &abc::AbcFile,
        value: &Value,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        if let Value::Object(id) = value {
            if let Some((uri, local)) = self.heap.get(*id).and_then(|o| o.qname.clone()) {
                if let Some(prefix) = self
                    .heap
                    .get(*id)
                    .and_then(|o| o.namespace_prefix.clone())
                {
                    if !prefix.is_empty() {
                        return Ok(format!("{}:{}", prefix, local));
                    }
                }
                if uri.as_deref().map(|uri| !uri.is_empty()).unwrap_or(false) {
                    return Ok(format!("{}::{}", uri.unwrap(), local));
                }
                return Ok(local.to_string());
            }
        }
        self.coerce_to_string_vm(abc, value, offset, 0)
    }

    fn xml_get_property(
        &mut self,
        id: ObjId,
        name: &str,
        attribute: bool,
    ) -> Result<Option<Value>, Avm2Error> {
        let Some(state) = self.xml_state(id) else {
            return Ok(None);
        };
        if state.legacy {
            return self.legacy_xml_get_property(id, &state, name);
        }
        let query = Self::xml_query_name(name, attribute);
        let method_name = name
            .rsplit_once("::")
            .map(|(_, local)| local)
            .unwrap_or(name);
        let method = Self::xml_method_for_name(method_name);
        match state.value {
            avm2_e4x::XmlValue::Node(node) => {
                if let Ok(index) = query.parse::<usize>() {
                    if index == 0 {
                        return Ok(Some(Value::Object(id)));
                    }
                    return Ok(Some(self.xml_list_wrapper(
                        avm2_e4x::XmlList::new(),
                        state.settings,
                    )));
                }
                let result = self.xml_query_nodes(&[node.clone()], name, attribute);
                if !result.is_empty() {
                    return Ok(Some(self.xml_list_wrapper(result, state.settings)));
                }
                if attribute || method.is_none() {
                    if !attribute && self.heap.lookup(id, method_name).is_some() {
                        return Ok(None);
                    }
                    return Ok(Some(self.xml_list_wrapper(result, state.settings)));
                }
            }
            avm2_e4x::XmlValue::List(list) => {
                if let Ok(index) = query.parse::<usize>() {
                    if let Some(node) = list.get(index) {
                        return Ok(Some(self.xml_node_wrapper(node, state.settings)));
                    }
                    return Ok(Some(Value::Undefined));
                }
                let result = self.xml_query_nodes(&list.0, name, attribute);
                if !result.is_empty() {
                    return Ok(Some(self.xml_list_wrapper(result, state.settings)));
                }
                if attribute || method.is_none() {
                    if !attribute && self.heap.lookup(id, method_name).is_some() {
                        return Ok(None);
                    }
                    return Ok(Some(self.xml_list_wrapper(result, state.settings)));
                }
            }
            _ => {}
        }
        // No dynamic XML property: let the ordinary prototype lookup return
        // the registered native method (or Undefined for a truly unknown name
        // on a non-XML object).
        Ok(None)
    }

    fn set_property_xml_aware(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: Value,
        attribute: bool,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if self.text_field_set_property(abc, id, name, value.clone(), offset)? {
            return Ok(());
        }
        if self.perspective_set_property(abc, id, name, &value, offset)? {
            return Ok(());
        }
        if self.geom2d_set_property(abc, id, name, &value, offset)? {
            return Ok(());
        }
        if self.graphics_path_set_property(id, name, &value, offset)? {
            return Ok(());
        }
        if self.sound_transform_set_property(id, name, &value) {
            return Ok(());
        }
        if name == "method"
            && self
                .class_idx_for_instance(id)
                .map(|ci| self.class_is_kind(ci, "URLRequest"))
                .unwrap_or(false)
        {
            let method = self.value_to_string(&value);
            if !matches!(method.as_str(), "GET" | "get" | "POST" | "post") {
                let err = self.new_error_obj(
                    "ArgumentError",
                    "Error #2008: Parameter method must be one of the accepted values.",
                    2008,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
        }
        if name == "client"
            && self
                .class_idx_for_instance(id)
                .map(|ci| self.class_is_kind(ci, "NetStream"))
                .unwrap_or(false)
            && !matches!(value, Value::Object(_))
        {
            let err = self.new_error_obj(
                "TypeError",
                "Error #2004: One of the parameters is invalid.",
                2004,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        }
        if self.xml_socket_set_property(id, name, &value) {
            return Ok(());
        }
        if self.xml_static_setting(id, name, value.clone())? {
            return Ok(());
        }
        if let Some(state) = self.xml_state(id) {
            if state.legacy {
                if self.legacy_xml_set_property(abc, id, &state, name, value.clone(), offset)? {
                    return Ok(());
                }
            } else if self.xml_set_property(abc, id, name, value.clone(), attribute, offset)? {
                return Ok(());
            }
        }
        self.set_property_vm(abc, id, name, value, offset)
    }

    fn xml_set_namespaced_node(
        &mut self,
        node: &avm2_e4x::NodeRef,
        name: &str,
        attribute: bool,
        value: &avm2_e4x::XmlValue,
        settings: &avm2_e4x::XmlSettings,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let Some((namespace, _)) = name.rsplit_once("::") else {
            return Ok(false);
        };
        if namespace == "*" {
            return Ok(false);
        }
        let query = Self::xml_property_query(
            node,
            name,
            attribute,
            settings.explicit_use_namespace,
            &self.default_xml_namespace,
        );
        let prefix = query.uri.as_ref().and_then(|uri| {
            avm2_e4x::in_scope_namespaces(node)
                .into_iter()
                .find(|ns| &ns.uri == uri)
                .and_then(|ns| ns.prefix)
        });
        let qname = avm2_e4x::QName {
            uri: query.uri,
            local_name: query.local,
            prefix,
        };
        if query.attribute {
            avm2_e4x::node_set_attribute(node, &qname, value, settings)
        } else {
            avm2_e4x::node_set_children(node, &qname, value, settings)
        }
        .map_err(|e| self.xml_error(e, offset))?;
        Ok(true)
    }

    fn xml_add_namespace_node(node: &avm2_e4x::NodeRef, namespace: &avm2_e4x::Namespace) {
        let strip_prefix = namespace.prefix.is_some()
            && avm2_e4x::in_scope_namespaces(node)
                .iter()
                .any(|current| current.prefix == namespace.prefix);
        avm2_e4x::add_in_scope_namespace(node, namespace);
        if !strip_prefix {
            return;
        }
        let prefix = namespace.prefix.as_deref().unwrap_or("");
        fn strip(node: &avm2_e4x::NodeRef, prefix: &str) {
            let children = {
                let mut borrowed = node.borrow_mut();
                if let Some(name) = borrowed.name.as_mut() {
                    if name.prefix.as_deref() == Some(prefix) {
                        name.prefix = None;
                    }
                }
                for attribute in &borrowed.attributes {
                    if let Some(name) = attribute.borrow_mut().name.as_mut() {
                        if name.prefix.as_deref() == Some(prefix) {
                            name.prefix = None;
                        }
                    }
                }
                borrowed.children.clone()
            };
            for child in children {
                strip(&child, prefix);
            }
        }
        strip(node, prefix);
    }

    fn xml_replace_children(
        node: &avm2_e4x::NodeRef,
        value: &avm2_e4x::XmlValue,
        settings: &avm2_e4x::XmlSettings,
    ) {
        avm2_e4x::node_delete_property(node, "*");
        match value {
            avm2_e4x::XmlValue::Node(child) => {
                avm2_e4x::append_child_node(node, &avm2_e4x::deep_copy(child), true);
            }
            avm2_e4x::XmlValue::List(list) => {
                for child in &list.0 {
                    avm2_e4x::append_child_node(node, &avm2_e4x::deep_copy(child), true);
                }
            }
            primitive => {
                let text = primitive.to_xml_string(settings);
                if !text.is_empty() {
                    avm2_e4x::append_child_node(node, &avm2_e4x::Node::text(&text), true);
                }
            }
        }
    }

    fn xml_notification_wrapper(
        &mut self,
        node: &avm2_e4x::NodeRef,
        legacy: bool,
    ) -> Value {
        if legacy {
            self.legacy_node_wrapper(node.clone(), false, false)
        } else {
            self.xml_node_wrapper(node.clone(), self.xml_settings.clone())
        }
    }

    fn xml_notify(
        &mut self,
        abc: &abc::AbcFile,
        node: &avm2_e4x::NodeRef,
        command: &str,
        value: Value,
        detail: Value,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let legacy = self
            .legacy_wrappers
            .get(&Self::legacy_key(node))
            .and_then(|id| self.xml_state(*id))
            .map(|state| state.legacy)
            .unwrap_or(false);
        let target = self.xml_notification_wrapper(node, legacy);
        let mut current = Some(node.clone());
        while let Some(current_node) = current {
            let key = Self::legacy_key(&current_node);
            if let Some(callback) = self.xml_notifications.get(&key).cloned() {
                let current_target = self.xml_notification_wrapper(&current_node, legacy);
                let args = vec![
                    current_target,
                    Value::String(Rc::from(command)),
                    target.clone(),
                    value.clone(),
                    detail.clone(),
                ];
                self.call_value(abc, callback, Value::Null, args, offset)?;
            }
            current = current_node.borrow().parent();
        }
        Ok(())
    }

    fn xml_attribute_notification(
        &mut self,
        abc: &abc::AbcFile,
        node: &avm2_e4x::NodeRef,
        query: &str,
        old_value: Option<String>,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let attribute_name = query.strip_prefix('@').unwrap_or(query).to_string();
        let new_value = node
            .borrow()
            .attributes
            .iter()
            .find(|attribute| {
                attribute
                    .borrow()
                    .name
                    .as_ref()
                    .map(|qname| qname.local_name == attribute_name)
                    .unwrap_or(false)
            })
            .map(|attribute| attribute.borrow().value.clone())
            .unwrap_or_default();
        let command = if old_value.is_some() {
            "attributeChanged"
        } else {
            "attributeAdded"
        };
        let detail = old_value.unwrap_or(new_value);
        self.xml_notify(
            abc,
            node,
            command,
            Value::String(Rc::from(attribute_name)),
            Value::String(Rc::from(detail)),
            offset,
        )
    }

    fn xml_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: Value,
        attribute: bool,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let Some(state) = self.xml_state(id) else {
            return Ok(false);
        };
        let query = Self::xml_query_name(name, attribute);
        let xml_value = self.xml_value_from_avm(abc, &value, offset)?;
        match state.value {
            avm2_e4x::XmlValue::Node(node) => {
                if self.xml_set_namespaced_node(
                    &node,
                    name,
                    attribute,
                    &xml_value,
                    &state.settings,
                    offset,
                )? {
                    return Ok(true);
                }
                if query == "*" {
                    Self::xml_replace_children(&node, &xml_value, &state.settings);
                    return Ok(true);
                }
                let notify_attribute = attribute && query != "@*";
                let old_attribute = if notify_attribute {
                    let attribute_name = query.strip_prefix('@').unwrap_or(&query);
                    node.borrow().attributes.iter().find(|attribute| {
                        attribute.borrow().name.as_ref().map(|qname| {
                            qname.local_name == attribute_name
                        }).unwrap_or(false)
                    }).map(|attribute| attribute.borrow().value.clone())
                } else {
                    None
                };
                avm2_e4x::node_set_property(&node, &query, &xml_value, &state.settings)
                    .map_err(|e| self.xml_error(e, offset))?;
                if notify_attribute {
                    self.xml_attribute_notification(
                        abc,
                        &node,
                        &query,
                        old_attribute,
                        offset,
                    )?;
                }
            }
            avm2_e4x::XmlValue::List(mut list) => {
                if let Ok(index) = query.parse::<usize>() {
                    if index >= list.len() {
                        match &xml_value {
                            avm2_e4x::XmlValue::Node(node) => {
                                list.0.push(avm2_e4x::deep_copy(node));
                            }
                            avm2_e4x::XmlValue::List(values) => {
                                list.0.extend(values.0.iter().map(avm2_e4x::deep_copy));
                            }
                            primitive => {
                                list.0.push(avm2_e4x::Node::text(
                                    &primitive.to_xml_string(&state.settings),
                                ));
                            }
                        }
                    } else {
                        list.set_index(index, &xml_value, &state.settings)
                            .map_err(|e| self.xml_error(e, offset))?;
                    }
                    if let Some(obj) = self.heap.get_mut(id) {
                        if let Some(state) = obj.xml.as_mut() {
                            state.value = avm2_e4x::XmlValue::List(list);
                        }
                    }
                } else {
                    let has_target = self
                        .heap
                        .get(id)
                        .map(|obj| obj.xml_list_target)
                        .unwrap_or(false);
                    if !has_target {
                        return Ok(true);
                    }
                    if query == "*" {
                        for node in list.0.clone() {
                            Self::xml_replace_children(&node, &xml_value, &state.settings);
                        }
                        return Ok(true);
                    }
                    let mut namespaced = false;
                    for node in &list.0 {
                        namespaced |= self.xml_set_namespaced_node(
                            node,
                            name,
                            attribute,
                            &xml_value,
                            &state.settings,
                            offset,
                        )?;
                    }
                    if namespaced {
                        return Ok(true);
                    }
                    for node in list.0.clone() {
                        let notify_attribute = attribute && query != "@*";
                        let old_attribute = if notify_attribute {
                            let attribute_name = query.strip_prefix('@').unwrap_or(&query);
                            node.borrow().attributes.iter().find(|attribute| {
                                attribute.borrow().name.as_ref().map(|qname| {
                                    qname.local_name == attribute_name
                                }).unwrap_or(false)
                            }).map(|attribute| attribute.borrow().value.clone())
                        } else {
                            None
                        };
                        avm2_e4x::node_set_property(
                            &node,
                            &query,
                            &xml_value,
                            &state.settings,
                        )
                        .map_err(|e| self.xml_error(e, offset))?;
                        if notify_attribute {
                            self.xml_attribute_notification(
                                abc,
                                &node,
                                &query,
                                old_attribute,
                                offset,
                            )?;
                        }
                    }
                }
            }
            _ => {}
        }
        Ok(true)
    }

    fn xml_delete_property(&mut self, id: ObjId, name: &str, attribute: bool) -> bool {
        let Some(state) = self.xml_state(id) else {
            return false;
        };
        let query = Self::xml_query_name(name, attribute);
        match state.value {
            avm2_e4x::XmlValue::Node(node) => {
                avm2_e4x::node_delete_property(&node, &query)
            }
            avm2_e4x::XmlValue::List(mut list) => {
                if let Ok(index) = query.parse::<usize>() {
                    let result = list.delete_index(index);
                    if let Some(obj) = self.heap.get_mut(id) {
                        if let Some(state) = obj.xml.as_mut() {
                            state.value = avm2_e4x::XmlValue::List(list);
                        }
                    }
                    result
                } else {
                    let mut result = false;
                    for node in list.0 {
                        result |= avm2_e4x::node_delete_property(&node, &query);
                    }
                    result
                }
            }
            _ => false,
        }
    }

    fn xml_has_own_property(&self, id: ObjId, name: &str) -> Option<bool> {
        let state = self.xml_state(id)?;
        if name.parse::<usize>().is_ok() {
            return Some(match state.value {
                avm2_e4x::XmlValue::Node(node) => {
                    avm2_e4x::node_has_own_property(&node, name)
                }
                avm2_e4x::XmlValue::List(list) => list.has_own_property(name),
                _ => false,
            });
        }
        Some(match state.value {
            avm2_e4x::XmlValue::Node(node) => {
                !self.xml_query_nodes(&[node], name, false).is_empty()
            }
            avm2_e4x::XmlValue::List(list) => {
                !self.xml_query_nodes(&list.0, name, false).is_empty()
            }
            _ => false,
        })
    }

    fn xml_static_setting(
        &mut self,
        id: ObjId,
        name: &str,
        value: Value,
    ) -> Result<bool, Avm2Error> {
        let Some(ci) = self.class_idx_by_obj.get(&id).copied() else {
            return Ok(false);
        };
        if !matches!(&*self.classes[ci].name, "XML" | "XMLList") {
            return Ok(false);
        }
        let setting = match name {
            "ignoreComments" => 0,
            "ignoreProcessingInstructions" => 1,
            "ignoreWhitespace" => 2,
            "prettyPrinting" => 3,
            "prettyIndent" => 4,
            "explicitUseNamespace" => 5,
            _ => return Ok(false),
        };
        match setting {
            0 => self.xml_settings.ignore_comments = value.as_bool(),
            1 => self.xml_settings.ignore_processing_instructions = value.as_bool(),
            2 => self.xml_settings.ignore_whitespace = value.as_bool(),
            3 => self.xml_settings.pretty_printing = value.as_bool(),
            4 => self.xml_settings.pretty_indent = value.as_uint32(),
            5 => self.xml_settings.explicit_use_namespace = value.as_bool(),
            _ => unreachable!(),
        }
        self.heap.set_prop(id, Rc::from(name), value);
        Ok(true)
    }

    fn xml_settings_object(&mut self) -> Value {
        let proto = self.class_proto_obj("Object");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        for (name, value) in [
            ("ignoreComments", Value::Bool(self.xml_settings.ignore_comments)),
            (
                "ignoreProcessingInstructions",
                Value::Bool(self.xml_settings.ignore_processing_instructions),
            ),
            ("ignoreWhitespace", Value::Bool(self.xml_settings.ignore_whitespace)),
            ("prettyPrinting", Value::Bool(self.xml_settings.pretty_printing)),
            ("prettyIndent", Value::Number(self.xml_settings.pretty_indent as f64)),
            (
                "explicitUseNamespace",
                Value::Bool(self.xml_settings.explicit_use_namespace),
            ),
        ] {
            self.heap.set_prop(id, Rc::from(name), value);
        }
        Value::Object(id)
    }

    fn xml_namespace_value(&mut self, namespace: avm2_e4x::Namespace) -> Value {
        let proto = self.class_proto_obj("Namespace");
        let prefix = Some(Rc::from(namespace.prefix.unwrap_or_default().as_str()));
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            namespace_uri: Some(Rc::from(namespace.uri.as_str())),
            namespace_prefix: prefix,
            ..Default::default()
        });
        Value::Object(id)
    }

    fn xml_namespace_prefix_is_undefined(node: &avm2_e4x::NodeRef) -> bool {
        let namespace = node.borrow().namespace();
        let Some(namespace) = namespace else {
            return false;
        };
        if namespace.prefix.is_some() || namespace.uri.is_empty() {
            return false;
        }
        !avm2_e4x::in_scope_namespaces(node)
            .iter()
            .any(|decl| decl.prefix.is_none() && decl.uri == namespace.uri)
    }

    fn xml_qname_value(&mut self, name: avm2_e4x::QName, attribute: bool) -> Value {
        let proto = self.class_proto_obj("QName");
        // XML nodes without an explicit namespace use the public namespace
        // (empty URI), not the any-namespace `*` QName.
        let uri = Some(Rc::from(name.uri.unwrap_or_default().as_str()));
        let local = Rc::from(name.local_name.as_str());
        let prefix = name.prefix.map(Rc::from);
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            qname: Some((uri, local)),
            qname_attribute: attribute,
            namespace_prefix: prefix,
            ..Default::default()
        });
        Value::Object(id)
    }

    fn xml_in_scope_namespaces(&self, node: &avm2_e4x::NodeRef) -> Vec<avm2_e4x::Namespace> {
        let mut namespaces = avm2_e4x::in_scope_namespaces(node);
        if namespaces.is_empty() {
            namespaces.push(avm2_e4x::Namespace::new(""));
        }
        namespaces
    }

    fn xml_namespaces_array(&mut self, namespaces: Vec<avm2_e4x::Namespace>) -> Value {
        let values = namespaces
            .into_iter()
            .map(|ns| self.xml_namespace_value(ns))
            .collect();
        self.new_array_with(values, None)
    }

    fn xml_add_values(
        &mut self,
        abc: &abc::AbcFile,
        a: &Value,
        b: &Value,
        offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        let a_xml = match a {
            Value::Object(id) => self.xml_state(*id),
            _ => None,
        };
        let b_xml = match b {
            Value::Object(id) => self.xml_state(*id),
            _ => None,
        };
        // E4X concatenation is only for two XML/XMLList objects. If just
        // one side is XML, ordinary `+` string/number coercion applies.
        if a_xml.is_none() || b_xml.is_none() {
            return Ok(None);
        }
        let av = self.xml_value_from_avm(abc, a, offset)?;
        let bv = self.xml_value_from_avm(abc, b, offset)?;
        let settings = a_xml
            .or(b_xml)
            .map(|state| state.settings)
            .unwrap_or_else(|| self.xml_settings.clone());
        let list = avm2_e4x::xml_add(&av, &bv);
        Ok(Some(self.xml_list_wrapper(list, settings)))
    }

    fn xml_node_abstract_eq(
        node: &avm2_e4x::NodeRef,
        other: &avm2_e4x::XmlValue,
    ) -> bool {
        use avm2_e4x::{NodeKind, XmlValue};
        match other {
            XmlValue::Node(other_node) => {
                let text_like = |node: &avm2_e4x::NodeRef| {
                    matches!(
                        node.borrow().kind,
                        NodeKind::Text | NodeKind::CData | NodeKind::Attribute
                    )
                };
                if (text_like(node) && avm2_e4x::has_simple_content(other_node))
                    || (text_like(other_node) && avm2_e4x::has_simple_content(node))
                {
                    avm2_e4x::node_xml_to_string(node, false, 2)
                        == avm2_e4x::node_xml_to_string(other_node, false, 2)
                } else {
                    avm2_e4x::node_equals(node, other_node)
                }
            }
            primitive => {
                avm2_e4x::has_simple_content(node)
                    && avm2_e4x::node_xml_to_string(node, false, 2)
                        == primitive.to_xml_string(&avm2_e4x::XmlSettings::compact())
            }
        }
    }

    fn xml_values_abstract_eq(
        &mut self,
        abc: &abc::AbcFile,
        a: &Value,
        b: &Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        use avm2_e4x::XmlValue;
        // String-typed nulls (the STRING_NULL_SENTINEL dispatch marker)
        // compare as plain null in AS3 equality.
        let a_owned: Value = if is_string_null_value(a) {
            Value::Null
        } else {
            a.clone()
        };
        let b_owned: Value = if is_string_null_value(b) {
            Value::Null
        } else {
            b.clone()
        };
        let (a, b) = (&a_owned, &b_owned);
        let a_is_xml = matches!(a, Value::Object(id) if self.xml_state(*id).is_some());
        let b_is_xml = matches!(b, Value::Object(id) if self.xml_state(*id).is_some());
        if !a_is_xml && !b_is_xml {
            return Ok(Value::abstract_eq(a, b));
        }
        let av = self.xml_value_from_avm(abc, a, offset)?;
        let bv = self.xml_value_from_avm(abc, b, offset)?;
        let equal = match (av, bv) {
            (XmlValue::Node(x), XmlValue::Node(y)) => {
                Self::xml_node_abstract_eq(&x, &XmlValue::Node(y))
            }
            (XmlValue::Node(x), XmlValue::List(list))
            | (XmlValue::List(list), XmlValue::Node(x)) => match list.len() {
                0 => {
                    avm2_e4x::has_simple_content(&x)
                        && avm2_e4x::node_xml_to_string(&x, false, 2).is_empty()
                }
                1 => Self::xml_node_abstract_eq(
                    &x,
                    &XmlValue::Node(list.get(0).unwrap()),
                ),
                _ => false,
            },
            (XmlValue::List(x), XmlValue::List(y)) => {
                x.len() == y.len()
                    && x.0.iter().zip(y.0.iter()).all(|(left, right)| {
                        Self::xml_node_abstract_eq(left, &XmlValue::Node(right.clone()))
                    })
            }
            (XmlValue::Node(node), primitive)
            | (primitive, XmlValue::Node(node)) => {
                Self::xml_node_abstract_eq(&node, &primitive)
            }
            (XmlValue::List(list), primitive) | (primitive, XmlValue::List(list)) => {
                if list.len() == 1 {
                    Self::xml_node_abstract_eq(
                        &list.get(0).unwrap(),
                        &primitive,
                    )
                } else {
                    list.is_empty() && matches!(primitive, XmlValue::Undefined)
                }
            }
            _ => false,
        };
        Ok(equal)
    }

    fn xml_values_strict_eq(
        &mut self,
        a: &Value,
        b: &Value,
    ) -> bool {
        use avm2_e4x::XmlValue;
        // String-typed nulls compare as plain null in AS3 equality.
        let a_owned: Value = if is_string_null_value(a) {
            Value::Null
        } else {
            a.clone()
        };
        let b_owned: Value = if is_string_null_value(b) {
            Value::Null
        } else {
            b.clone()
        };
        let (a, b) = (&a_owned, &b_owned);
        let av = match a {
            Value::Object(id) => self.xml_state(*id).map(|state| state.value),
            _ => None,
        };
        let bv = match b {
            Value::Object(id) => self.xml_state(*id).map(|state| state.value),
            _ => None,
        };
        match (av, bv) {
            (Some(XmlValue::Node(x)), Some(XmlValue::Node(y))) => Rc::ptr_eq(&x, &y),
            (Some(XmlValue::List(_)), Some(XmlValue::List(_))) => {
                // XMLList wrappers use object identity for ===. XML nodes
                // below instead use node identity, matching E4X cast rules.
                Value::strict_eq(a, b)
            }
            (Some(_), Some(_)) => false,
            (Some(_), None) | (None, Some(_)) => false,
            (None, None) => Value::strict_eq(a, b),
        }
    }

    fn xml_set_node_name(
        &mut self,
        node: &avm2_e4x::NodeRef,
        name: &avm2_e4x::QName,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let old_namespace = node.borrow().namespace();
        let parent = node.borrow().parent();
        avm2_e4x::node_set_name(node, name).map_err(|e| self.xml_error(e, offset))?;
        if let Some(old) = old_namespace {
            let new_uri = name.uri.as_deref().unwrap_or("");
            if new_uri != old.uri {
                node.borrow_mut()
                    .ns_declarations
                    .retain(|(_, uri)| uri != &old.uri);
                if let Some(parent) = parent {
                    parent
                        .borrow_mut()
                        .ns_declarations
                        .retain(|(_, uri)| uri != &old.uri);
                }
            }
        }
        Ok(())
    }

    fn call_xml_op(
        &mut self,
        abc: &abc::AbcFile,
        op: XmlOp,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        use avm2_e4x::{NodeKind, XmlValue};
        if matches!(op, XmlOp::Settings | XmlOp::DefaultSettings) {
            return Ok(self.xml_settings_object());
        }
        if op == XmlOp::SetSettings {
            if let Some(Value::Object(settings_id)) = args.first() {
                for (name, setting) in [
                    ("ignoreComments", 0),
                    ("ignoreProcessingInstructions", 1),
                    ("ignoreWhitespace", 2),
                    ("prettyPrinting", 3),
                    ("prettyIndent", 4),
                    ("explicitUseNamespace", 5),
                ] {
                    if let Some(value) = self.heap.lookup(*settings_id, name) {
                        match setting {
                            0 => self.xml_settings.ignore_comments = value.as_bool(),
                            1 => self.xml_settings.ignore_processing_instructions = value.as_bool(),
                            2 => self.xml_settings.ignore_whitespace = value.as_bool(),
                            3 => self.xml_settings.pretty_printing = value.as_bool(),
                            4 => self.xml_settings.pretty_indent = value.as_uint32(),
                            5 => self.xml_settings.explicit_use_namespace = value.as_bool(),
                            _ => unreachable!(),
                        }
                    }
                }
            }
            return Ok(Value::Undefined);
        }
        let Value::Object(id) = receiver else {
            if matches!(op, XmlOp::ToString | XmlOp::ToXmlString) {
                return Ok(Value::String(Rc::from("")));
            }
            return Ok(Value::Undefined);
        };
        let Some(state) = self.xml_state(*id) else {
            if matches!(op, XmlOp::ToString | XmlOp::ToXmlString) {
                return Ok(Value::String(Rc::from("")));
            }
            return Ok(Value::Undefined);
        };
        if op == XmlOp::Notification {
            return Ok(match &state.value {
                XmlValue::Node(node) => self
                    .xml_notifications
                    .get(&Self::legacy_key(node))
                    .cloned()
                    .unwrap_or(Value::Null),
                _ => Value::Null,
            });
        }
        if op == XmlOp::SetNotification {
            if let XmlValue::Node(node) = &state.value {
                let key = Self::legacy_key(node);
                let callback = args.first().cloned().unwrap_or(Value::Null);
                if self.is_function_value(&callback) {
                    self.xml_notifications.insert(key, callback);
                } else {
                    self.xml_notifications.remove(&key);
                }
            }
            return Ok(Value::Undefined);
        }
        let settings = state.settings.clone();
        let serialization_settings = self.xml_settings.clone();
        macro_rules! arg_string {
            ($index:expr) => {
                match args.get($index) {
                    Some(value) => self.xml_query_value(abc, value, offset)?,
                    None => String::new(),
                }
            };
        }
        macro_rules! arg_xml {
            ($index:expr) => {{
                let value = args.get($index).cloned().unwrap_or(Value::Undefined);
                self.xml_value_from_avm(abc, &value, offset)?
            }};
        }
        let node_list = |node: &avm2_e4x::NodeRef| {
            avm2_e4x::XmlList::from_nodes(vec![node.clone()])
        };
        let out = match op {
            XmlOp::ToString => {
                let text = match &state.value {
                    XmlValue::Node(node) => avm2_e4x::node_xml_to_string(
                        node,
                        serialization_settings.pretty_printing,
                        serialization_settings.pretty_indent,
                    ),
                    XmlValue::List(list) if list.has_simple_content() => list.to_string(),
                    XmlValue::List(list) => list.to_xml_string_indent(
                        serialization_settings.pretty_printing,
                        serialization_settings.pretty_indent,
                    ),
                    _ => String::new(),
                };
                Value::String(Rc::from(text))
            },
            XmlOp::ToXmlString => match &state.value {
                XmlValue::Node(node) => Value::String(Rc::from(
                    avm2_e4x::node_to_xml_string_indent(
                        node,
                        serialization_settings.pretty_printing,
                        serialization_settings.pretty_indent,
                    ),
                )),
                XmlValue::List(list) => Value::String(Rc::from(
                    list.to_xml_string_indent(
                        serialization_settings.pretty_printing,
                        serialization_settings.pretty_indent,
                    ),
                )),
                _ => Value::String(Rc::from("")),
            },
            XmlOp::NodeKind => {
                let kind = match &state.value {
                    XmlValue::Node(node) => match node.borrow().kind {
                        NodeKind::Text | NodeKind::CData => "text",
                        NodeKind::Comment => "comment",
                        NodeKind::ProcessingInstruction => "processing-instruction",
                        NodeKind::Attribute => "attribute",
                        NodeKind::Element => "element",
                    },
                    XmlValue::List(list) if list.len() == 1 => {
                        match list.get(0).unwrap().borrow().kind {
                            NodeKind::Text | NodeKind::CData => "text",
                            NodeKind::Comment => "comment",
                            NodeKind::ProcessingInstruction => "processing-instruction",
                            NodeKind::Attribute => "attribute",
                            NodeKind::Element => "element",
                        }
                    }
                    _ => "element",
                };
                Value::String(Rc::from(kind))
            }
            XmlOp::Name => match &state.value {
                XmlValue::Node(node) => match avm2_e4x::node_name(node) {
                    Some(name) => {
                        let attribute = node.borrow().kind == NodeKind::Attribute;
                        self.xml_qname_value(name, attribute)
                    }
                    None => Value::Null,
                },
                XmlValue::List(list) if list.len() == 1 => {
                    match avm2_e4x::node_name(&list.get(0).unwrap()) {
                        Some(name) => {
                            let node = list.get(0).unwrap();
                            let attribute = node.borrow().kind == NodeKind::Attribute;
                            self.xml_qname_value(name, attribute)
                        }
                        None => Value::Null,
                    }
                }
                _ => {
                    let message =
                        "Error #1086: The name method only works on lists containing one item.";
                    let error = self.new_error_obj("TypeError", message, 1086);
                    return Err(Avm2Error::Threw { value: error, offset });
                }
            },
            XmlOp::LocalName => match &state.value {
                XmlValue::Node(node) => match avm2_e4x::node_local_name(node) {
                    Some(local) => Value::String(Rc::from(local)),
                    None => Value::Null,
                },
                XmlValue::List(list) if list.len() == 1 => {
                    match avm2_e4x::node_local_name(&list.get(0).unwrap()) {
                        Some(local) => Value::String(Rc::from(local)),
                        None => Value::Null,
                    }
                }
                _ => Value::Null,
            },
            XmlOp::Namespace => {
                let undefined_prefix = args.is_empty() && match &state.value {
                    XmlValue::Node(node) => Self::xml_namespace_prefix_is_undefined(node),
                    XmlValue::List(list) if list.len() == 1 => {
                        Self::xml_namespace_prefix_is_undefined(&list.get(0).unwrap())
                    }
                    _ => false,
                };
                let namespace = match &state.value {
                    XmlValue::Node(node) => {
                        if let Some(arg) = args.first() {
                            let key = self.xml_query_value(abc, arg, offset)?;
                            avm2_e4x::in_scope_namespaces(node)
                                .into_iter()
                                .find(|ns| {
                                    if key.is_empty() {
                                        ns.prefix.is_none()
                                    } else {
                                        ns.prefix.as_deref() == Some(key.as_str())
                                            || ns.uri == key
                                    }
                                })
                        } else {
                            Some(avm2_e4x::node_namespace(node).unwrap_or_else(|| {
                                avm2_e4x::Namespace::with_prefix(Some(""), "")
                            }))
                        }
                    }
                    XmlValue::List(list) if list.len() == 1 => {
                        let node = list.get(0).unwrap();
                        if args.is_empty() {
                            Some(avm2_e4x::node_namespace(&node).unwrap_or_else(|| {
                                avm2_e4x::Namespace::with_prefix(Some(""), "")
                            }))
                        } else {
                            let key = self.xml_query_value(abc, &args[0], offset)?;
                            avm2_e4x::in_scope_namespaces(&node)
                                .into_iter()
                                .find(|ns| {
                                    if key.is_empty() {
                                        ns.prefix.is_none()
                                    } else {
                                        ns.prefix.as_deref() == Some(key.as_str())
                                            || ns.uri == key
                                    }
                                })
                        }
                    }
                    _ => None,
                };
                match namespace {
                    Some(ns) => {
                        let value = self.xml_namespace_value(ns);
                        if undefined_prefix {
                            if let Value::Object(id) = &value {
                                if let Some(obj) = self.heap.get_mut(*id) {
                                    obj.namespace_prefix = None;
                                }
                            }
                        }
                        value
                    }
                    None => Value::Undefined,
                }
            }
            XmlOp::Prefix => match &state.value {
                XmlValue::Node(node) => {
                    let namespace = avm2_e4x::node_namespace(node).unwrap_or_else(|| {
                        avm2_e4x::Namespace::with_prefix(Some(""), "")
                    });
                    Value::String(Rc::from(namespace.prefix.unwrap_or_default().as_str()))
                }
                XmlValue::List(list) if list.len() == 1 => {
                    let node = list.get(0).unwrap();
                    let namespace = avm2_e4x::node_namespace(&node).unwrap_or_else(|| {
                        avm2_e4x::Namespace::with_prefix(Some(""), "")
                    });
                    Value::String(Rc::from(namespace.prefix.unwrap_or_default().as_str()))
                }
                _ => Value::Undefined,
            },
            XmlOp::Attributes => match &state.value {
                XmlValue::Node(node) => self.xml_list_wrapper(node_list(node).attributes(), settings),
                XmlValue::List(list) => self.xml_list_wrapper(list.attributes(), settings),
                _ => self.xml_list_wrapper(avm2_e4x::XmlList::new(), settings),
            },
            XmlOp::Attribute => {
                let query = arg_string!(0);
                match &state.value {
                    XmlValue::Node(node) => self.xml_list_wrapper(
                        node_list(node).attribute(&query),
                        settings,
                    ),
                    XmlValue::List(list) => {
                        self.xml_list_wrapper(list.attribute(&query), settings)
                    }
                    _ => self.xml_list_wrapper(avm2_e4x::XmlList::new(), settings),
                }
            }
            XmlOp::Children => match &state.value {
                XmlValue::Node(node) => self.xml_list_wrapper(node_list(node).children(), settings),
                XmlValue::List(list) => self.xml_list_wrapper(list.children(), settings),
                _ => self.xml_list_wrapper(avm2_e4x::XmlList::new(), settings),
            },
            XmlOp::Child => {
                let query = arg_string!(0);
                if let Ok(index) = query.parse::<usize>() {
                    let result = match &state.value {
                        XmlValue::Node(node) => node
                            .borrow()
                            .children
                            .get(index)
                            .cloned()
                            .map(|child| avm2_e4x::XmlList::from_nodes(vec![child]))
                            .unwrap_or_default(),
                        XmlValue::List(list) => {
                            let mut children = Vec::new();
                            for node in &list.0 {
                                if let Some(child) = node.borrow().children.get(index) {
                                    children.push(child.clone());
                                }
                            }
                            avm2_e4x::XmlList::from_nodes(children)
                        }
                        _ => avm2_e4x::XmlList::new(),
                    };
                    return Ok(self.xml_list_wrapper(result, settings));
                }
                let nodes = match &state.value {
                    XmlValue::Node(node) => vec![node.clone()],
                    XmlValue::List(list) => list.0.clone(),
                    _ => Vec::new(),
                };
                let result = self.xml_query_nodes(&nodes, &query, false);
                self.xml_list_wrapper(result, settings)
            }
            XmlOp::Elements => {
                let query = match args.first() {
                    Some(value) => Some(self.xml_query_value(abc, value, offset)?),
                    None => None,
                };
                let list = match &state.value {
                    XmlValue::Node(node) => node_list(node),
                    XmlValue::List(list) => list.clone(),
                    _ => avm2_e4x::XmlList::new(),
                };
                let result = match query.as_deref() {
                    Some(name) => self.xml_query_nodes(&list.0, name, false),
                    None => list
                        .children()
                        .filter(|node| node.borrow().kind == NodeKind::Element),
                };
                self.xml_list_wrapper(result, settings)
            }
            XmlOp::Descendants => {
                let query = match args.first() {
                    Some(value) => Some(self.xml_query_value(abc, value, offset)?),
                    None => None,
                };
                let nodes = match &state.value {
                    XmlValue::Node(node) => vec![node.clone()],
                    XmlValue::List(list) => list.0.clone(),
                    _ => Vec::new(),
                };
                let query = query.as_deref().unwrap_or("*");
                let include_text = query.is_empty() || query == "*";
                let result = self.xml_descendant_nodes(&nodes, query, false, include_text);
                self.xml_list_wrapper(result, settings)
            }
            XmlOp::Text => match &state.value {
                XmlValue::Node(node) => self.xml_list_wrapper(node_list(node).text(), settings),
                XmlValue::List(list) => self.xml_list_wrapper(list.text(), settings),
                _ => self.xml_list_wrapper(avm2_e4x::XmlList::new(), settings),
            },
            XmlOp::Length => Value::Number(match &state.value {
                XmlValue::Node(_) => 1.0,
                XmlValue::List(list) => list.len() as f64,
                _ => 0.0,
            }),
            XmlOp::HasSimpleContent => Value::Bool(match &state.value {
                XmlValue::Node(node) => avm2_e4x::has_simple_content(node),
                XmlValue::List(list) => list.has_simple_content(),
                _ => false,
            }),
            XmlOp::HasComplexContent => Value::Bool(match &state.value {
                XmlValue::Node(node) => avm2_e4x::has_complex_content(node),
                XmlValue::List(list) => list.has_complex_content(),
                _ => false,
            }),
            XmlOp::Parent => match &state.value {
                XmlValue::Node(node) => match avm2_e4x::node_parent(node) {
                    Some(parent) => self.xml_node_wrapper(parent, settings),
                    None => Value::Undefined,
                },
                XmlValue::List(list) => {
                    if list.is_empty() {
                        return Ok(Value::Undefined);
                    }
                    let parent = avm2_e4x::node_parent(&list.get(0).unwrap());
                    for node in list.0.iter().skip(1) {
                        let other = avm2_e4x::node_parent(node);
                        let same = match (&parent, &other) {
                            (Some(left), Some(right)) => Rc::ptr_eq(left, right),
                            (None, None) => true,
                            _ => false,
                        };
                        if !same {
                            return Ok(Value::Undefined);
                        }
                    }
                    match parent {
                        Some(parent) => self.xml_node_wrapper(parent, settings),
                        None => Value::Undefined,
                    }
                }
                _ => Value::Undefined,
            },
            XmlOp::ChildIndex => match &state.value {
                XmlValue::Node(node) => {
                    Value::Number(avm2_e4x::node_child_index(node) as f64)
                }
                XmlValue::List(list) if list.len() == 1 => Value::Number(
                    avm2_e4x::node_child_index(&list.get(0).unwrap()) as f64,
                ),
                _ => Value::Number(-1.0),
            },
            XmlOp::Normalize => {
                match &state.value {
                    XmlValue::Node(node) => node_list(node).normalize(),
                    XmlValue::List(list) => {
                        // XMLList normalization also coalesces adjacent text
                        // items in the list itself. Empty text items disappear;
                        // whitespace-only items survive as one merged item.
                        let mut items: Vec<avm2_e4x::NodeRef> = Vec::new();
                        for node in &list.0 {
                            let kind = node.borrow().kind;
                            if matches!(kind, NodeKind::Text | NodeKind::CData) {
                                if let Some(last) = items.last() {
                                    if matches!(
                                        last.borrow().kind,
                                        NodeKind::Text | NodeKind::CData
                                    ) {
                                        let value = node.borrow().value.clone();
                                        last.borrow_mut().value.push_str(&value);
                                        node.borrow_mut().parent = None;
                                        continue;
                                    }
                                }
                                if !node.borrow().value.is_empty() {
                                    items.push(node.clone());
                                }
                            } else {
                                avm2_e4x::XmlList::from_nodes(vec![node.clone()]).normalize();
                                items.push(node.clone());
                            }
                        }
                        let normalized = avm2_e4x::XmlList::from_nodes(items);
                        if let Some(obj) = self.heap.get_mut(*id) {
                            if let Some(state) = obj.xml.as_mut() {
                                state.value = XmlValue::List(normalized);
                            }
                        }
                    }
                    _ => {}
                }
                Value::Undefined
            }
            XmlOp::Copy => match &state.value {
                XmlValue::Node(node) => {
                    self.xml_node_wrapper(avm2_e4x::deep_copy(node), settings)
                }
                XmlValue::List(list) => self.xml_list_wrapper(list.copy(), settings),
                _ => Value::Undefined,
            },
            XmlOp::Contains => {
                let value = arg_xml!(0);
                Value::Bool(match &state.value {
                    XmlValue::Node(node) => match value {
                        XmlValue::Node(other) => avm2_e4x::node_equals(node, &other),
                        _ => false,
                    },
                    XmlValue::List(list) => list.contains_value(&value),
                    _ => false,
                })
            }
            XmlOp::Concat => {
                let other = arg_xml!(0);
                let left = match &state.value {
                    XmlValue::Node(node) => node_list(node),
                    XmlValue::List(list) => list.clone(),
                    _ => avm2_e4x::XmlList::new(),
                };
                let right = match other {
                    XmlValue::Node(node) => node_list(&node),
                    XmlValue::List(list) => list,
                    _ => avm2_e4x::XmlList::new(),
                };
                self.xml_list_wrapper(left.concat(&right), settings)
            }
            XmlOp::IndexOf => {
                let needle = arg_string!(0);
                Value::Number(match &state.value {
                    XmlValue::Node(node) => node_list(node).index_of(&needle) as f64,
                    XmlValue::List(list) => list.index_of(&needle) as f64,
                    _ => -1.0,
                })
            }
            XmlOp::NamespaceDeclarations => match &state.value {
                XmlValue::Node(node) => {
                    self.xml_namespaces_array(avm2_e4x::namespace_declarations(node))
                }
                XmlValue::List(list) if list.len() == 1 => self.xml_namespaces_array(
                    avm2_e4x::namespace_declarations(&list.get(0).unwrap()),
                ),
                _ => self.new_array_with(Vec::new(), None),
            },
            XmlOp::InScopeNamespaces => match &state.value {
                XmlValue::Node(node) => {
                    self.xml_namespaces_array(self.xml_in_scope_namespaces(node))
                }
                XmlValue::List(list) if list.len() == 1 => self.xml_namespaces_array(
                    self.xml_in_scope_namespaces(&list.get(0).unwrap()),
                ),
                _ => self.new_array_with(Vec::new(), None),
            },
            XmlOp::SetName => {
                let value = args.first().cloned().unwrap_or(Value::Undefined);
                let notification_value = value.clone();
                let name = match value {
                    Value::Object(qid) => {
                        if let Some((uri, local)) = self
                            .heap
                            .get(qid)
                            .and_then(|o| o.qname.clone())
                        {
                            avm2_e4x::QName {
                                uri: uri.map(|u| u.to_string()),
                                local_name: local.to_string(),
                                prefix: self
                                    .heap
                                    .get(qid)
                                    .and_then(|o| o.namespace_prefix.clone())
                                    .map(|p| p.to_string()),
                            }
                        } else {
                            avm2_e4x::QName::new(None, &self.value_to_string(&value))
                        }
                    }
                    other => avm2_e4x::QName::new(None, &self.value_to_string(&other)),
                };
                let mut changed = Vec::new();
                match &state.value {
                    XmlValue::Node(node) => {
                        self.xml_set_node_name(node, &name, offset)?;
                        changed.push(node.clone());
                    }
                    XmlValue::List(list) if list.len() == 1 => {
                        let node = list.get(0).unwrap();
                        self.xml_set_node_name(&node, &name, offset)?;
                        changed.push(node);
                    }
                    _ => {}
                }
                for node in changed {
                    self.xml_notify(
                        abc,
                        &node,
                        "nameSet",
                        notification_value.clone(),
                        Value::String(Rc::from(name.local_name.clone())),
                        offset,
                    )?;
                }
                Value::Undefined
            }
            XmlOp::SetLocalName => {
                let local = args
                    .first()
                    .map(|value| self.value_to_string(value))
                    .unwrap_or_default();
                let mut changed = Vec::new();
                match &state.value {
                    XmlValue::Node(node) => {
                        let old = avm2_e4x::node_local_name(node).unwrap_or_default();
                        if let Some(name) = node.borrow_mut().name.as_mut() {
                            name.local_name = local.clone();
                        }
                        changed.push((node.clone(), old));
                    }
                    XmlValue::List(list) => {
                        for node in &list.0 {
                            let old = avm2_e4x::node_local_name(node).unwrap_or_default();
                            if let Some(name) = node.borrow_mut().name.as_mut() {
                                name.local_name = local.clone();
                            }
                            changed.push((node.clone(), old));
                        }
                    }
                    _ => {}
                }
                for (node, old) in changed {
                    self.xml_notify(
                        abc,
                        &node,
                        "nameSet",
                        Value::String(Rc::from(local.clone())),
                        Value::String(Rc::from(old)),
                        offset,
                    )?;
                }
                Value::Undefined
            }
            XmlOp::AddNamespace | XmlOp::RemoveNamespace => {
                let namespace = match args.first() {
                    Some(Value::Object(id)) => {
                        let obj = self.heap.get(*id);
                        avm2_e4x::Namespace {
                            uri: obj
                                .and_then(|obj| obj.namespace_uri.clone())
                                .map(|uri| uri.to_string())
                                .unwrap_or_default(),
                            prefix: obj
                                .and_then(|obj| obj.namespace_prefix.clone())
                                .map(|prefix| prefix.to_string()),
                        }
                    }
                    Some(value) => {
                        let uri = self.value_to_string(value);
                        avm2_e4x::Namespace::with_prefix(None, &uri)
                    }
                    None => avm2_e4x::Namespace::new(""),
                };
                if namespace.prefix.is_none() {
                    return Ok(Value::Undefined);
                }
                match &state.value {
                    XmlValue::Node(node) => {
                        if op == XmlOp::AddNamespace {
                            Self::xml_add_namespace_node(node, &namespace);
                        } else {
                            node.borrow_mut().ns_declarations.retain(|candidate| {
                                candidate.1 != namespace.uri
                                    || candidate.0 != namespace.prefix
                            });
                        }
                    }
                    XmlValue::List(list) => {
                        for node in &list.0 {
                            if op == XmlOp::AddNamespace {
                                Self::xml_add_namespace_node(node, &namespace);
                            } else {
                                node.borrow_mut().ns_declarations.retain(|candidate| {
                                    candidate.1 != namespace.uri
                                        || candidate.0 != namespace.prefix
                                });
                            }
                        }
                    }
                    _ => {}
                }
                Value::Undefined
            }
            XmlOp::AppendChild
            | XmlOp::PrependChild
            | XmlOp::InsertChildBefore
            | XmlOp::InsertChildAfter => {
                let value = arg_xml!(0);
                let name = if matches!(op, XmlOp::InsertChildBefore | XmlOp::InsertChildAfter) {
                    arg_string!(0)
                } else {
                    String::new()
                };
                let value_index = usize::from(matches!(
                    op,
                    XmlOp::InsertChildBefore | XmlOp::InsertChildAfter
                ));
                let value = if value_index == 1 {
                    arg_xml!(1)
                } else {
                    value
                };
                let value = Self::xml_value_for_parse(value);
                if op == XmlOp::AppendChild {
                    if let XmlValue::Str(text) = &value {
                        if text.is_empty() || text.trim().is_empty() {
                            match &state.value {
                                XmlValue::Node(node) => {
                                    avm2_e4x::append_child_node(
                                        node,
                                        &avm2_e4x::Node::text(text),
                                        true,
                                    );
                                }
                                XmlValue::List(list) => {
                                    for node in &list.0 {
                                        avm2_e4x::append_child_node(
                                            node,
                                            &avm2_e4x::Node::text(text),
                                            true,
                                        );
                                    }
                                }
                                _ => {}
                            }
                            return Ok(Value::Object(*id));
                        }
                    }
                }
                if op == XmlOp::AppendChild
                    && !matches!(value, XmlValue::Node(_) | XmlValue::List(_))
                {
                    if let XmlValue::Node(node) = &state.value {
                        let last_child = node.borrow().children.last().cloned();
                        if avm2_e4x::has_complex_content(node) {
                            if let Some(last_child) = last_child {
                                if last_child.borrow().kind == NodeKind::Element {
                                    let name = last_child
                                        .borrow()
                                        .name
                                        .clone()
                                        .unwrap_or_else(|| avm2_e4x::QName::new(None, ""));
                                    let text = value.to_xml_string(&settings);
                                    let new_child = avm2_e4x::Node::element(name);
                                    avm2_e4x::append_child_node(
                                        &new_child,
                                        &avm2_e4x::Node::text(&text),
                                        true,
                                    );
                                    avm2_e4x::append_child_node(node, &new_child, true);
                                    return Ok(Value::Object(*id));
                                }
                            }
                        }
                    }
                }
                // XMLList arguments move their nodes even in older SWFs;
                // single-node insertion retains the version-dependent copy
                // behavior implemented by the E4X model.
                let move_semantics = self.xml_caller_swf_version() > 20
                    || matches!(value, XmlValue::List(_));
                let mut last = None;
                match &state.value {
                    XmlValue::Node(node) => {
                        last = Some(match op {
                            XmlOp::AppendChild => avm2_e4x::append_child_value(
                                node,
                                &value,
                                &settings,
                                move_semantics,
                            )
                            .map_err(|e| self.xml_error(e, offset))?,
                            XmlOp::PrependChild => {
                                avm2_e4x::prepend_child_value(
                                    node,
                                    &value,
                                    &settings,
                                    move_semantics,
                                )
                                .map_err(|e| self.xml_error(e, offset))?;
                                node.clone()
                            }
                            XmlOp::InsertChildBefore => {
                                avm2_e4x::insert_child_before(
                                    node,
                                    &name,
                                    &value,
                                    &settings,
                                    move_semantics,
                                )
                                .map_err(|e| self.xml_error(e, offset))?;
                                node.clone()
                            }
                            XmlOp::InsertChildAfter => {
                                avm2_e4x::insert_child_after(
                                    node,
                                    &name,
                                    &value,
                                    &settings,
                                    move_semantics,
                                )
                                .map_err(|e| self.xml_error(e, offset))?;
                                node.clone()
                            }
                            _ => unreachable!(),
                        });
                    }
                    XmlValue::List(list) => {
                        for node in &list.0 {
                            match op {
                                XmlOp::AppendChild => {
                                    avm2_e4x::append_child_value(
                                        node,
                                        &value,
                                        &settings,
                                        move_semantics,
                                    )
                                    .map_err(|e| self.xml_error(e, offset))?;
                                }
                                XmlOp::PrependChild => {
                                    avm2_e4x::prepend_child_value(
                                        node,
                                        &value,
                                        &settings,
                                        move_semantics,
                                    )
                                    .map_err(|e| self.xml_error(e, offset))?;
                                }
                                XmlOp::InsertChildBefore => {
                                    avm2_e4x::insert_child_before(
                                        node,
                                        &name,
                                        &value,
                                        &settings,
                                        move_semantics,
                                    )
                                    .map_err(|e| self.xml_error(e, offset))?;
                                }
                                XmlOp::InsertChildAfter => {
                                    avm2_e4x::insert_child_after(
                                        node,
                                        &name,
                                        &value,
                                        &settings,
                                        move_semantics,
                                    )
                                    .map_err(|e| self.xml_error(e, offset))?;
                                }
                                _ => unreachable!(),
                            }
                        }
                    }
                    _ => {}
                }
                let _ = last;
                // Mutation methods return the receiver, not the inserted
                // node (notably `xml.appendChild(x).toXMLString()`).
                Value::Object(*id)
            }
            XmlOp::RemoveChild => {
                let name = arg_string!(0);
                let mut removed = false;
                match &state.value {
                    XmlValue::Node(node) => {
                        removed = avm2_e4x::remove_child(node, &name);
                    }
                    XmlValue::List(list) => {
                        for node in &list.0 {
                            removed |= avm2_e4x::remove_child(node, &name);
                        }
                    }
                    _ => {}
                }
                Value::Bool(removed)
            }
            XmlOp::Replace => {
                // ECMA-357 13.4.4.32 XML.prototype.replace(propertyName, value)
                let name = arg_string!(0);
                let value = arg_xml!(1);
                let replacement_nodes: Vec<avm2_e4x::NodeRef> = match &value {
                    XmlValue::Node(node) => vec![avm2_e4x::deep_copy(node)],
                    XmlValue::List(list) => {
                        list.0.iter().map(avm2_e4x::deep_copy).collect()
                    }
                    other => {
                        let text = other.to_xml_string(&settings);
                        vec![avm2_e4x::Node::text(&text)]
                    }
                };
                let targets: Vec<avm2_e4x::NodeRef> = match &state.value {
                    XmlValue::Node(node) => vec![node.clone()],
                    XmlValue::List(list) => list.0.clone(),
                    _ => Vec::new(),
                };
                for node in targets {
                    if node.borrow().kind != NodeKind::Element {
                        continue;
                    }
                    let index = if let Ok(index) = name.parse::<usize>() {
                        Some(index)
                    } else {
                        let local = name
                            .rsplit_once("::")
                            .map(|(_, l)| l)
                            .unwrap_or(&name);
                        node.borrow().children.iter().position(|child| {
                            let child = child.borrow();
                            child.kind == NodeKind::Element
                                && child
                                    .name
                                    .as_ref()
                                    .map(|n| n.local_name == local)
                                    .unwrap_or(false)
                        })
                    };
                    let Some(index) = index else { continue };
                    let len = node.borrow().children.len();
                    if index < len {
                        let removed = node.borrow_mut().children.remove(index);
                        removed.borrow_mut().parent = None;
                    } else if index > len {
                        continue;
                    }
                    let insert_at = index.min(node.borrow().children.len());
                    for (offset, replacement) in replacement_nodes.iter().enumerate() {
                        let copy = avm2_e4x::deep_copy(replacement);
                        copy.borrow_mut().parent = Some(Rc::downgrade(&node));
                        node.borrow_mut().children.insert(insert_at + offset, copy);
                    }
                }
                Value::Object(*id)
            }
            XmlOp::Split => {
                let separator = arg_string!(0);
                let text = match &state.value {
                    XmlValue::Node(node) => node_list(node).text_value(),
                    XmlValue::List(list) => list.text_value(),
                    _ => String::new(),
                };
                let parts: Vec<Value> = if separator.is_empty() {
                    text.chars()
                        .map(|ch| Value::String(Rc::from(ch.to_string())))
                        .collect()
                } else {
                    text.split(&separator)
                        .map(|part| Value::String(Rc::from(part)))
                        .collect()
                };
                self.new_array_with(parts, None)
            }
            XmlOp::Settings
            | XmlOp::SetSettings
            | XmlOp::DefaultSettings
            | XmlOp::Notification
            | XmlOp::SetNotification => unreachable!(),
        };
        Ok(out)
    }
}
