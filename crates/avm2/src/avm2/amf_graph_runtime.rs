use crate::avm2_amf_codec::{AmfGraph, AmfKind, AmfNode, AmfVersion, ClassDef, NodeId};

#[derive(Clone, Copy, PartialEq, Eq)]
enum AmfWriteContext {
    Root,
    Static,
    Dynamic,
    Array,
    Vector,
}

struct AmfGraphWrite<'a> {
    vm: &'a mut Avm2,
    abc: &'a abc::AbcFile,
    version: AmfVersion,
    offset: usize,
    graph: AmfGraph,
    objects: std::collections::HashMap<ObjId, NodeId>,
}

impl<'a> AmfGraphWrite<'a> {
    fn value(
        &mut self,
        value: &Value,
        context: AmfWriteContext,
    ) -> Result<NodeId, Avm2Error> {
        match value {
            Value::Undefined => Ok(if context == AmfWriteContext::Vector {
                self.graph.add_null()
            } else {
                self.graph.add_undefined()
            }),
            Value::Null => Ok(self.graph.add_null()),
            Value::Bool(v) => Ok(self.graph.add_bool(*v)),
            Value::Number(n) => {
                let integer = self.version == AmfVersion::Amf3
                    && n.is_finite()
                    && n.fract() == 0.0
                    && !(*n == 0.0 && n.is_sign_negative())
                    && (-268_435_456.0..=268_435_455.0).contains(n);
                Ok(if integer {
                    self.graph.add_integer(*n as i32)
                } else {
                    self.graph.add_number(*n)
                })
            }
            Value::String(s) => Ok(self.graph.add_string(s.to_string())),
            Value::Object(id) => {
                if self.vm.amf_function_object(*id)
                    || self
                        .vm
                        .class_idx_for_instance(*id)
                        .map(|ci| self.vm.class_is_display_object(ci))
                        .unwrap_or(false)
                {
                    return Ok(if context == AmfWriteContext::Vector {
                        self.graph.add_null()
                    } else {
                        self.graph.add_undefined()
                    });
                }
                if let Some(&cached) = self.objects.get(id) {
                    return Ok(cached);
                }
                self.object(*id)
            }
        }
    }

    fn object(&mut self, id: ObjId) -> Result<NodeId, Avm2Error> {
        if let Some(ba) = self
            .vm
            .heap
            .get(id)
            .and_then(|o| o.bytearray.clone())
        {
            let node = self.graph.add_byte_array(ba.bytes);
            self.objects.insert(id, node);
            return Ok(node);
        }
        if let Some(ms) = self.vm.heap.get(id).and_then(|o| o.date_ms) {
            let node = self.graph.add_date(ms, Some(0));
            self.objects.insert(id, node);
            return Ok(node);
        }
        if let Some(state) = self.vm.heap.get(id).and_then(|o| o.xml.clone()) {
            let class_name = self
                .vm
                .class_idx_for_instance(id)
                .map(|ci| self.vm.classes[ci].name.to_string())
                .unwrap_or_default();
            if class_name == "XMLList" {
                let alias = self.vm.amf_alias_for_id(id).unwrap_or_default();
                let node = if self.version == AmfVersion::Amf0 {
                    self.graph.add_object(None)
                } else {
                    self.graph.add_object(Some(ClassDef::named(alias)))
                };
                self.objects.insert(id, node);
                return Ok(node);
            }
            let text = match state.value {
                avm2_e4x::XmlValue::Node(node) => avm2_e4x::node_to_xml_string_indent(
                    &node,
                    self.vm.xml_settings.pretty_printing,
                    self.vm.xml_settings.pretty_indent,
                ),
                avm2_e4x::XmlValue::List(list) => list.to_xml_string_indent(
                    self.vm.xml_settings.pretty_printing,
                    self.vm.xml_settings.pretty_indent,
                ),
                _ => String::new(),
            };
            let node = self
                .graph
                .add_xml(text, class_name != "XMLDocument");
            self.objects.insert(id, node);
            return Ok(node);
        }
        if let Some(vector) = self.vm.heap.get(id).and_then(|o| o.vector.clone()) {
            return self.vector(id, vector);
        }
        if self.vm.heap.get(id).map(|o| o.is_dictionary).unwrap_or(false) {
            return self.dictionary(id);
        }
        if self.vm.heap.get(id).map(|o| o.is_array).unwrap_or(false) {
            return self.array(id);
        }
        self.generic_object(id)
    }

    fn array(&mut self, id: ObjId) -> Result<NodeId, Avm2Error> {
        let length = self.vm.array_length_of(id);
        let node = self.graph.add_array(Some(length as u32));
        self.objects.insert(id, node);
        let entries = self.vm.enumerants(id);
        let mut dense = Vec::new();
        let mut assoc = Vec::new();
        let mut skipped_index = false;
        for (name, value) in entries {
            let index = array_index_from_key(name.as_ref());
            if self.vm.amf_function_value(&value) {
                if index.is_some() {
                    skipped_index = true;
                }
                continue;
            }
            let child = self.value(&value, AmfWriteContext::Array)?;
            if let Some(index) = index {
                if !skipped_index && index == dense.len() {
                    dense.push(child);
                } else {
                    assoc.push((index.to_string(), child));
                }
            } else {
                assoc.push((name.to_string(), child));
            }
        }
        for child in dense {
            self.graph.add_item(node, child);
        }
        for (name, child) in assoc {
            self.graph.set_prop(node, name, child);
        }
        Ok(node)
    }

    fn vector(&mut self, id: ObjId, vector: VectorObj) -> Result<NodeId, Avm2Error> {
        let node = match vector.elem.clone() {
            VectorElem::Int => self
                .graph
                .add_vector_int(vector.items.iter().map(|v| v.as_int32()).collect(), vector.fixed),
            VectorElem::UInt => self.graph.add_vector_uint(
                vector.items.iter().map(|v| v.as_uint32()).collect(),
                vector.fixed,
            ),
            VectorElem::Number => self.graph.add_vector_double(
                vector.items.iter().map(|v| v.as_number()).collect(),
                vector.fixed,
            ),
            _ => {
                let type_name = self.vm.amf_vector_type_name(&vector.elem);
                self.graph
                    .add_vector_object(type_name, vector.fixed)
            }
        };
        self.objects.insert(id, node);
        if matches!(vector.elem, VectorElem::Int | VectorElem::UInt | VectorElem::Number) {
            return Ok(node);
        }
        let null_undefined = matches!(vector.elem, VectorElem::Object | VectorElem::Star);
        for value in vector.items {
            let child = if self.vm.amf_function_value(&value) {
                // Functions are Undefined on the wire. The decoder applies
                // Vector's undefined-to-null normalization when reading.
                self.graph.add_undefined()
            } else if matches!(value, Value::Undefined) && null_undefined {
                self.graph.add_null()
            } else {
                self.value(&value, AmfWriteContext::Vector)?
            };
            self.graph.add_item(node, child);
        }
        Ok(node)
    }

    fn dictionary(&mut self, id: ObjId) -> Result<NodeId, Avm2Error> {
        let (weak_keys, props, objects) = {
            let obj = self.vm.heap.get(id);
            (
                obj.map(|o| o.dict_weak_keys).unwrap_or(false),
                obj.map(|o| o.props.clone()).unwrap_or_default(),
                obj.map(|o| o.dict_objects.clone()).unwrap_or_default(),
            )
        };
        let node = self.graph.add_dictionary(weak_keys);
        self.objects.insert(id, node);
        for (name, value) in props {
            if name.is_empty() || self.vm.amf_function_value(&value) {
                continue;
            }
            let key = self.graph.add_string(name.to_string());
            let value = self.value(&value, AmfWriteContext::Dynamic)?;
            self.graph.add_item(node, key);
            self.graph.add_item(node, value);
        }
        for (key_id, value) in objects {
            let key = Value::Object(key_id);
            if self.vm.amf_function_value(&value) || self.vm.amf_function_value(&key) {
                continue;
            }
            let key = self.value(&key, AmfWriteContext::Dynamic)?;
            let value = self.value(&value, AmfWriteContext::Dynamic)?;
            self.graph.add_item(node, key);
            self.graph.add_item(node, value);
        }
        Ok(node)
    }

    fn generic_object(&mut self, id: ObjId) -> Result<NodeId, Avm2Error> {
        if self
            .vm
            .class_idx_for_instance(id)
            .map(|ci| &*self.vm.classes[ci].name == "QName")
            .unwrap_or(false)
        {
            let node = if self.version == AmfVersion::Amf0 {
                self.graph.add_object(None)
            } else {
                self.graph.add_object(Some(ClassDef::default()))
            };
            self.objects.insert(id, node);
            return Ok(node);
        }

        if self
            .vm
            .class_idx_for_instance(id)
            .map(|ci| &*self.vm.classes[ci].name == "Point")
            .unwrap_or(false)
        {
            let alias = self.vm.amf_alias_for_id(id).unwrap_or_default();
            let class_def = ClassDef {
                name: alias,
                dynamic: false,
                external: false,
                static_properties: vec!["x".to_string(), "y".to_string()],
            };
            let node = if self.version == AmfVersion::Amf0 {
                self.graph.add_object(None)
            } else {
                self.graph.add_object(Some(class_def))
            };
            self.objects.insert(id, node);
            for name in ["x", "y"] {
                let value = self.vm.resolve_property(
                    self.abc,
                    &Value::Object(id),
                    name,
                    self.offset,
                )?;
                let child = self.value(&value, AmfWriteContext::Static)?;
                self.graph.set_prop(node, name, child);
            }
            return Ok(node);
        }

        let (sealed, static_properties, alias, class_name) = self.vm.amf_class_info(id);
        let dynamic = !sealed && class_name != "XMLList";
        let class_def = ClassDef {
            name: alias.clone().unwrap_or_default(),
            dynamic,
            external: false,
            static_properties: static_properties.clone(),
        };
        let node = match self.version {
            AmfVersion::Amf3 => self.graph.add_object(Some(class_def)),
            AmfVersion::Amf0 => self.graph.add_object(None)
        };
        // Claim the reference slot before reading getters or proxy hooks.
        self.objects.insert(id, node);
        let mut properties = Vec::new();
        let mut seen = std::collections::HashSet::new();
        for name in static_properties {
            if !seen.insert(name.clone()) {
                continue;
            }
            let value = self.vm.resolve_property(
                self.abc,
                &Value::Object(id),
                &name,
                self.offset,
            )?;
            let child = self.value(&value, AmfWriteContext::Static)?;
            properties.push((name, child));
        }
        if dynamic {
            let entries = if self.vm.object_is_proxy(id) && !self.vm.is_dictionary_obj(id) {
                self.proxy_entries(id)?
            } else {
                self.vm
                    .enumerants(id)
                    .into_iter()
                    .map(|(name, value)| (name.to_string(), value))
                    .collect()
            };
            for (name, value) in entries {
                if seen.contains(&name) || self.vm.amf_function_value(&value) {
                    continue;
                }
                seen.insert(name.clone());
                let child = self.value(&value, AmfWriteContext::Dynamic)?;
                properties.push((name, child));
            }
        }
        for (name, child) in properties {
            self.graph.set_prop(node, name, child);
        }
        Ok(node)
    }

    fn proxy_entries(&mut self, id: ObjId) -> Result<Vec<(String, Value)>, Avm2Error> {
        let mut entries = Vec::new();
        let mut index = self
            .vm
            .proxy_next_name_index(self.abc, id, 0, self.offset)?;
        while index != 0 {
            let name = self.vm.call_proxy_hook(
                self.abc,
                id,
                "nextName",
                vec![Value::Number(index as f64)],
                self.offset,
            )?;
            let value = self.vm.call_proxy_hook(
                self.abc,
                id,
                "nextValue",
                vec![Value::Number(index as f64)],
                self.offset,
            )?;
            let name = self
                .vm
                .coerce_to_string_vm(self.abc, &name, self.offset, 0)?;
            entries.push((name, value));
            index = self
                .vm
                .proxy_next_name_index(self.abc, id, index, self.offset)?;
        }
        Ok(entries)
    }
}

struct AmfGraphRead<'a> {
    vm: &'a mut Avm2,
    abc: &'a abc::AbcFile,
    offset: usize,
    objects: std::collections::HashMap<NodeId, ObjId>,
}

impl<'a> AmfGraphRead<'a> {
    fn convert(&mut self, graph: &AmfGraph, id: NodeId) -> Result<Value, Avm2Error> {
        if let Some(&object) = self.objects.get(&id) {
            return Ok(Value::Object(object));
        }
        let Some(node) = graph.node(id).cloned() else {
            return Ok(Value::Undefined);
        };
        match node.kind.clone() {
            AmfKind::Undefined | AmfKind::Unsupported | AmfKind::External { .. } => {
                Ok(Value::Undefined)
            }
            AmfKind::Null => Ok(Value::Null),
            AmfKind::Bool(v) => Ok(Value::Bool(v)),
            AmfKind::Number(v) => Ok(Value::Number(v)),
            AmfKind::Integer(v) => Ok(Value::Number(v as f64)),
            AmfKind::Str(v) => Ok(Value::String(Rc::from(v.as_str()))),
            AmfKind::Date { time, .. } => {
                let object = self.vm.heap.allocate(ScriptObject {
                    prototype: self.vm.class_proto_obj("Date"),
                    date_ms: Some(time),
                    ..Default::default()
                });
                self.objects.insert(id, object);
                Ok(Value::Object(object))
            }
            AmfKind::Xml { text, is_string } => {
                let class_name = if is_string { "XML" } else { "XMLDocument" };
                let value = self.vm.construct_xml_value(
                    self.abc,
                    class_name,
                    &[Value::String(Rc::from(text.as_str()))],
                    self.offset,
                    false,
                )?;
                if let Value::Object(object) = value {
                    self.objects.insert(id, object);
                    Ok(Value::Object(object))
                } else {
                    Ok(value)
                }
            }
            AmfKind::ByteArray(bytes) => {
                let object = self.vm.amf_new_byte_array(bytes);
                self.objects.insert(id, object);
                Ok(Value::Object(object))
            }
            AmfKind::Array { length } => self.array(graph, id, &node, length),
            AmfKind::Object { class } => self.object(graph, id, &node, class),
            AmfKind::Dictionary { weak_keys } => {
                self.dictionary(graph, id, &node, weak_keys)
            }
            AmfKind::VectorInt { values, fixed } => {
                let object = self.vm.new_vector_value(
                    VectorElem::Int,
                    fixed,
                    values.into_iter().map(|v| Value::Number(v as f64)).collect(),
                );
                let Value::Object(object) = object else {
                    return Ok(Value::Undefined);
                };
                self.objects.insert(id, object);
                Ok(Value::Object(object))
            }
            AmfKind::VectorUInt { values, fixed } => {
                let object = self.vm.new_vector_value(
                    VectorElem::UInt,
                    fixed,
                    values.into_iter().map(|v| Value::Number(v as f64)).collect(),
                );
                let Value::Object(object) = object else {
                    return Ok(Value::Undefined);
                };
                self.objects.insert(id, object);
                Ok(Value::Object(object))
            }
            AmfKind::VectorDouble { values, fixed } => {
                let object = self.vm.new_vector_value(
                    VectorElem::Number,
                    fixed,
                    values.into_iter().map(Value::Number).collect(),
                );
                let Value::Object(object) = object else {
                    return Ok(Value::Undefined);
                };
                self.objects.insert(id, object);
                Ok(Value::Object(object))
            }
            AmfKind::VectorObject { type_name, fixed } => {
                self.vector_object(graph, id, &node, type_name, fixed)
            }
        }
    }

    fn object(
        &mut self,
        graph: &AmfGraph,
        id: NodeId,
        node: &AmfNode,
        class: Option<ClassDef>,
    ) -> Result<Value, Avm2Error> {
        let class_name = class
            .as_ref()
            .map(|c| c.name.as_str())
            .unwrap_or("");
        let object = self
            .vm
            .amf_construct_decoded_object(class_name, self.abc, self.offset)?;
        self.objects.insert(id, object);
        for (name, child) in &node.props {
            let value = self.convert(graph, *child)?;
            self.set_decoded_property(object, name, value)?;
        }
        Ok(Value::Object(object))
    }

    fn array(
        &mut self,
        graph: &AmfGraph,
        id: NodeId,
        node: &AmfNode,
        declared_length: Option<u32>,
    ) -> Result<Value, Avm2Error> {
        let numeric_props: Vec<(usize, String, NodeId)> = node
            .props
            .iter()
            .filter_map(|(name, child)| {
                array_index_from_key(name).map(|index| (index, name.clone(), *child))
            })
            .collect();
        let max_index = numeric_props
            .iter()
            .map(|(index, _, _)| *index)
            .max()
            .map(|index| index + 1)
            .unwrap_or(0);
        let mut length = if node.items.is_empty() {
            declared_length.unwrap_or(0) as usize
        } else {
            node.items.len()
        };
        length = length.max(max_index);
        let array = self.vm.new_array_with(vec![Value::Undefined; length], Some(length));
        let Value::Object(object) = array else {
            return Ok(Value::Undefined);
        };
        self.objects.insert(id, object);
        for (index, child) in node.items.iter().enumerate() {
            let value = self.convert(graph, *child)?;
            self.vm.set_dynamic_prop(object, &index.to_string(), value);
        }
        for (name, child) in &node.props {
            let value = self.convert(graph, *child)?;
            self.vm.set_dynamic_prop(object, name, value);
        }
        if let Some(length_value) = self.vm.heap.lookup(object, "length") {
            if length_value.as_uint32() as usize != length {
                self.vm
                    .heap
                    .set_prop(object, Rc::from("length"), Value::Number(length as f64));
            }
        }
        Ok(Value::Object(object))
    }

    fn dictionary(
        &mut self,
        graph: &AmfGraph,
        id: NodeId,
        node: &AmfNode,
        weak_keys: bool,
    ) -> Result<Value, Avm2Error> {
        let object = self.vm.heap.allocate(ScriptObject {
            prototype: self.vm.class_proto_obj("Dictionary"),
            is_dictionary: true,
            dict_weak_keys: weak_keys,
            ..Default::default()
        });
        self.objects.insert(id, object);
        for pair in node.items.chunks(2) {
            if pair.len() != 2 {
                break;
            }
            let key = self.convert(graph, pair[0])?;
            let value = self.convert(graph, pair[1])?;
            match key {
                Value::Object(key_id) => self.vm.heap.dict_object_set(object, key_id, value),
                other => {
                    let name = self
                        .vm
                        .coerce_to_string_vm(self.abc, &other, self.offset, 0)?;
                    self.vm.set_dynamic_prop(object, &name, value);
                }
            }
        }
        Ok(Value::Object(object))
    }

    fn vector_object(
        &mut self,
        graph: &AmfGraph,
        id: NodeId,
        node: &AmfNode,
        type_name: String,
        fixed: bool,
    ) -> Result<Value, Avm2Error> {
        let elem = self.vm.amf_vector_elem_from_name(&type_name);
        let value = self.vm.new_vector_value(elem, fixed, Vec::new());
        let Value::Object(object) = value else {
            return Ok(Value::Undefined);
        };
        self.objects.insert(id, object);
        let mut values = Vec::with_capacity(node.items.len());
        for child in &node.items {
            let value = self.convert(graph, *child)?;
            values.push(if matches!(value, Value::Undefined) {
                Value::Null
            } else {
                value
            });
        }
        self.vm.vector_write_items(object, values);
        Ok(Value::Object(object))
    }

    fn set_decoded_property(
        &mut self,
        object: ObjId,
        name: &str,
        value: Value,
    ) -> Result<(), Avm2Error> {
        // AMF3 sealed classes reject unknown properties instead of silently
        // creating dynamic ones.  Keep the existing setter/error path, but
        // synthesize the same ReferenceError #1056 before a sealed object's
        // unknown property reaches the ordinary dynamic-property fallback.
        let sealed = self
            .vm
            .class_idx_for_instance(object)
            .map(|ci| self.vm.amf_class_is_sealed(ci))
            .unwrap_or(false);
        let property_exists = self.vm.heap.lookup(object, name).is_some()
            || self.vm.lookup_accessor(object, name, true).is_some()
            || self.vm.lookup_accessor(object, name, false).is_some();
        let result = if sealed && !property_exists {
            let class_name = self
                .vm
                .class_idx_for_instance(object)
                .map(|ci| self.vm.amf_class_error_name(ci))
                .unwrap_or_else(|| "Object".to_string());
            Err(self.vm.dynamic_ref_error_with_class(
                1056,
                name,
                &class_name,
                self.offset,
            ))
        } else {
            self.vm.set_property_xml_aware(
                self.abc,
                object,
                name,
                value,
                false,
                self.offset,
            )
        };
        match result {
            Ok(()) => Ok(()),
            Err(Avm2Error::Threw { value, .. }) => {
                // Flash traces an AVM error raised by a user setter and
                // continues deserializing the remaining properties. Stringifying
                // the thrown value can itself throw; that error is deliberately
                // allowed to escape to the surrounding AS3 catch block.
                let text = self.vm.amf_throwable_string(self.abc, &value, self.offset)?;
                self.vm.trace_buf.borrow_mut().push(text);
                Ok(())
            }
            Err(_) => Ok(()),
        }
    }
}

impl Avm2 {
    /// AMF's sealed-class write error uses the compiler's private namespace
    /// (`Test.as$0.MySecondClass`), rather than only the local class name.
    fn amf_class_error_name(&self, ci: usize) -> String {
        let class = &self.classes[ci];
        let Some(abc) = self.abcs.get(class.abc_id as usize) else {
            return self.class_display_name(ci);
        };
        let Some(instance) = abc
            .instances
            .iter()
            .find(|instance| instance.init_method == class.ctor)
        else {
            return self.class_display_name(ci);
        };
        let Some(abc::Multiname::QName { namespace, name }) = abc.multiname(instance.name)
        else {
            return self.class_display_name(ci);
        };
        let Some(ns) = abc.namespace(*namespace) else {
            return self.class_display_name(ci);
        };
        if ns.kind == 0x05 {
            if let (Some(uri), Some(local)) = (
                abc.string(ns.name).filter(|uri| !uri.is_empty()),
                abc.string(*name),
            ) {
                return format!("{uri}.{local}");
            }
        }
        self.class_display_name(ci)
    }

    fn amf_function_object(&self, id: ObjId) -> bool {
        self.class_idx_by_obj.contains_key(&id)
            || self
                .heap
                .get(id)
                .map(|o| {
                    o.builtin.is_some()
                        || o.native.is_some()
                        || o.script_method.is_some()
                        || o.is_function_obj
                })
                .unwrap_or(false)
    }

    fn amf_function_value(&self, value: &Value) -> bool {
        matches!(value, Value::Object(id) if self.amf_function_object(*id))
    }

    fn amf_alias_for_id(&self, id: ObjId) -> Option<String> {
        let ci = self.class_idx_for_instance(id)?;
        let class_obj = self.classes[ci].class_obj;
        self.class_aliases
            .iter()
            .find(|(_, candidate)| **candidate == class_obj)
            .map(|(name, _)| name.clone())
    }

    fn amf_class_is_sealed(&self, ci: usize) -> bool {
        let class = &self.classes[ci];
        let Some(abc) = self.abcs.get(class.abc_id as usize) else {
            return false;
        };
        abc.instances
            .iter()
            .find(|instance| instance.init_method == class.ctor)
            .map(|instance| instance.is_sealed())
            .unwrap_or(false)
    }

    fn amf_class_info(
        &self,
        id: ObjId,
    ) -> (bool, Vec<String>, Option<String>, String) {
        let Some(ci) = self.class_idx_for_instance(id) else {
            return (false, Vec::new(), None, "Object".to_string());
        };
        let class_name = self.classes[ci].name.to_string();
        let sealed = self.amf_class_is_sealed(ci);
        let alias = self.amf_alias_for_id(id);
        let mut chain = Vec::new();
        let mut current = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(index) = current else { break };
            chain.push(index);
            current = self.classes[index].super_idx;
        }
        chain.reverse();
        let mut slots = Vec::new();
        let mut accessors: std::collections::HashMap<String, (bool, bool)> =
            std::collections::HashMap::new();
        for index in chain {
            let class = &self.classes[index];
            let Some(abc) = self.abcs.get(class.abc_id as usize).cloned() else {
                continue;
            };
            for trait_info in &class.instance_traits {
                let Some(name) = public_trait_name(&abc, trait_info.name) else {
                    continue;
                };
                match trait_info.kind {
                    abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. } => {
                        if !slots.contains(&name) {
                            slots.push(name);
                        }
                    }
                    abc::TraitKind::Getter { .. } => {
                        accessors.entry(name).or_insert((false, false)).0 = true;
                    }
                    abc::TraitKind::Setter { .. } => {
                        accessors.entry(name).or_insert((false, false)).1 = true;
                    }
                    _ => {}
                }
            }
        }
        for (name, (getter, setter)) in accessors {
            if getter && setter && !slots.contains(&name) {
                slots.push(name);
            }
        }
        slots.sort();
        slots.dedup();
        (sealed, slots, alias, class_name)
    }

    fn amf_vector_type_name(&self, elem: &VectorElem) -> String {
        match elem {
            VectorElem::Class { class_obj, .. } => self
                .class_aliases
                .iter()
                .find(|(_, candidate)| *candidate == class_obj)
                .map(|(name, _)| name.clone())
                .unwrap_or_default(),
            _ => String::new(),
        }
    }

    fn amf_vector_elem_from_name(&self, name: &str) -> VectorElem {
        match name {
            "" | "*" | "Object" => VectorElem::Object,
            "int" => VectorElem::Int,
            "uint" => VectorElem::UInt,
            "Number" | "number" => VectorElem::Number,
            "Boolean" | "boolean" | "bool" => VectorElem::Boolean,
            "String" | "string" => VectorElem::String,
            _ => {
                let class_obj = self.class_aliases.get(name).copied().or_else(|| {
                    self.class_by_name
                        .get(name)
                        .map(|ci| self.classes[*ci].class_obj)
                });
                let Some(class_obj) = class_obj else {
                    return VectorElem::Object;
                };
                let Some(ci) = self.class_idx_by_obj.get(&class_obj).copied() else {
                    return VectorElem::Object;
                };
                let qualified = self.class_qualified_name(ci);
                let local_name = self.classes[ci].name.to_string();
                let local = local_name
                    .rsplit("::")
                    .next()
                    .unwrap_or(&local_name)
                    .rsplit('.')
                    .next()
                    .unwrap_or(&local_name);
                VectorElem::Class {
                    class_obj,
                    local: Rc::from(local),
                    qualified,
                }
            }
        }
    }

    fn amf_new_byte_array(&mut self, bytes: Vec<u8>) -> ObjId {
        let enc = self
            .class_by_name
            .get("ByteArray")
            .and_then(|&ci| {
                self.heap
                    .lookup(self.classes[ci].class_obj, "defaultObjectEncoding")
            })
            .map(|v| v.as_uint32())
            .unwrap_or(3);
        self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("ByteArray"),
            bytearray: Some(crate::avm2_bytearray::ByteArrayData {
                bytes,
                position: 0,
                endian: crate::avm2_bytearray::Endian::BigEndian,
                object_encoding: enc,
            }),
            ..Default::default()
        })
    }

    fn amf_construct_decoded_object(
        &mut self,
        class_name: &str,
        abc: &abc::AbcFile,
        offset: usize,
    ) -> Result<ObjId, Avm2Error> {
        if class_name.is_empty() {
            return Ok(self.heap.allocate(ScriptObject {
                prototype: self.class_proto_obj("Object"),
                ..Default::default()
            }));
        }
        let Some(&class_obj) = self.class_aliases.get(class_name) else {
            return Ok(self.heap.allocate(ScriptObject {
                prototype: self.class_proto_obj("Object"),
                ..Default::default()
            }));
        };
        let is_xml_list = self
            .class_idx_by_obj
            .get(&class_obj)
            .map(|ci| &*self.classes[*ci].name == "XMLList")
            .unwrap_or(false);
        let value = if is_xml_list {
            self.construct_xml_value(abc, "XMLList", &[], offset, false)
        } else {
            self.construct_instance(abc, class_obj, Vec::new(), offset)
        };
        match value {
            Ok(Value::Object(id)) => Ok(id),
            _ => Ok(self.heap.allocate(ScriptObject {
                prototype: self.class_proto_obj("Object"),
                ..Default::default()
            })),
        }
    }

    fn avm_value_to_amf_graph(
        &mut self,
        abc: &abc::AbcFile,
        value: &Value,
        version: AmfVersion,
        offset: usize,
    ) -> Result<(AmfGraph, NodeId), Avm2Error> {
        let mut writer = AmfGraphWrite {
            vm: self,
            abc,
            version,
            offset,
            graph: AmfGraph::new(),
            objects: std::collections::HashMap::new(),
        };
        let root = writer.value(value, AmfWriteContext::Root)?;
        Ok((writer.graph, root))
    }

    fn amf_graph_to_avm(
        &mut self,
        abc: &abc::AbcFile,
        graph: &AmfGraph,
        root: NodeId,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let mut reader = AmfGraphRead {
            vm: self,
            abc,
            offset,
            objects: std::collections::HashMap::new(),
        };
        reader.convert(graph, root)
    }

    fn amf_throwable_string(
        &mut self,
        abc: &abc::AbcFile,
        value: &Value,
        offset: usize,
    ) -> Result<String, Avm2Error> {
        let Value::Object(id) = value else {
            return Ok(value.as_string());
        };
        // ToString on a thrown object is ToPrimitive with a string hint.
        // Unlike ordinary string interpolation, an object returned by both
        // toString and valueOf is an error (#1050), not a fallback string.
        for name in ["toString", "valueOf"] {
            let Some(function) = self.heap.lookup(*id, name) else {
                continue;
            };
            let callable = matches!(&function, Value::Object(function_id)
                if self.heap.get(*function_id).map(|o| {
                    o.builtin.is_some()
                        || o.native.is_some()
                        || o.script_method.is_some()
                        || o.is_function_obj
                }).unwrap_or(false));
            if !callable {
                continue;
            }
            let result = self.call_value(abc, function, Value::Object(*id), Vec::new(), offset)?;
            if !matches!(result, Value::Object(_)) {
                return Ok(result.as_string());
            }
        }
        let error = self.new_error_obj(
            "TypeError",
            "Error #1050: Cannot convert Object to primitive.",
            1050,
        );
        Err(Avm2Error::Threw {
            value: error,
            offset,
        })
    }

    fn ba_reference_error(&mut self, offset: usize) -> Avm2Error {
        let error = self.new_error_obj(
            "RangeError",
            "Error #2006: The input is not a valid AMF value.",
            2006,
        );
        Avm2Error::Threw {
            value: error,
            offset,
        }
    }
}
