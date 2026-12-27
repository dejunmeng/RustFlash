impl Avm2 {
    /// Build the standard Proxy stub error with the `Error$/throwError()` and
    /// `flash.utils::Proxy/...` native frames that Flash includes in the
    /// captured stack trace.
    fn proxy_illegal_operation_error(
        &mut self,
        method: &str,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let (code, frame) = match method {
            "getProperty" => (2088, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::getProperty()"),
            "setProperty" => (2089, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::setProperty()"),
            "callProperty" => (2090, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::callProperty()"),
            "hasProperty" => (2091, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::hasProperty()"),
            "deleteProperty" => (2092, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::deleteProperty()"),
            "getDescendants" => (2093, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::getDescendants()"),
            "nextNameIndex" => (2105, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::nextNameIndex()"),
            "nextName" => (2106, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::nextName()"),
            "nextValue" => (2107, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::nextValue()"),
            _ => (2093, "flash.utils::Proxy/http://www.adobe.com/2006/actionscript/flash/proxy::getDescendants()"),
        };
        let msg = format!(
            "Error #{code}: The Proxy class does not implement {method}. It must be overridden by a subclass."
        );
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(frame),
        });
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some("Error$/throwError()"),
        });
        let err = self.new_error_obj("IllegalOperationError", &msg, code);
        self.frames.pop();
        self.frames.pop();
        Err(Avm2Error::Threw { value: err, offset })
    }

    fn proxy_get_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        key: &str,
        qname: Value,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let local_key = key.rsplit_once("::").map(|(_, l)| l).unwrap_or(key);
        if let Some(v) = self.lookup_proxy_direct(id, key).or_else(|| {
            if local_key != key { self.lookup_proxy_direct(id, local_key) } else { None }
        }) {
            return Ok(v);
        }
        let getter = self.lookup_proxy_accessor(id, key, true).or_else(|| {
            if local_key != key { self.lookup_proxy_accessor(id, local_key, true) } else { None }
        });
        if let Some(getter) = getter {
            return self.call_value(abc, getter, Value::Object(id), Vec::new(), offset);
        }
        if local_key == "hasOwnProperty" {
            // Proxy inherits Object.prototype.hasOwnProperty, which on a Proxy
            // is routed through the hasProperty hook with a String argument.
            let fn_id = self.heap.allocate(ScriptObject {
                builtin: Some(BuiltinFn::ProxyHasOwnProperty),
                ..Default::default()
            });
            self.ensure_function_object(fn_id, 0);
            return Ok(Value::Object(fn_id));
        }
        self.call_proxy_hook(abc, id, "getProperty", vec![qname], offset)
    }

    fn proxy_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        key: &str,
        qname: Value,
        value: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        // Returns true when the assignment was handled by the proxy hook.
        let local_key = key.rsplit_once("::").map(|(_, l)| l).unwrap_or(key);
        let setter = self.lookup_proxy_accessor(id, key, false).or_else(|| {
            if local_key != key { self.lookup_proxy_accessor(id, local_key, false) } else { None }
        });
        if let Some(setter) = setter {
            self.call_value(abc, setter, Value::Object(id), vec![value], offset)?;
            return Ok(true);
        }
        let mut eff_key = key;
        let mut direct = false;
        if let Some(obj) = self.heap.get(id) {
            if obj.slot_names.iter().any(|n| &**n == key)
                || obj.props.iter().any(|(k, _)| &**k == key)
            {
                direct = true;
            }
        }
        if !direct && local_key != key {
            if let Some(obj) = self.heap.get(id) {
                if obj.slot_names.iter().any(|n| &**n == local_key)
                    || obj.props.iter().any(|(k, _)| &**k == local_key)
                {
                    direct = true;
                    eff_key = local_key;
                }
            }
        }
        if !direct {
            // A class trait (method/slot) in a user class proto is still a
            // vtable property even if the slot lives on the instance.
            let proto_direct = if let Some(obj) = self.heap.get(id) {
                obj.prototype.map(|proto| {
                    self.lookup_proxy_direct(proto, key).is_some()
                        || (local_key != key && self.lookup_proxy_direct(proto, local_key).is_some())
                }).unwrap_or(false)
            } else { false };
            if proto_direct {
                direct = true;
                eff_key = local_key;
            }
        }
        if direct {
            self.set_property_vm(abc, id, eff_key, value, offset)?;
            return Ok(false);
        }
        self.call_proxy_hook(abc, id, "setProperty", vec![qname, value], offset)?;
        Ok(true)
    }

    fn proxy_call_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        key: &str,
        qname: Value,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let local_key = key.rsplit_once("::").map(|(_, l)| l).unwrap_or(key);
        if let Some(f) = self.lookup_proxy_direct(id, key).or_else(|| {
            if local_key != key { self.lookup_proxy_direct(id, local_key) } else { None }
        }) {
            return self.call_value(abc, f, Value::Object(id), args, offset);
        }
        let getter = self.lookup_proxy_accessor(id, key, true).or_else(|| {
            if local_key != key { self.lookup_proxy_accessor(id, local_key, true) } else { None }
        });
        if let Some(getter) = getter {
            let f = self.call_value(abc, getter, Value::Object(id), Vec::new(), offset)?;
            return self.call_value(abc, f, Value::Object(id), args, offset);
        }
        // Proxy subclasses inherit the AS3 `Object.prototype.hasOwnProperty`
        // wrapper; on a Proxy this dispatches through `hasProperty` with the
        // coerced property name string.
        if local_key == "hasOwnProperty" {
            let name = match args.first() {
                Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                None => "undefined".to_string(),
            };
            let r = self.call_proxy_hook(
                abc,
                id,
                "hasProperty",
                vec![Value::String(Rc::from(name.as_str()))],
                offset,
            )?;
            return Ok(Value::Bool(r.as_bool()));
        }
        // Direct calls to the unimplemented Proxy base methods report the
        // method-specific IllegalOperationError rather than forwarding to the
        // proxy hook of another name.
        if let Some(method) = key.strip_prefix(
            "http://www.adobe.com/2006/actionscript/flash/proxy::",
        ) {
            if matches!(
                method,
                "getProperty"
                    | "setProperty"
                    | "callProperty"
                    | "hasProperty"
                    | "deleteProperty"
                    | "getDescendants"
                    | "nextNameIndex"
                    | "nextName"
                    | "nextValue"
            ) {
                return self.proxy_unimplemented_error(method, offset);
            }
        }
        let mut hook_args = Vec::with_capacity(args.len() + 1);
        hook_args.push(qname);
        hook_args.extend(args);
        self.call_proxy_hook(abc, id, "callProperty", hook_args, offset)
    }

    fn proxy_unimplemented_error(
        &mut self,
        method: &str,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        self.proxy_illegal_operation_error(method, offset)
    }

    fn proxy_next_name_index(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        cur: u32,
        offset: usize,
    ) -> Result<u32, Avm2Error> {
        let r = self.call_proxy_hook(
            abc,
            id,
            "nextNameIndex",
            vec![Value::Number(cur as f64)],
            offset,
        )?;
        let n = r.as_int32();
        Ok(if n > 0 { n as u32 } else { 0 })
    }

    /// Whether `key` is an installed method/class trait rather than an
    /// ordinary dynamic function-valued property.
    /// True when `name` names a Const slot in the receiver's class chain
    /// (AS3 rejects writes to const slots with #1074 — corpus
    /// `class_supercalls_errors`).
    fn slot_is_const_name(&self, id: ObjId, name: &str) -> bool {
        let Some(ci0) = self.class_idx_for_instance(id) else {
            return false;
        };
        let mut cur = Some(ci0);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = cur else { break };
            let class = &self.classes[ci];
            let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
                break;
            };
            if class.instance_traits.iter().any(|t| {
                matches!(t.kind, abc::TraitKind::Const { .. })
                    && multiname_name(cabc, t.name).as_deref() == Some(name)
            }) {
                return true;
            }
            cur = class.super_idx;
        }
        false
    }

    fn object_method_trait(&self, id: ObjId, key: &str) -> bool {
        let mut cur = Some(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(oid) = cur else { break };
            let Some(o) = self.heap.get(oid) else { break };
            if o.trait_names.iter().any(|name| &**name == key) {
                // Class traits also land in `trait_names`; only actual
                // method entries count as "methods" for the #1037 check
                // (`class_supercalls_mismatched`: assigning `MainTimeline =
                // class` must succeed).
                let is_method = o
                    .props
                    .iter()
                    .find(|(k, _)| &**k == key)
                    .map(|(_, v)| {
                        self.is_callable_value(v)
                            && !matches!(v, Value::Object(o) if self.class_idx_by_obj.contains_key(o))
                    })
                    .unwrap_or(false);
                if is_method {
                    return true;
                }
            }
            cur = o.prototype;
        }
        false
    }

    /// True when `key` names a fixed class/prototype trait (slot, accessor or
    /// inherited method), which cannot be removed by `delete`.
    fn object_delete_is_trait(&self, id: ObjId, key: &str) -> bool {
        let mut cur = Some(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(oid) = cur else { break };
            let Some(o) = self.heap.get(oid) else { break };
            if o.slot_names.iter().any(|n| &**n == key)
                || o.getters.iter().any(|(k, _)| &**k == key)
                || o.setters.iter().any(|(k, _)| &**k == key)
            {
                return true;
            }
            if oid != id
                && self.class_idx_by_proto.contains_key(&oid)
                && o.props.iter().any(|(k, _)| &**k == key)
            {
                return true;
            }
            cur = o.prototype;
        }
        false
    }

    fn proxy_delete_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        key: &str,
        qname: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let local_key = key.rsplit_once("::").map(|(_, l)| l).unwrap_or(key);
        if self.lookup_proxy_direct(id, key).is_some()
            || self.lookup_proxy_accessor(id, key, true).is_some()
            || self.lookup_proxy_accessor(id, key, false).is_some()
            || (local_key != key
                && (self.lookup_proxy_direct(id, local_key).is_some()
                    || self.lookup_proxy_accessor(id, local_key, true).is_some()
                    || self.lookup_proxy_accessor(id, local_key, false).is_some()))
        {
            return Ok(false);
        }
        let r = self.call_proxy_hook(abc, id, "deleteProperty", vec![qname], offset)?;
        Ok(r.as_bool())
    }

    /// Return the display name when `id` is a sealed object whose missing
    /// properties must raise ReferenceError #1069. Class objects and class
    /// prototypes have different lookup rules and are deliberately excluded.
    fn sealed_object_class_name(&self, id: ObjId) -> Option<String> {
        let obj = self.heap.get(id)?;
        if let Some(name) = obj.sealed_name.as_ref() {
            return Some(name.to_string());
        }
        if obj.is_activation {
            return Some("activation".to_string());
        }
        if self.class_idx_by_obj.contains_key(&id) || self.class_idx_by_proto.contains_key(&id) {
            return None;
        }
        let ci = self.class_idx_for_instance(id)?;
        let abc_id = self.classes[ci].abc_id;
        let instance_idx = self.created.iter().find_map(|(&(aid, idx), &rci)| {
            (aid == abc_id && rci == ci).then_some(idx)
        })?;
        let abc = self.abcs.get(abc_id as usize)?;
        if abc.instances.get(instance_idx as usize)?.is_sealed() {
            Some(self.class_error_name(ci))
        } else {
            None
        }
    }

    /// Whether an unqualified read of a class object would expose a
    /// protected/private static trait.  Qualified accesses retain the
    /// existing namespace-aware path.
    fn class_object_static_trait_hidden(&self, id: ObjId, name: &str) -> bool {
        let Some(&ci0) = self.class_idx_by_obj.get(&id) else { return false };
        let current_class = self.cur_class.last().copied()
            .or_else(|| self.frames.last().and_then(|frame| frame.class));
        let current_ci = current_class.and_then(|obj| self.class_idx_by_obj.get(&obj)).copied();
        let current_abc = self.frames.last().map(|frame| frame.abc_id);
        let mut current = Some(ci0);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = current else { break };
            let class = &self.classes[ci];
            let Some(abc) = self.abcs.get(class.abc_id as usize) else { break };
            if let Some(tr) = class.class_traits.iter().find(|tr| {
                multiname_name(abc, tr.name).as_deref() == Some(name)
            }) {
                let (abc::Multiname::QName { namespace, .. } | abc::Multiname::QNameA { namespace, .. }) = abc.multiname(tr.name).unwrap() else {
                    return false;
                };
                let Some(ns) = abc.namespace(*namespace) else { return false };
                let uri = abc.namespace_name(*namespace).unwrap_or("");
                return match ns.kind {
                    0x05 => {
                        if uri.contains(':') {
                            current_ci != Some(ci)
                        } else {
                            current_abc != Some(class.abc_id)
                        }
                    }
                    0x18 | 0x1a => {
                        let Some(mut derived) = current_ci else { return true };
                        let mut allowed = false;
                        for _ in 0..MAX_PROTO_DEPTH {
                            if derived == ci {
                                allowed = true;
                                break;
                            }
                            let Some(next) = self.classes[derived].super_idx else { break };
                            derived = next;
                        }
                        !allowed
                    }
                    _ => false,
                };
            }
            current = class.super_idx;
        }
        false
    }

    fn trait_accessible_from_current(&self, ci: usize, tr: &abc::Trait) -> bool {
        let class = &self.classes[ci];
        let Some(cabc) = self.abcs.get(class.abc_id as usize) else {
            return false;
        };
        let current_class = self.cur_class.last().copied()
            .or_else(|| self.frames.last().and_then(|frame| frame.class));
        let current_ci = current_class
            .and_then(|obj| self.class_idx_by_obj.get(&obj))
            .copied();
        let current_abc = self.frames.last().map(|frame| frame.abc_id);
        match cabc.multiname(tr.name) {
            Some(abc::Multiname::QName { namespace, .. }
            | abc::Multiname::QNameA { namespace, .. }) => {
                let Some(ns) = cabc.namespace(*namespace) else { return false };
                let uri = cabc.namespace_name(*namespace).unwrap_or("");
                match ns.kind {
                    0x16 => true,
                    0x08 => uri.is_empty() || current_abc == Some(class.abc_id),
                    0x05 => current_ci == Some(ci),
                    0x18 | 0x1a => {
                        let Some(mut derived) = current_ci else { return false };
                        let mut allowed = false;
                        for _ in 0..MAX_PROTO_DEPTH {
                            if derived == ci {
                                allowed = true;
                                break;
                            }
                            let Some(next) = self.classes[derived].super_idx else { break };
                            derived = next;
                        }
                        allowed
                    }
                    _ => current_ci == Some(ci) || current_abc == Some(class.abc_id),
                }
            }
            _ => true,
        }
    }

    /// Read the slot for the trait visible at the current class.  ABC slot
    /// names are local names, so a derived class can have a second slot with
    /// the same spelling.  Replaying the superclass-first layout finds the
    /// exact slot instead of letting `heap.lookup` always choose the last one.
    fn current_class_instance_slot(&self, id: ObjId, name: &str) -> Option<Value> {
        if name.contains("::")
            || self.class_idx_by_obj.contains_key(&id)
            || self.class_idx_by_proto.contains_key(&id)
        {
            return None;
        }
        let dynamic_ci = self.class_idx_for_instance(id)?;
        let mut chain = Vec::new();
        let mut cur = Some(dynamic_ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = cur else { break };
            chain.push(ci);
            cur = self.classes[ci].super_idx;
        }
        let current_class = self.cur_class.last().copied()
            .or_else(|| self.frames.last().and_then(|frame| frame.class));
        let current_ci = current_class
            .and_then(|obj| self.class_idx_by_obj.get(&obj))
            .copied();
        let current_abc = self.frames.last().map(|frame| frame.abc_id);
        let start = current_ci
            .and_then(|ci| chain.iter().position(|candidate| *candidate == ci))
            .unwrap_or(0);
        for &ci in chain.iter().skip(start) {
            let class = &self.classes[ci];
            let cabc = self.abcs.get(class.abc_id as usize)?;
            for (trait_index, tr) in class.instance_traits.iter().enumerate() {
                if !matches!(tr.kind, abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. }) {
                    continue;
                }
                if multiname_name(cabc, tr.name).as_deref() != Some(name) {
                    continue;
                }
                let accessible = self.trait_accessible_from_current(ci, tr);
                if !accessible {
                    continue;
                }
                return self.instance_slot_value_for_trait(id, ci, trait_index);
            }
        }
        None
    }

    fn instance_slot_value_for_trait(
        &self,
        id: ObjId,
        target_ci: usize,
        target_trait: usize,
    ) -> Option<Value> {
        let obj = self.heap.get(id)?;
        let dynamic_ci = self.class_idx_for_instance(id)?;
        let mut chain = Vec::new();
        let mut cur = Some(dynamic_ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = cur else { break };
            chain.push(ci);
            cur = self.classes[ci].super_idx;
        }
        chain.reverse();
        let mut simulated_len = 0usize;
        for ci in chain {
            let class = &self.classes[ci];
            let cabc = self.abcs.get(class.abc_id as usize)?;
            for (trait_index, tr) in class.instance_traits.iter().enumerate() {
                let slot_id = match tr.kind {
                    abc::TraitKind::Slot { slot_id, .. }
                    | abc::TraitKind::Const { slot_id, .. } => slot_id,
                    _ => continue,
                };
                let index = if slot_id != 0 {
                    slot_id as usize - 1
                } else {
                    simulated_len
                };
                if ci == target_ci && trait_index == target_trait {
                    let expected = multiname_property_name(cabc, tr.name)?;
                    if obj.slot_names.get(index).map(|n| &**n == expected).unwrap_or(false) {
                        return obj.slots.get(index).cloned();
                    }
                    return None;
                }
                simulated_len = simulated_len.max(index + 1);
            }
        }
        None
    }

    /// Object.hasOwnProperty is based on own traits as well as dynamic
    /// properties.  Class prototypes are vtables rather than ordinary ES3
    /// objects: their installed traits are not own dynamic properties.
    /// Trait name matching for string-keyed `hasOwnProperty`: a plain string
    /// lives in the unnamed public namespace, so a trait declared in an
    /// explicit non-empty namespace (such as the AS3 namespace used by ES4
    /// classes' `AS3 function` members) is not an own public property.
    fn trait_matches_public_name(&self, cabc: &abc::AbcFile, tr: &abc::Trait, name: &str) -> bool {
        let matches = multiname_name(cabc, tr.name).as_deref() == Some(name)
            || multiname_property_name(cabc, tr.name).as_deref() == Some(name);
        if !matches {
            return false;
        }
        match cabc.multiname(tr.name) {
            Some(abc::Multiname::QName { namespace, .. }
            | abc::Multiname::QNameA { namespace, .. }) => {
                if let Some(ns) = cabc.namespace(*namespace) {
                    if ns.kind == 0x08 {
                        let uri = cabc.namespace_name(*namespace).unwrap_or("");
                        if !uri.is_empty() {
                            return false;
                        }
                    }
                }
                true
            }
            _ => true,
        }
    }

    fn object_has_own_property(&self, id: ObjId, name: &str) -> bool {
        let Some(obj) = self.heap.get(id) else { return false };
        if self.class_idx_by_proto.contains_key(&id) {
            return obj.props.iter().any(|(key, _)| {
                &**key == name && !obj.trait_names.iter().any(|trait_name| trait_name == key)
            });
        }
        let static_object = self.class_idx_by_obj.contains_key(&id);
        let class_ci = if static_object {
            self.class_idx_by_obj.get(&id).copied()
        } else {
            self.class_idx_for_instance(id)
        };
        if let Some(dynamic_ci) = class_ci {
            let mut chain = Vec::new();
            let mut cur = Some(dynamic_ci);
            for _ in 0..MAX_PROTO_DEPTH {
                let Some(ci) = cur else { break };
                chain.push(ci);
                cur = self.classes[ci].super_idx;
            }
            let current_class = self.cur_class.last().copied()
                .or_else(|| self.frames.last().and_then(|frame| frame.class));
            let current_ci = current_class
                .and_then(|obj| self.class_idx_by_obj.get(&obj))
                .copied();
            let start = current_ci
                .and_then(|ci| chain.iter().position(|candidate| *candidate == ci))
                .unwrap_or(0);
            for &ci in chain.iter().skip(start) {
                let class = &self.classes[ci];
                let Some(cabc) = self.abcs.get(class.abc_id as usize) else { continue };
                let traits = if static_object {
                    &class.class_traits
                } else {
                    &class.instance_traits
                };
                for tr in traits {
                    if self.trait_matches_public_name(cabc, tr, name) {
                        return self.trait_accessible_from_current(ci, tr);
                    }
                }
            }
        }
        obj.props.iter().any(|(key, _)| &**key == name)
            || obj.slot_names.iter().any(|key| &**key == name)
    }

    /// Resolve a property read. `numeric_key` is true when the name came from
    /// a numeric literal/computed Numeric key (`MultinameL`), which Flash's
    /// JIT treats slightly differently from a string key at `u32::MAX`.
    /// `attribute` is true for E4X attribute multinames (`MultinameA`).
    fn resolve_property_ext(
        &mut self,
        abc: &abc::AbcFile,
        base: &Value,
        name: &str,
        offset: usize,
        numeric_key: bool,
        attribute: bool,
    ) -> Result<Value, Avm2Error> {
        self.resolve_property_ext_impl(abc, base, name, offset, numeric_key, attribute, true)
    }

    fn resolve_property_ext_impl(
        &mut self,
        abc: &abc::AbcFile,
        base: &Value,
        name: &str,
        offset: usize,
        numeric_key: bool,
        attribute: bool,
        use_current_class_slot: bool,
    ) -> Result<Value, Avm2Error> {
        if name == "currentDomain" {
            if let Value::Object(id) = base {
                let is_application_domain_class = self
                    .class_idx_by_obj
                    .get(id)
                    .map(|ci| &*self.classes[*ci].name == "ApplicationDomain")
                    .unwrap_or(false);
                if is_application_domain_class {
                    if let Some(Value::Object(domain)) = self.heap.lookup(*id, "currentDomain") {
                        let facade = self.heap.allocate(ScriptObject {
                            prototype: self.class_proto_obj("ApplicationDomain"),
                            ..Default::default()
                        });
                        self.heap.set_prop(
                            facade,
                            Rc::from("__application_domain"),
                            Value::Object(domain),
                        );
                        return Ok(Value::Object(facade));
                    }
                }
            }
        }
        if let Value::Object(id) = base {
            if !name.contains("::") && self.class_object_static_trait_hidden(*id, name) {
                return Ok(Value::Undefined);
            }
            if let Some(value) = self.sound_transform_get_property(*id, name) {
                return Ok(value);
            }
            if let Some(value) = self.perspective_get_property(*id, name) {
                return Ok(value);
            }
            if let Some(value) = self.geom2d_get_property(*id, name) {
                return Ok(value);
            }
            if let Some(value) = self.xml_socket_get_property(*id, name) {
                return Ok(value);
            }
            if let Some(value) = self.text_field_get_property(*id, name)? {
                return Ok(value);
            }
            if let Some(value) = self.event_get_property(*id, name) {
                return Ok(value);
            }
        }
        // XML names are namespace-sensitive and must be handled before the
        // ordinary qualified-name-to-local fallback below.
        if let Value::Object(id) = base {
            if self.xml_state(*id).is_some() {
                if let Some(value) = self.xml_get_property(*id, name, attribute)? {
                    return Ok(value);
                }
                if let Some((namespace, local)) = name.rsplit_once("::") {
                    if namespace != "*"
                        && (Self::xml_method_for_name(local).is_some()
                            || self.heap.lookup(*id, local).is_some())
                    {
                        return self.resolve_property_ext_impl(
                            abc,
                            base,
                            local,
                            offset,
                            numeric_key,
                            attribute,
                            use_current_class_slot,
                        );
                    }
                }
            }
        }
        // Interface-qualified multinames can carry a namespace URI such as
        // `flash.events:IEventDispatcher`, while the implementing class and
        // playerglobal prototypes store the trait under its local name. Try
        // the qualified name first (so an explicitly namespaced property keeps
        // precedence), then restart the complete lookup with the local name.
        // Restarting rather than just changing the final heap lookup also
        // covers accessors, native/display properties, primitive prototypes,
        // and builtin methods.
        if let Some((_, local)) = name.rsplit_once("::") {
            let direct_exists = match base {
                Value::Object(id) => {
                    self.heap.lookup(*id, name).is_some()
                        || self.lookup_accessor(*id, name, true).is_some()
                        || self.lookup_accessor(*id, name, false).is_some()
                }
                Value::String(_) => {
                    matches!(name, "length" | "constructor")
                        || self.lookup_class_proto("String", name).is_some()
                }
                Value::Number(_) => {
                    matches!(name, "constructor")
                        || self.lookup_class_proto("Number", name).is_some()
                }
                Value::Bool(_) => {
                    matches!(name, "constructor")
                        || self.lookup_class_proto("Boolean", name).is_some()
                }
                _ => false,
            };
            if !direct_exists {
                if let Value::Object(id) = base {
                    let local_exists = self.heap.lookup(*id, local).is_some()
                        || self.lookup_accessor(*id, local, true).is_some()
                        || self.lookup_accessor(*id, local, false).is_some();
                    if !local_exists {
                        if let Some(class) = self.sealed_object_class_name(*id) {
                            return Err(self.dynamic_ref_error_with_class(
                                1069, name, &class, offset,
                            ));
                        }
                    }
                }
                return self.resolve_property_ext_impl(
                    abc,
                    base,
                    local,
                    offset,
                    numeric_key,
                    attribute,
                    use_current_class_slot,
                );
            }
        }
        let v = match base {
            Value::Object(id) => {
                if let Some(class) = self.sealed_object_class_name(*id) {
                    if self.lookup_accessor(*id, name, false).is_some()
                        && self.lookup_accessor(*id, name, true).is_none()
                    {
                        let err = self.new_error_obj(
                            "ReferenceError",
                            &format!("Error #1077: Illegal read of write-only property {name} on {class}."),
                            1077,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
                let loader_info_blocked = matches!(name, "frameRate" | "actionScriptVersion")
                    && self
                        .class_idx_for_instance(*id)
                        .map(|ci| self.class_is_kind(ci, "LoaderInfo"))
                        .unwrap_or(false)
                    && !matches!(
                        self.heap.lookup(*id, "content"),
                        Some(Value::Object(_))
                    );
                if loader_info_blocked {
                    let err = self.new_error_obj(
                        "Error",
                        "Error #2099: The loading object is not sufficiently loaded to provide this information.",
                        2099,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                // `Class.length` is the constructor's declared parameter
                // count (Flash's fixed arities for builtin natives).
                if name == "length"
                    && self.class_idx_by_obj.contains_key(id)
                    && !self
                        .heap
                        .get(*id)
                        .map(|o| o.props.iter().any(|(k, _)| &**k == "length"))
                        .unwrap_or(false)
                {
                    return Ok(Value::Number(f64::from(self.class_object_length(*id))));
                }
                if self.mouse_class_object() == Some(*id) && name == "cursor" {
                    return Ok(Value::String(Rc::from(self.mouse_cursor_value())));
                }
                if self.object_is_application_domain(*id) && name == "domainMemory" {
                    return Ok(self
                        .domain_memory
                        .get(&self.application_domain_key(*id))
                        .copied()
                        .map(Value::Object)
                        .unwrap_or(Value::Null));
                }
                if self.object_is_application_domain(*id) && name == "parentDomain" {
                    return Ok(self
                        .application_domains
                        .get(&self.application_domain_key(*id))
                        .and_then(|state| state.parent)
                        .map(Value::Object)
                        .unwrap_or(Value::Null));
                }
                if let Some(v) = self.net_connection_get_prop(*id, name, offset)? {
                    return Ok(v);
                }
                if name == "prototype"
                    && !self.class_idx_by_obj.contains_key(id)
                    && self.heap.get(*id).map(|o| o.is_function_obj).unwrap_or(false)
                {
                    return Ok(self
                        .heap
                        .get(*id)
                        .and_then(|o| o.es3_prototype)
                        .map(Value::Object)
                        .unwrap_or(Value::Undefined));
                }
                if let Some((uri, local)) = self.heap.get(*id).and_then(|o| o.qname.clone()) {
                    match name {
                        "uri" => {
                            return Ok(match uri {
                                Some(u) => Value::String(u),
                                None => Value::Null,
                            })
                        }
                        "localName" => return Ok(Value::String(local)),
                        "prefix" => {
                            return Ok(self
                                .heap
                                .get(*id)
                                .and_then(|o| o.namespace_prefix.clone())
                                .map(Value::String)
                                .unwrap_or(Value::Undefined));
                        }
                        _ => {}
                    }
                }
                if let Some(uri) = self.heap.get(*id).and_then(|o| o.namespace_uri.clone()) {
                    match name {
                        "uri" => return Ok(Value::String(uri)),
                        "prefix" => {
                            return Ok(self
                                .heap
                                .get(*id)
                                .and_then(|o| o.namespace_prefix.clone())
                                .map(Value::String)
                                .unwrap_or(Value::Undefined))
                        }
                        _ => {}
                    }
                }
                if let Some((elem, fixed, len)) = self
                    .heap
                    .get(*id)
                    .and_then(|o| o.vector.as_ref())
                    .map(|v| (v.elem.clone(), v.fixed, v.items.len()))
                {
                    if name == "length" {
                        return Ok(Value::Number(len as f64));
                    }
                    if name == "fixed" {
                        return Ok(Value::Bool(fixed));
                    }
                    if let Ok(index) = name.parse::<f64>() {
                        let u32_index = index as u32;
                        let string_excluded = !numeric_key && u32_index == u32::MAX;
                        if u32_index as f64 == index && !string_excluded {
                            let idx = u32_index as usize;
                            if idx < len {
                                let v = self
                                    .heap
                                    .get(*id)
                                    .and_then(|o| o.vector.as_ref())
                                    .and_then(|v| v.items.get(idx).cloned())
                                    .unwrap_or(Value::Undefined);
                                return Ok(v);
                            }
                            return Err(self.vector_range_error(idx as f64, len, offset));
                        }
                        if self.swf_version >= 11 {
                            return Err(self.vector_range_error(index, len, offset));
                        } else if index > 0.0 {
                            return Err(self.vector_reference_error(name, &elem, offset));
                        }
                    }
                }
                if let Some(ba) = self.heap.get(*id).and_then(|o| o.bytearray.as_ref()) {
                    if !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) {
                        if let Ok(idx) = name.parse::<usize>() {
                            return Ok(ba
                                .bytes
                                .get(idx)
                                .map(|&b| Value::Number(b as f64))
                                .unwrap_or(Value::Undefined));
                        }
                    }
                    match name {
                        "bytesAvailable" => {
                            return Ok(Value::Number(
                                ba.length().saturating_sub(ba.position) as f64,
                            ))
                        }
                        "length" => return Ok(Value::Number(ba.length() as f64)),
                        "position" => return Ok(Value::Number(ba.position as f64)),
                        "endian" => {
                            let s = match ba.endian {
                                crate::avm2_bytearray::Endian::BigEndian => "bigEndian",
                                crate::avm2_bytearray::Endian::LittleEndian => "littleEndian",
                            };
                            return Ok(Value::String(Rc::from(s)));
                        }
                        "objectEncoding" => {
                            return Ok(Value::Number(ba.object_encoding as f64))
                        }
                        "shareable" => return Ok(Value::Bool(false)),
                        _ => {}
                    }
                }
                if self.bitmapdata_early_invalid.contains(id) {
                    return Err(self.bitmapdata_err(
                        crate::avm2_bitmapdata::BitmapDataError::InvalidBitmapData,
                        offset,
                    ));
                }
                if let Some(bd) = self.heap.get(*id).and_then(|o| o.bitmap_data.clone()) {
                    // Errors from these native getters capture Flash's native
                    // frame name in their stack traces.
                    match name {
                        "width" => {
                            return match bd.width() {
                                Ok(w) => Ok(Value::Number(w as f64)),
                                Err(e) => {
                                    self.frames.push(FrameInfo {
                                        abc_id: 0,
                                        method: 0,
                                        class: None,
                                        builtin: Some("flash.display::BitmapData/get width()"),
                                    });
                                    let err = self.bitmapdata_err(e, offset);
                                    self.frames.pop();
                                    Err(err)
                                }
                            }
                        }
                        "height" => {
                            return match bd.height() {
                                Ok(h) => Ok(Value::Number(h as f64)),
                                Err(e) => {
                                    self.frames.push(FrameInfo {
                                        abc_id: 0,
                                        method: 0,
                                        class: None,
                                        builtin: Some("flash.display::BitmapData/get height()"),
                                    });
                                    let err = self.bitmapdata_err(e, offset);
                                    self.frames.pop();
                                    Err(err)
                                }
                            }
                        }
                        "transparent" => {
                            return match bd.transparent() {
                                Ok(t) => Ok(Value::Bool(t)),
                                Err(e) => {
                                    self.frames.push(FrameInfo {
                                        abc_id: 0,
                                        method: 0,
                                        class: None,
                                        builtin: Some("flash.display::BitmapData/get transparent()"),
                                    });
                                    let err = self.bitmapdata_err(e, offset);
                                    self.frames.pop();
                                    Err(err)
                                }
                            }
                        }
                        "rect" => {
                            let r = match bd.rect() {
                                Ok(r) => r,
                                Err(e) => {
                                    self.frames.push(FrameInfo {
                                        abc_id: 0,
                                        method: 0,
                                        class: None,
                                        builtin: Some("flash.display::BitmapData/get rect()"),
                                    });
                                    let err = self.bitmapdata_err(e, offset);
                                    self.frames.pop();
                                    return Err(err);
                                }
                            };
                            return Ok(self.new_rect_value(r.x, r.y, r.width, r.height));
                        }
                        _ => {}
                    }
                }
                if let Some(bm) = self.heap.get(*id).and_then(|o| o.bitmap.clone()) {
                    match name {
                        "bitmapData" => {
                            return Ok(match bm.bitmap_data {
                                Some(d) => Value::Object(d),
                                None => Value::Null,
                            })
                        }
                        "pixelSnapping" => return Ok(Value::String(bm.pixel_snapping)),
                        "smoothing" => return Ok(Value::Bool(bm.smoothing)),
                        _ => {}
                    }
                }
                if let Some(info) = self.heap.get(*id).and_then(|o| o.regexp.as_ref()) {
                    match name {
                        "source" => return Ok(Value::String(Rc::clone(&info.source))),
                        "global" => return Ok(Value::Bool(info.flags.contains('g'))),
                        "ignoreCase" => return Ok(Value::Bool(info.flags.contains('i'))),
                        "multiline" => return Ok(Value::Bool(info.flags.contains('m'))),
                        "dotall" => return Ok(Value::Bool(info.flags.contains('s'))),
                        "extended" => return Ok(Value::Bool(info.flags.contains('x'))),
                        "lastIndex" => return Ok(Value::Number(info.last_index as f64)),
                        _ => {}
                    }
                }
                if let Some(mat) = self.heap.get(*id).and_then(|o| o.matrix3d.clone()) {
                    match name {
                        "rawData" => {
                            let items = mat
                                .raw_data()
                                .into_iter()
                                .map(Value::Number)
                                .collect();
                            return Ok(self.new_vector_value(
                                VectorElem::Number,
                                false,
                                items,
                            ));
                        }
                        "position" => {
                            return Ok(self.new_vector3d_value(mat.position()));
                        }
                        "determinant" => {
                            return Ok(Value::Number(mat.determinant()));
                        }
                        _ => {}
                    }
                    if name.len() == 3
                        && name.as_bytes()[0] == b'm'
                        && (b'1'..=b'4').contains(&name.as_bytes()[1])
                        && (b'1'..=b'4').contains(&name.as_bytes()[2])
                    {
                        let idx = ((name.as_bytes()[1] - b'1') * 4
                            + (name.as_bytes()[2] - b'1')) as usize;
                        return Ok(Value::Number(mat.raw_data()[idx]));
                    }
                }
                if let Some(v) = self.heap.get(*id).and_then(|o| o.vector3d) {
                    match name {
                        "x" => return Ok(Value::Number(v[0])),
                        "y" => return Ok(Value::Number(v[1])),
                        "z" => return Ok(Value::Number(v[2])),
                        "w" => return Ok(Value::Number(v[3])),
                        "length" => {
                            return Ok(Value::Number(
                                (v[0] * v[0] + v[1] * v[1] + v[2] * v[2]).sqrt(),
                            ))
                        }
                        "lengthSquared" => {
                            return Ok(Value::Number(
                                v[0] * v[0] + v[1] * v[1] + v[2] * v[2],
                            ))
                        }
                        _ => {}
                    }
                }
                if let Some(acc) = self.lookup_accessor(*id, name, true) {
                    return self.call_value(abc, acc, base.clone(), Vec::new(), offset);
                }
                if self.object_is_display(*id) && !self.object_has_own_slot(*id, name) {
                    if let Some(v) = self.display_get_prop(abc, *id, name, offset)? {
                        return Ok(v);
                    }
                }
                if let Some(owner) = self.heap.get(*id).and_then(|o| o.transform_of) {
                    if let Some(v) = self.transform_get_prop(owner, name)? {
                        return Ok(v);
                    }
                }
                if use_current_class_slot {
                    if let Some(value) = self.current_class_instance_slot(*id, name) {
                        return Ok(value);
                    }
                }
                let found = if name == "length" && self.heap.get(*id).map(|o| o.is_array).unwrap_or(false) {
                    Some(Value::Number(self.array_length_of(*id) as f64))
                } else if let Some(alias) = self.package_namespace_alias(*id, name) {
                    self.heap.lookup(*id, &alias)
                } else {
                    self.heap.lookup(*id, name)
                };
                match found {
                    Some(v) => v,
                    None => {
                        if let Some(class) = self.sealed_object_class_name(*id) {
                            return Err(self.dynamic_ref_error_with_class(
                                1069, name, &class, offset,
                            ));
                        }
                        Value::Undefined
                    }
                }
            }
            Value::String(s) => {
                if attribute {
                    if let Some(v) = Self::xml_attribute_lookup(s, name) {
                        return Ok(Value::String(Rc::from(v)));
                    }
                }
                if name == "length" {
                    Value::Number(s.encode_utf16().count() as f64)
                } else if name == "constructor" {
                    self.class_by_name
                        .get("String")
                        .map(|&ci| Value::Object(self.classes[ci].class_obj))
                        .unwrap_or(Value::Undefined)
                } else {
                    let m = self.lookup_class_proto("String", name).unwrap_or(Value::Undefined);
                    self.bind_primitive_method_value(base.clone(), m)
                }
            }
            Value::Number(_) => {
                if name == "constructor" {
                    self.class_by_name
                        .get("Number")
                        .map(|&ci| Value::Object(self.classes[ci].class_obj))
                        .unwrap_or(Value::Undefined)
                } else {
                    let m = self.lookup_class_proto("Number", name).unwrap_or(Value::Undefined);
                    self.bind_primitive_method_value(base.clone(), m)
                }
            }
            Value::Bool(_) => {
                if name == "constructor" {
                    self.class_by_name
                        .get("Boolean")
                        .map(|&ci| Value::Object(self.classes[ci].class_obj))
                        .unwrap_or(Value::Undefined)
                } else {
                    let m = self.lookup_class_proto("Boolean", name).unwrap_or(Value::Undefined);
                    self.bind_primitive_method_value(base.clone(), m)
                }
            }
            // Ruffle's `Value::null_check`: undefined and null are distinct
            // catchable property-access errors (#1010 and #1009).
            Value::Undefined => return Err(self.undefined_reference_error(offset)),
            Value::Null => return Err(self.null_reference_error(offset)),
            _ => return Err(self.null_reference_error(offset)),
        };
        self.ensure_script_for_value(&v)?;
        Ok(v)
    }

    /// Resolve a PackageNamespace trait through a Namespace QName with the
    /// same URI. ABC distinguishes these two namespace kinds, but AVM2 treats
    /// them as public namespaces for property lookup. Package classes are
    /// stored under their local names for compatibility with scoped lookups,
    /// so retain that representation and add this narrow alias only when the
    /// qualified name was not found directly.
    fn package_namespace_alias(&self, id: ObjId, name: &str) -> Option<String> {
        let (uri, local) = name.rsplit_once("::")?;
        if self.heap.lookup(id, name).is_some() {
            return None;
        }
        let ci = self
            .class_idx_by_obj
            .get(&id)
            .copied()
            .or_else(|| self.class_idx_for_instance(id))?;
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = cur else { break };
            let class = &self.classes[ci];
            let class_abc = self.abcs.get(class.abc_id as usize)?;
            let matches = |tr: &abc::Trait| {
                let (namespace, trait_local) = match class_abc.multiname(tr.name)? {
                    abc::Multiname::QName { namespace, name }
                    | abc::Multiname::QNameA { namespace, name } => (*namespace, class_abc.string(*name)?),
                    _ => return Some(false),
                };
                let ns = class_abc.namespace(namespace)?;
                let namespace_uri = class_abc.namespace_name(namespace).unwrap_or("");
                let interface_match = class.interfaces.iter().any(|interface| {
                    interface.as_ref() == uri
                        || interface.rsplit(&['.', ':'][..]).next() == Some(uri)
                });
                Some(
                    trait_local == local
                        && ((ns.kind == 0x16 && namespace_uri == uri)
                            || (matches!(ns.kind, 0x08 | 0x16)
                                && namespace_uri.is_empty()
                                && interface_match)),
                )
            };
            if class
                .instance_traits
                .iter()
                .chain(class.class_traits.iter())
                .any(|tr| matches(tr).unwrap_or(false))
            {
                return Some(local.to_string());
            }
            cur = class.super_idx;
        }
        None
    }

    fn lookup_scope_value(&mut self, scope: ObjId, name: &str) -> Option<Value> {
        if let Some(state) = self.xml_state(scope) {
            if state.legacy {
                if let Ok(Some(value)) = self.legacy_xml_get_property(scope, &state, name) {
                    return Some(value);
                }
            }
        }
        // GetLex reads through the display object's native properties, just
        // as GetProperty does (and as FindPropStrict's scope_has_property
        // already assumes): an unqualified mouseX/mouseY or currentScene in a
        // document-class method must not miss the display object's getters.
        if self.object_is_display(scope) && !self.object_has_own_slot(scope, name) {
            match name {
                "mouseX" => return Some(Value::Number(self.display_mouse_coord(scope, true))),
                "mouseY" => return Some(Value::Number(self.display_mouse_coord(scope, false))),
                _ => {}
            }
            if let Some(abc) = self.abcs.first().cloned() {
                if let Ok(Some(v)) = self.display_get_prop(&abc, scope, name, 0) {
                    return Some(v);
                }
            }
        }
        self.heap.lookup(scope, name)
    }

    /// Scope lookup that also resolves trait getters and propagates errors
    /// thrown by their bodies. Returns the value and whether ordinary method
    /// binding still applies (getter results are not bound to the scope).
    fn lookup_scope_value_vm(
        &mut self,
        scope: ObjId,
        narrow: Option<ObjId>,
        abc: &abc::AbcFile,
        name: &str,
        offset: usize,
        skip_activation: bool,
    ) -> Result<Option<(Value, bool)>, Avm2Error> {
        // Activation body traits live in the method's private namespace;
        // a lexical lookup through a protected/package namespace (class
        // fields/methods) must not be shadowed by a same-named local.
        if skip_activation
            && self
                .heap
                .get(scope)
                .map(|o| o.is_activation)
                .unwrap_or(false)
        {
            return Ok(None);
        }
        // avmplus's scope optimizer resolves a name against the STATIC type
        // of each scope entry: a class-typed `Coerce` narrows the entry's
        // type, so traits only present on the runtime class are skipped
        // (test `avm2/scope_optimizations`: `Coerce Superclass` makes
        // GetLex skip Subclass's `field` slot and find the script trait).
        if let Some(static_cls) = narrow {
            let scope_is_class_obj = self.class_idx_by_obj.contains_key(&scope);
            if !self.static_class_has_trait(static_cls, name)
                && !(scope_is_class_obj && self.class_object_has_static_trait(scope, name))
            {
                if std::env::var("RF_AUTO").is_ok() && matches!(name, "textHeight" | "textWidth") {
                    let scn = self.class_idx_for_instance(scope).map(|ci| self.classes[ci].name.to_string()).unwrap_or_default();
                    let ncn = self.class_idx_by_obj.get(&static_cls).map(|ci| self.classes[*ci].name.to_string()).unwrap_or_default();
                    eprintln!("RF_AUTO narrow-skip scope={scope:?} {scn} name={name} static={ncn}");
                }
                return Ok(None);
            }
        }
        if std::env::var("RF_AUTO").is_ok() && matches!(name, "textHeight" | "textWidth") {
            let scn = self.class_idx_for_instance(scope).map(|ci| self.classes[ci].name.to_string()).unwrap_or_default();
            let has_acc = self.lookup_accessor(scope, name, true).is_some();
            let is_disp = self.object_is_display(scope);
            let own = self.object_has_own_slot(scope, name);
            eprintln!("RF_AUTO lookup scope={scope:?} {scn} name={name} narrow={narrow:?} acc={has_acc} disp={is_disp} own={own}");
        }
        if let Some(state) = self.xml_state(scope) {
            if state.legacy {
                if let Ok(Some(value)) = self.legacy_xml_get_property(scope, &state, name) {
                    return Ok(Some((value, true)));
                }
            }
        }
        if let Some(getter) = self.lookup_accessor(scope, name, true) {
            let v = self.call_value(abc, getter, Value::Object(scope), Vec::new(), offset)?;
            return Ok(Some((v, false)));
        }
        if self.object_is_display(scope) && !self.object_has_own_slot(scope, name) {
            match name {
                "mouseX" => {
                    return Ok(Some((
                        Value::Number(self.display_mouse_coord(scope, true)),
                        true,
                    )))
                }
                "mouseY" => {
                    return Ok(Some((
                        Value::Number(self.display_mouse_coord(scope, false)),
                        true,
                    )))
                }
                _ => {}
            }
            if let Ok(Some(v)) = self.display_get_prop(abc, scope, name, 0) {
                return Ok(Some((v, true)));
            }
        }
        Ok(self.heap.lookup(scope, name).map(|v| (v, true)))
    }

    /// Whether the class itself or an ancestor declares an instance trait
    /// with this local name — the static-type question the avmplus scope
    /// optimizer asks before resolving a name at a scope entry. Unknown
    /// classes answer `true` (never skip on missing information).
    fn static_class_has_trait(&self, class_obj: ObjId, name: &str) -> bool {
        let Some(&ci0) = self.class_idx_by_obj.get(&class_obj) else {
            return true;
        };
        let mut cur = Some(ci0);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = cur else { break };
            let class = &self.classes[ci];
            let Some(class_abc) = self.abcs.get(class.abc_id as usize) else {
                break;
            };
            if class
                .instance_traits
                .iter()
                .any(|tr| {
                    multiname_name(class_abc, tr.name).as_deref() == Some(name)
                        || multiname_property_name(class_abc, tr.name).as_deref() == Some(name)
                })
            {
                return true;
            }
            cur = class.super_idx;
        }
        false
    }

    /// Static traits declared on a class object scope itself (a static getter
    /// accessing a private static variable compiles to GetLex over the class
    /// object scope entry, not a property access).
    fn class_object_has_static_trait(&self, class_obj: ObjId, name: &str) -> bool {
        let Some(&ci0) = self.class_idx_by_obj.get(&class_obj) else {
            return false;
        };
        let mut cur = Some(ci0);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(ci) = cur else { break };
            let class = &self.classes[ci];
            let Some(class_abc) = self.abcs.get(class.abc_id as usize) else {
                break;
            };
            if class
                .class_traits
                .iter()
                .any(|tr| {
                    multiname_name(class_abc, tr.name).as_deref() == Some(name)
                        || multiname_property_name(class_abc, tr.name).as_deref() == Some(name)
                })
            {
                return true;
            }
            cur = class.super_idx;
        }
        false
    }

    fn lookup_scoped_vm(
        &mut self,
        abc: &abc::AbcFile,
        name: &str,
        offset: usize,
        skip_activation: bool,
    ) -> Result<Option<Value>, Avm2Error> {
        let scopes = self.scopes.clone();
        let (base, outer) = match self.scope_frames.last() {
            Some((b, o)) => (*b, Some(o.clone())),
            None => (0, None),
        };
        let start = base.min(scopes.len());
        for (i, &s) in scopes.iter().enumerate().skip(start).rev() {
            let narrow = self.scope_static.get(i).copied().flatten();
            if let Some((v, bind)) = self.lookup_scope_value_vm(s, narrow, abc, name, offset, skip_activation)? {
                return Ok(Some(if bind { self.bind_method_value(s, name, v) } else { v }));
            }
        }
        let outer = outer.filter(|o| !o.is_empty());
        if let Some(outer) = outer {
            for &s in outer.iter().rev() {
                if let Some((v, bind)) = self.lookup_scope_value_vm(s, None, abc, name, offset, skip_activation)? {
                    return Ok(Some(if bind { self.bind_method_value(s, name, v) } else { v }));
                }
            }
        } else {
            // Class methods resolve through the scope chain their class was
            // created in (avmplus: a method's outer scope is the class's
            // captured scope — tests `supercall_two_classobjects`,
            // `getouterscope_two_classobjects`). Use the frame's dispatch
            // class, but only for methods that some class actually owns
            // (nested script initializers borrow an outer `cur_class`).
            let top = self
                .frames
                .iter()
                .rev()
                .find(|f| f.builtin.is_none())
                .map(|f| (f.method, f.class));
            if let Some((m, fc)) = top {
                let is_class_method = self.method_owner_class(abc, m).is_some();
                if let Some(owner) = fc.filter(|_| is_class_method) {
                    if let Some(&ci) = self.class_idx_by_obj.get(&owner) {
                        let cs = self.classes[ci].class_scope.clone();
                        for &s in cs.iter().rev() {
                            if let Some((v, bind)) = self.lookup_scope_value_vm(s, None, abc, name, offset, skip_activation)? {
                                return Ok(Some(if bind { self.bind_method_value(s, name, v) } else { v }));
                            }
                        }
                    }
                }
            }
        }
        if let Some(&c) = self.cur_class.last() {
            if let Some((v, bind)) = self.lookup_scope_value_vm(c, None, abc, name, offset, skip_activation)? {
                return Ok(Some(if bind { self.bind_method_value(c, name, v) } else { v }));
            }
        }
        let domain_global = self.caller_domain_global().unwrap_or(self.script_global);
        if let Some(v) = self.heap.lookup(domain_global, name) {
            return Ok(Some(v));
        }
        if let Some(v) = self.heap.lookup(self.global_scope, name) {
            return Ok(Some(v));
        }
        for (i, &s) in scopes.iter().enumerate().take(start).rev() {
            let narrow = self.scope_static.get(i).copied().flatten();
            if let Some((v, bind)) = self.lookup_scope_value_vm(s, narrow, abc, name, offset, skip_activation)? {
                return Ok(Some(if bind { self.bind_method_value(s, name, v) } else { v }));
            }
        }
        if let Some((_, local)) = name.rsplit_once("::") {
            return self.lookup_scoped_vm(abc, local, offset, skip_activation);
        }
        Ok(None)
    }

    /// Resolve a name through the per-execution scope chain (innermost
    /// first), falling back to the global scope.
    fn lookup_scoped(&mut self, name: &str) -> Option<Value> {
        let scopes = self.scopes.clone();
        let (base, outer) = match self.scope_frames.last() {
            Some((b, o)) => (*b, Some(o.clone())),
            None => (0, None),
        };
        let start = base.min(scopes.len());
        for &s in scopes[start..].iter().rev() {
            if let Some(v) = self.lookup_scope_value(s, name) {
                return Some(self.bind_method_value(s, name, v));
            }
        }
        if let Some(outer) = outer {
            for &s in outer.iter().rev() {
                if let Some(v) = self.lookup_scope_value(s, name) {
                    return Some(self.bind_method_value(s, name, v));
                }
            }
        }
        if let Some(&c) = self.cur_class.last() {
            if let Some(v) = self.lookup_scope_value(c, name) {
                return Some(self.bind_method_value(c, name, v));
            }
        }
        let domain_global = self.caller_domain_global().unwrap_or(self.script_global);
        if let Some(v) = self.heap.lookup(domain_global, name) {
            return Some(v);
        }
        if let Some(v) = self.heap.lookup(self.global_scope, name) {
            return Some(v);
        }
        // Scopes belonging to still-active caller activations are not part of
        // this method's scope chain in AVM2; they are consulted only as a
        // last resort so they never shadow globals or captured scopes.
        for &s in scopes[..start].iter().rev() {
            if let Some(v) = self.lookup_scope_value(s, name) {
                return Some(self.bind_method_value(s, name, v));
            }
        }
        // Package-qualified playerglobal imports (for example
        // `flash.utils::getDefinitionByName`) are bound under their local
        // name on the global object. Try that alias only after the normal
        // scoped and qualified lookups have failed, so explicit user
        // namespaces retain precedence.
        if let Some((_, local)) = name.rsplit_once("::") {
            // Repeat the complete scope search with the local name only after
            // every qualified-name scope lookup has failed.
            return self.lookup_scoped(local);
        }
        None
    }

    /// Whether a scope object exposes `name`, including native display
    /// properties which are implemented by `display_get_prop` rather than
    /// stored in `ScriptObject.props`.
    fn scope_has_property(&mut self, scope: ObjId, abc: &abc::AbcFile, name: &str) -> bool {
        if self.heap.lookup(scope, name).is_some() {
            return true;
        }
        if self.lookup_accessor(scope, name, true).is_some()
            || self.lookup_accessor(scope, name, false).is_some()
        {
            return true;
        }
        if let Some(state) = self.xml_state(scope) {
            if state.legacy
                && self
                    .legacy_xml_get_property(scope, &state, name)
                    .ok()
                    .flatten()
                    .is_some()
            {
                return true;
            }
        }
        if self.object_is_display(scope) {
            return matches!(self.display_get_prop(abc, scope, name, 0), Ok(Some(_)));
        }
        false
    }

    /// Find the scope object that owns `name` (innermost first, then the
    /// global object). `findproperty`/`findpropstrict` push this object,
    /// not the property value.
    fn find_scope_object(&mut self, abc: &abc::AbcFile, name: &str) -> Option<ObjId> {
        let (base, outer) = match self.scope_frames.last() {
            Some((b, o)) => (*b, Some(o.clone())),
            None => (0, None),
        };
        let start = base.min(self.scopes.len());
        // Clone the small scope vectors before native property lookup, which
        // may allocate a Graphics/Transform facade and mutate the heap.
        let current: Vec<ObjId> = self.scopes[start..].iter().rev().copied().collect();
        let previous: Vec<ObjId> = self.scopes[..start].iter().rev().copied().collect();
        for s in current {
            if self.scope_has_property(s, abc, name) {
                return Some(s);
            }
        }
        if let Some(outer) = outer {
            for s in outer.into_iter().rev() {
                if self.scope_has_property(s, abc, name) {
                    return Some(s);
                }
            }
        }
        if let Some(&c) = self.cur_class.last() {
            if self.scope_has_property(c, abc, name) {
                return Some(c);
            }
        }
        let domain_global = self.caller_domain_global().unwrap_or(self.script_global);
        if self.scope_has_property(domain_global, abc, name) {
            return Some(domain_global);
        }
        if self.scope_has_property(self.global_scope, abc, name) {
            return Some(self.global_scope);
        }
        // Caller-activation scopes (not part of this method's AVM2 scope
        // chain) are only consulted as a last resort.
        for s in previous {
            if self.scope_has_property(s, abc, name) {
                return Some(s);
            }
        }
        if let Some((_, local)) = name.rsplit_once("::") {
            // A qualified playerglobal call must not be captured by a
            // same-named static method on the current class (Flex's
            // DescribeTypeCache.describeType is the classic case).  Prefer a
            // global native/class entity before the general local-name retry.
            let domain_global = self.caller_domain_global().unwrap_or(self.script_global);
            for scope in [domain_global, self.global_scope] {
                if let Some(Value::Object(function_id)) = self.heap.lookup(scope, local) {
                    let global_entity = self
                        .heap
                        .get(function_id)
                        .map(|o| o.builtin.is_some() || o.native.is_some())
                        .unwrap_or(false)
                        || self.class_idx_by_obj.contains_key(&function_id);
                    if global_entity {
                        return Some(scope);
                    }
                }
            }
            // As with value lookup, preserve qualified-name precedence across
            // the whole scope chain before retrying with the local name.
            return self.find_scope_object(abc, local);
        }
        None
    }

    /// Install a single trait onto `target`: Slot/Const become named slots
    /// with defaults, Method/Getter/Setter/Function become callable method
    /// entries, and Class traits recursively create the referenced class and
    /// bind it by name. `owner` is the defining class object for method
    /// entries (None for global/script traits).
    fn install_trait(
        &mut self,
        abc: &abc::AbcFile,
        target: ObjId,
        tr: &abc::Trait,
        owner: Option<ObjId>,
        slot_base: u32,
    ) -> Result<(), Avm2Error> {
        // Trait names are multiname indices (not string indices).
        let name = multiname_property_name(abc, tr.name)
            .filter(|n| !n.is_empty())
            .ok_or(Avm2Error::InvalidIndex { what: "trait name", index: tr.name, offset: 0 })?;
        match tr.kind {
            abc::TraitKind::Slot { value, slot_id, type_name }
            | abc::TraitKind::Const { value, slot_id, type_name } => {
                // Untyped slots without a default stay undefined; typed slots
                // get the declared type's default (int -> 0, Boolean ->
                // false, ...), matching Flash activation/class slots.
                let v = match value {
                    Some(dv) => self.default_to_value_vm(abc, Some(dv)),
                    None => default_slot_value(abc, type_name),
                };
                let sid = if slot_id == 0 { 0 } else { slot_id.saturating_add(slot_base) };
                self.heap.place_slot(target, sid, &name, v);
                let eff_sid = if sid != 0 {
                    sid as usize
                } else {
                    self.heap.get(target).map(|o| o.slot_names.len()).unwrap_or(0)
                };
                if eff_sid != 0 && type_name != 0 {
                    if let Some(tname) = multiname_name(abc, type_name) {
                        if !tname.is_empty() && tname != "*" {
                            self.slot_types.insert((target, eff_sid), tname);
                        }
                    }
                }
            }
            abc::TraitKind::Method { method, .. }
            | abc::TraitKind::Getter { method, .. }
            | abc::TraitKind::Setter { method, .. }
            | abc::TraitKind::Function { function: method, .. } => {
                let entry = ScriptObject {
                    script_method: Some(MethodRef { method, class: owner, abc_id: self.abc_id_for(abc) }),
                    ..Default::default()
                };
                let id = self.heap.allocate(entry);
                let len = method_required_params(abc, method);
                self.ensure_function_object(id, len);
                let val = Value::Object(id);
                match tr.kind {
                    abc::TraitKind::Getter { .. } => {
                        if let Some(o) = self.heap.get_mut(target) {
                            if let Some(p) = o.getters.iter_mut().find(|(k, _)| &**k == name.as_str()) {
                                p.1 = val;
                            } else {
                                o.getters.push((Rc::from(name.as_str()), val));
                            }
                        }
                    }
                    abc::TraitKind::Setter { .. } => {
                        if let Some(o) = self.heap.get_mut(target) {
                            if let Some(p) = o.setters.iter_mut().find(|(k, _)| &**k == name.as_str()) {
                                p.1 = val;
                            } else {
                                o.setters.push((Rc::from(name.as_str()), val));
                            }
                        }
                    }
                    _ => {
                        if let Some(o) = self.heap.get_mut(target) {
                            if !o.trait_names.iter().any(|n| &**n == name.as_str()) {
                                o.trait_names.push(Rc::from(name.as_str()));
                            }
                        }
                        self.heap.set_prop(target, Rc::from(name.as_str()), val)
                    }
                }
            }
            abc::TraitKind::Class { class, slot_id } => {
                let class_obj = self.create_class(abc, class, None)?;
                let sid = if slot_id == 0 { 0 } else { slot_id.saturating_add(slot_base) };
                self.heap.place_slot(target, sid, &name, Value::Object(class_obj));
                if let Some(o) = self.heap.get_mut(target) {
                    if !o.trait_names.iter().any(|n| &**n == name.as_str()) {
                        o.trait_names.push(Rc::from(name.as_str()));
                    }
                }
                self.heap.set_prop(target, Rc::from(name.as_str()), Value::Object(class_obj));
            }
        }
        Ok(())
    }

    /// Create (once per run epoch) the runtime class for
    /// `abc.instances[idx]` / `abc.classes[idx]`. `super_obj` optionally
    /// names the superclass object explicitly (NewClass pops it from the
    /// stack); otherwise a class registered under the instance's super name
    /// is used, failing that the class is left unlinked (forward references
    /// are repaired by [`link_supers`]). Class initializers are NOT run
    /// here — see [`init_class`].
    fn create_class(
        &mut self,
        abc: &abc::AbcFile,
        idx: u32,
        super_obj: Option<ObjId>,
    ) -> Result<ObjId, Avm2Error> {
        // Key per defining ABC (its `abcs` index) rather than a global epoch:
        // every DoABC is loaded before any eager script runs, so several ABCs
        // with class index 0 coexist while the document class is instantiated.
        let abc_epoch = self.abc_id_for(abc);
        let key = (abc_epoch, idx);
        if let Some(&ci) = self.created.get(&key) {
            // avmplus's `newclass` builds a distinct class object on every
            // execution (tests `newclass_twice`, `supercall_two_classobjects`,
            // `getouterscope_two_classobjects`): only the NewClass opcode
            // passes a superclass object, and `initialized` marks that the
            // class has already been executed once. Pre-create and
            // instantiate paths (super_obj = None) keep reusing the original.
            if super_obj.is_none() || !self.classes[ci].initialized {
                return Ok(self.classes[ci].class_obj);
            }
            // Re-executed NewClass: fall through and build a fresh class.
        }
        let inst = abc.instances.get(idx as usize).ok_or(Avm2Error::InvalidIndex {
            what: "instance",
            index: idx,
            offset: 0,
        })?;
        let cls = abc.classes.get(idx as usize).ok_or(Avm2Error::InvalidIndex {
            what: "class",
            index: idx,
            offset: 0,
        })?;
        // `instance.name` and `super_name` are multiname indices, not
        // string indices. Trait keys use the local name.
        let name: Rc<str> = Rc::from(
            multiname_name(abc, inst.name).filter(|n| !n.is_empty()).ok_or(
                Avm2Error::InvalidIndex { what: "class name", index: inst.name, offset: 0 },
            )?,
        );
        // Flash surfaces broken method-body linkage (out-of-range or
        // duplicate registrations) as VerifyErrors when the owning class is
        // defined; the class then stays undefined, so later references fail
        // with ReferenceError #1065 "Variable X is not defined".
        if !abc.body_issues.is_empty() {
            // method index -> display name like "Test/hello()"
            let mut disp: Vec<(u32, String)> = Vec::new();
            disp.push((inst.init_method, format!("{name}()")));
            disp.push((cls.init_method, format!("{name}$cinit()")));
            for tr in inst.traits.iter().chain(cls.traits.iter()) {
                let m = match tr.kind {
                    abc::TraitKind::Method { method, .. }
                    | abc::TraitKind::Function { function: method, .. }
                    | abc::TraitKind::Getter { method, .. }
                    | abc::TraitKind::Setter { method, .. } => method,
                    _ => continue,
                };
                let tn = multiname_name(abc, tr.name).unwrap_or_default();
                disp.push((m, format!("{name}/{tn}()")));
            }
            for issue in &abc.body_issues {
                let shown = disp
                    .iter()
                    .find(|(m, _)| *m == issue.method)
                    .map(|(_, d)| d.clone())
                    .unwrap_or_else(|| format!("{name}/MethodInfo-{}()", issue.method));
                let (code, message) = if issue.kind == 0 {
                    (
                        1027,
                        format!(
                            "Error #1027: Method_info {} exceeds method_count={}.",
                            issue.method, issue.count
                        ),
                    )
                } else {
                    (
                        1121,
                        format!("Error #1121: Method {shown} has a duplicate method body."),
                    )
                };
                let err = self.new_error_obj("VerifyError", &message, code);
                return Err(Avm2Error::Threw { value: err, offset: 0 });
            }
        }
        let super_name: Rc<str> = Rc::from(multiname_name(abc, inst.super_name).unwrap_or_default());

        // Superclass resolution: explicit known object > name registry
        // (may be a forward reference, repaired by link_supers) > none. An
        // unknown super object (e.g. a scope object pushed by the compiler)
        // leaves the class unlinked rather than erroring.
        let mut super_idx: Option<usize> = None;
        if let Some(so) = super_obj {
            if let Some(&si) = self.class_idx_by_obj.get(&so) {
                super_idx = Some(si);
            }
        } else if !super_name.is_empty() {
            if let Some(&si) = self.class_by_name.get(&super_name) {
                super_idx = Some(si);
            }
        }

        let proto_obj = self.heap.allocate(ScriptObject::default());
        let class_obj = self.heap.allocate(ScriptObject::default());

        // Inherited slot offsets: own Slot/Const traits stack on the
        // superclass's slot range.
        let own_slots = inst
            .traits
            .iter()
            .filter(|t| matches!(t.kind, abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. }))
            .count() as u32;
        let slot_base = match super_idx {
            Some(si) => self.slot_base_of(si, 0).unwrap_or(0) + self.classes[si].slot_count,
            None => 0,
        };
        if let Some(si) = super_idx {
            let (sp, sc) = {
                let src = &self.classes[si];
                (src.proto_obj, src.class_obj)
            };
            if let Some(p) = self.heap.get_mut(proto_obj) {
                p.prototype = Some(sp);
            }
            if let Some(c) = self.heap.get_mut(class_obj) {
                c.prototype = Some(sc);
            }
        }

        let instance_traits = inst.traits.clone();
        let class_traits = cls.traits.clone();
        let ci = self.classes.len();
        let class_abc_id = self.abc_id_for(abc);
        self.classes.push(RuntimeClass {
            name: Rc::clone(&name),
            super_name,
            abc_id: class_abc_id,
            class_obj,
            proto_obj,
            ctor: inst.init_method,
            cinit: cls.init_method,
            instance_traits: instance_traits.clone(),
            class_traits,
            super_idx,
            slot_base,
            slot_count: own_slots,
            initialized: false,
            linked: true,
            interfaces: inst
                .interfaces
                .iter()
                .filter_map(|&m| multiname_name(abc, m))
                .filter(|n| !n.is_empty())
                .map(|n| Rc::from(n.as_str()))
                .collect(),
            class_scope: Vec::new(),
            is_interface: inst.is_interface(),
            is_builtin: false,
        });
        self.created.entry(key).or_insert(ci);
        self.class_idx_by_obj.insert(class_obj, ci);
        self.class_idx_by_proto.insert(proto_obj, ci);
        self.class_by_name.insert(Rc::clone(&name), ci);
        self.register_domain_class(class_abc_id, ci);
        self.heap.set_prop(class_obj, Rc::from("prototype"), Value::Object(proto_obj));
        self.heap.set_prop(proto_obj, Rc::from("constructor"), Value::Object(class_obj));

        // Instance traits go on the prototype (slot defaults + callable
        // method entries); static traits go on the class object.
        for tr in instance_traits.iter() {
            self.install_trait(abc, proto_obj, tr, Some(class_obj), 0)?;
        }
        let static_traits = self.classes[ci].class_traits.clone();
        for tr in static_traits.iter() {
            self.install_trait(abc, class_obj, tr, Some(class_obj), 0)?;
        }
        Ok(class_obj)
    }

    /// Run a class's initializer once (this = class object). Idempotent:
    /// the `initialized` flag is set before the call so recursive references
    /// and repeated `NewClass` do not re-run it.
    fn init_class(&mut self, abc: &abc::AbcFile, ci: usize) -> Result<(), Avm2Error> {
        if self.classes[ci].initialized {
            return Ok(());
        }
        // Mark before any check so `initialized` means "NewClass executed
        // this class once" (the fresh-class discriminator in `create_class`),
        // and so recursive references and repeated `NewClass` never re-run it.
        self.classes[ci].initialized = true;
        let cinit = self.classes[ci].cinit;
        let class_obj = self.classes[ci].class_obj;
        let class_abc = self
            .abcs
            .get(self.classes[ci].abc_id as usize)
            .cloned()
            .unwrap_or_else(|| Rc::new(abc.clone()));
        let has_body = class_abc.method_bodies.iter().any(|b| b.method == cinit);
        if !has_body {
            return Ok(());
        }
        self.cur_class.push(class_obj);
        let r = self.call_method(&class_abc, cinit, Value::Object(class_obj), Vec::new());
        self.cur_class.pop();
        r?;
        Ok(())
    }

    /// Link classes whose superclass was registered after them (forward
    /// references) and recompute slot offsets once links are complete.
    fn link_supers(&mut self) -> Result<(), Avm2Error> {
        for ci in 0..self.classes.len() {
            if self.classes[ci].super_idx.is_some() {
                continue;
            }
            let super_name = Rc::clone(&self.classes[ci].super_name);
            if super_name.is_empty() {
                continue;
            }
            if let Some(&si) = self.class_by_name.get(&super_name) {
                if si != ci && !self.super_chain_contains(si, ci) {
                    self.link_class(ci, si);
                }
            }
        }
        for ci in 0..self.classes.len() {
            if self.classes[ci].super_idx.is_some() {
                let base = self.slot_base_of(ci, 0)?;
                self.classes[ci].slot_base = base;
            }
        }
        Ok(())
    }

    /// True when following `start`'s superclass chain reaches `target`
    /// (used to refuse links that would form a prototype/super cycle).
    fn super_chain_contains(&self, start: usize, target: usize) -> bool {
        let mut cur = Some(start);
        for _ in 0..512 {
            let Some(c) = cur else { return false };
            if c == target {
                return true;
            }
            cur = self.classes.get(c).and_then(|cl| cl.super_idx);
        }
        false
    }

    /// Point `ci`'s prototype/class objects at `si`'s and record the link.
    fn link_class(&mut self, ci: usize, si: usize) {
        let (sp, sc) = {
            let src = &self.classes[si];
            (src.proto_obj, src.class_obj)
        };
        let (cp, cc) = {
            let dst = &self.classes[ci];
            (dst.proto_obj, dst.class_obj)
        };
        if let Some(p) = self.heap.get_mut(cp) {
            p.prototype = Some(sp);
        }
        if let Some(c) = self.heap.get_mut(cc) {
            c.prototype = Some(sc);
        }
        self.classes[ci].super_idx = Some(si);
    }

    /// Absolute slot offset of class `ci`, walking the (bounded) super chain.
    fn slot_base_of(&self, ci: usize, depth: u32) -> Result<u32, Avm2Error> {
        if depth > 512 {
            return Err(Avm2Error::InvalidIndex { what: "super chain", index: ci as u32, offset: 0 });
        }
        match self.classes[ci].super_idx {
            Some(si) => Ok(self.slot_base_of(si, depth + 1)? + self.classes[si].slot_count),
            None => Ok(0),
        }
    }

    /// Approximate `istype`/`astype` check: an object matches when any class
    /// in its prototype chain carries the local type name; primitives match
    /// only the generic numeric/string/boolean names.
    fn type_matches(&self, v: &Value, name: &str) -> bool {
        if name.starts_with("Vector.<") || name.starts_with("__AS3__.vec::Vector.<") {
            if let Some(elem) = self.vector_elem_from_type_name(name) {
                return self.value_matches_vector_type(v, &elem);
            }
        }
        match v {
            Value::Object(id) => {
                // avmplus prototype objects behave like plain Object
                // instances for `is`/`as` (except Function.prototype, whose
                // class is Function); they do not match their own class.
                let is_function_proto = self
                    .class_by_name
                    .get("Function")
                    .map(|&ci| {
                        self.classes[ci].proto_obj == *id
                            || matches!(
                                self.heap.lookup(self.classes[ci].class_obj, "prototype"),
                                Some(Value::Object(p)) if p == *id
                            )
                    })
                    .unwrap_or(false);
                if is_function_proto {
                    return name == "Object" || name == "Function";
                }
                if let Some(&ci) = self.class_idx_by_proto.get(id) {
                    return name == "Object"
                        || (name == "Function" && &*self.classes[ci].name == "Function");
                }
                if let Some(&target_ci) = self.class_by_name.get(name) {
                    return self.value_matches_class_obj(v, target_ci);
                }
                let mut cur = Some(*id);
                for _ in 0..64 {
                    let o = match cur {
                        Some(o) => o,
                        None => return false,
                    };
                    if let Some(&ci) = self.class_idx_by_proto.get(&o) {
                        if &*self.classes[ci].name == name {
                            return true;
                        }
                    }
                    cur = self.heap.get(o).and_then(|obj| obj.prototype);
                }
                false
            }
            Value::Number(n) => match name {
                "Object" | "Number" | "number" | "double" | "float" => true,
                "int" => {
                    n.is_finite()
                        && n.fract() == 0.0
                        && *n >= i32::MIN as f64
                        && *n <= i32::MAX as f64
                }
                "uint" => {
                    n.is_finite()
                        && n.fract() == 0.0
                        && *n >= 0.0
                        && *n <= u32::MAX as f64
                }
                _ => false,
            },
            Value::String(_) => matches!(name, "Object" | "String" | "string"),
            Value::Bool(_) => matches!(name, "Object" | "Boolean" | "boolean" | "bool"),
            _ => false,
        }
    }

    /// `instanceof` check: like [`Self::type_matches`] but prototype
    /// objects are instances of the class of their prototype-chain parent
    /// (their superclass), not of their own class.
    fn instanceof_matches(&self, v: &Value, name: &str) -> bool {
        // `instanceof` follows only the ES3 prototype chain: primitive
        // Number values inherit from Number.prototype (never int/uint, whose
        // class prototypes are distinct wrappers), and String/Boolean primitives
        // inherit from their wrapper prototypes.
        match v {
            Value::Number(_) => return matches!(name, "Number" | "Object"),
            Value::String(_) => return matches!(name, "String" | "Object"),
            Value::Bool(_) => return matches!(name, "Boolean" | "Object"),
            _ => {}
        }
        if let Value::Object(id) = v {
            if self.class_idx_by_proto.contains_key(id) {
                let mut cur = self.heap.get(*id).and_then(|o| o.prototype);
                for _ in 0..64 {
                    let Some(p) = cur else { break };
                    if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                        if let Some(&target_ci) = self.class_by_name.get(name) {
                            return self.class_is_or_implements(ci, target_ci, 0);
                        }
                        break;
                    }
                    cur = self.heap.get(p).and_then(|o| o.prototype);
                }
                return false;
            }
        }
        self.type_matches(v, name)
    }

    /// Ordered enumerable `(name, value)` pairs for `id`: own named slots
    /// (empty names and unset `Undefined` slots skipped) then own dynamic
    /// props. Class/ECMAScript prototype methods are non-enumerable, so the
    /// prototype chain is not walked here. Arrays report their numeric
    /// indices first (ascending) followed by any own non-index dynamic props.
    fn enumerants(&self, id: ObjId) -> Vec<(Rc<str>, Value)> {
        let mut out: Vec<(Rc<str>, Value)> = Vec::new();
        let Some(obj) = self.heap.get(id) else { return out };
        if let Some(vec) = obj.vector.as_ref() {
            for (i, v) in vec.items.iter().enumerate() {
                out.push((Rc::from(i.to_string()), v.clone()));
            }
            for (name, v) in &obj.props {
                if name.is_empty() || array_index_from_key(name).is_some() {
                    continue;
                }
                out.push((Rc::clone(name), v.clone()));
            }
            return out;
        }
        if obj.is_array {
            let mut elems: Vec<(usize, Rc<str>, Value)> = obj
                .props
                .iter()
                .filter_map(|(k, v)| {
                    let idx = array_index_from_key(k)?;
                    Some((idx, Rc::clone(k), v.clone()))
                })
                .collect();
            elems.sort_by_key(|(i, _, _)| *i);
            out.extend(elems.into_iter().map(|(_, k, v)| (k, v)));
            for (name, v) in &obj.props {
                if name.is_empty()
                    || &**name == "length"
                    || array_index_from_key(name).is_some()
                    || (obj.is_arguments && &**name == "callee")
                {
                    continue;
                }
                out.push((Rc::clone(name), v.clone()));
            }
        } else {
            // Class traits (slots/methods) are never enumerable in AVM2; only
            // own dynamic properties appear in `for..in` / `propertyIsEnumerable`.
            for (name, v) in &obj.props {
                if obj.non_enumerable.iter().any(|k| k == name)
                    || obj.trait_names.iter().any(|k| k == name)
                {
                    continue;
                }
                out.push((Rc::clone(name), v.clone()));
            }
        }
        out
    }

    /// for..in key value for a dynamic property name: avmplus yields a
    /// Number key for names that fit its u28 integer-atom range
    /// `[0, 2^28)`, and a String key otherwise (negatives, non-integers,
    /// larger values, booleans).
    fn enum_key_for_name(name: &str) -> Value {
        if let Ok(n) = name.parse::<i64>() {
            if (0..(1i64 << 28)).contains(&n) {
                return Value::Number(n as f64);
            }
        }
        Value::String(Rc::from(name))
    }

    /// Snapshot the enumerable keys/values for `for..in` / `for each..in`.
    /// Dictionary string properties and object-space keys are both included
    /// (object keys keep their runtime object identity); array numeric keys
    /// use Number values as `NextName` yields them; ordinary objects use
    /// string names.
    fn build_enum_snapshot(&mut self, id: ObjId) -> Vec<(Value, Value)> {
        if let Some(state) = self.xml_state(id) {
            return match state.value {
                avm2_e4x::XmlValue::Node(_) => {
                    vec![(Value::String(Rc::from("0")), Value::Object(id))]
                }
                avm2_e4x::XmlValue::List(list) => {
                    let mut result: Vec<(Value, Value)> = list
                        .0
                        .iter()
                        .enumerate()
                        .map(|(index, node)| {
                            (
                                Value::String(Rc::from(index.to_string())),
                                self.xml_node_wrapper(node.clone(), state.settings.clone()),
                            )
                        })
                        .collect();
                    let mut current = Some(id);
                    for _ in 0..MAX_PROTO_DEPTH {
                        let Some(cur) = current else {
                            break;
                        };
                        let Some(obj) = self.heap.get(cur) else {
                            break;
                        };
                        for (name, value) in &obj.props {
                            if name.is_empty()
                                || &**name == "constructor"
                                || &**name == "prototype"
                                || obj.non_enumerable.iter().any(|key| key == name)
                                || obj.trait_names.iter().any(|key| key == name)
                                || result.iter().any(|(key, _)| {
                                    matches!(key, Value::String(existing) if &**existing == &**name)
                                })
                            {
                                continue;
                            }
                            result.push((
                                Value::String(Rc::clone(name)),
                                value.clone(),
                            ));
                        }
                        current = obj.prototype;
                    }
                    return result;
                }
                _ => Vec::new(),
            };
        }
        let mut out = Vec::new();
        let Some(obj) = self.heap.get(id) else { return out };
        if let Some((uri, local)) = obj.qname.as_ref() {
            // avmplus: `for..in` yields uri first, `for each..in` yields
            // localName first (see Ruffle QNameObject enumeration).
            return vec![
                (
                    Value::String(Rc::from("uri")),
                    Value::String(Rc::clone(local)),
                ),
                (
                    Value::String(Rc::from("localName")),
                    Value::String(uri.clone().unwrap_or_else(|| Rc::from(""))),
                ),
            ];
        }
        if let Some(uri) = obj.namespace_uri.as_ref() {
            let prefix = obj
                .namespace_prefix
                .clone()
                .map(Value::String)
                .unwrap_or(Value::Undefined);
            return vec![
                (
                    Value::String(Rc::from("uri")),
                    Value::String(Rc::clone(uri)),
                ),
                (Value::String(Rc::from("prefix")), prefix),
            ];
        }
        if obj.is_dictionary {
            for (name, v) in &obj.props {
                if name.is_empty() {
                    continue;
                }
                let k = Self::enum_key_for_name(name);
                out.push((k, v.clone()));
            }
            for (key, v) in &obj.dict_objects {
                out.push((Value::Object(*key), v.clone()));
            }
            return out;
        }
        if let Some(vec) = obj.vector.as_ref() {
            for (i, v) in vec.items.iter().enumerate() {
                out.push((Value::String(Rc::from(i.to_string())), v.clone()));
            }
            for (name, v) in &obj.props {
                if name.is_empty() || array_index_from_key(name).is_some() {
                    continue;
                }
                out.push((Value::String(Rc::clone(name)), v.clone()));
            }
            return out;
        }
        if obj.is_array {
            let mut elems: Vec<(usize, Value)> = obj
                .props
                .iter()
                .filter_map(|(k, v)| array_index_from_key(k).map(|i| (i, v.clone())))
                .collect();
            elems.sort_by_key(|(i, _)| *i);
            for (i, v) in elems {
                out.push((Value::Number(i as f64), v));
            }
            for (name, v) in &obj.props {
                if name.is_empty()
                    || &**name == "length"
                    || array_index_from_key(name).is_some()
                    || (obj.is_arguments && &**name == "callee")
                {
                    continue;
                }
                out.push((Value::String(Rc::clone(name)), v.clone()));
            }
            return out;
        }
        // Class traits (slots/methods) are non-enumerable in AVM2, but
        // dynamic properties on the prototype chain are enumerable.  Walk
        // from the instance outward and suppress duplicate names.  A name
        // that is a non-enumerable trait anywhere on the prototype chain
        // stays hidden even when an internal `set_prop` shadowed it on
        // the instance itself (e.g. `loaderInfo`).
        let mut trait_non_enum: std::collections::HashSet<String> =
            std::collections::HashSet::new();
        let mut chain = Vec::new();
        let mut current = Some(id);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(cur) = current else { break };
            let Some(obj) = self.heap.get(cur) else { break };
            chain.push(cur);
            for k in &obj.non_enumerable {
                trait_non_enum.insert(k.to_string());
            }
            current = obj.prototype;
        }
        let mut seen = std::collections::HashSet::new();
        for cur in chain {
            let Some(obj) = self.heap.get(cur) else { break };
            for (name, v) in &obj.props {
                if name.is_empty()
                    || seen.contains(name.as_ref())
                    || (cur != id && &**name == "constructor")
                    || (self.class_idx_by_obj.contains_key(&cur)
                        && matches!(name.as_ref(), "prototype" | "constructor"))
                {
                    continue;
                }
                seen.insert(name.to_string());
                if trait_non_enum.contains(name.as_ref())
                    || obj.trait_names.iter().any(|k| k == name)
                {
                    continue;
                }
                let k = Self::enum_key_for_name(name);
                out.push((k, v.clone()));
            }
        }
        out
    }

    fn enum_entry_at(&mut self, id: ObjId, cur: usize) -> Option<(Value, Value)> {
        if cur == 0 {
            return None;
        }
        if let Some(obj) = self.heap.get(id) {
            if let Some(snap) = obj.enum_snapshot.as_ref() {
                return snap.get(cur - 1).cloned();
            }
        }
        self.build_enum_snapshot(id).get(cur - 1).cloned()
    }

    /// The 1-based index of the enumerant following `cur`, or `0` when the
    /// enumeration is exhausted. A non-object receiver yields `0`.
    fn next_enumerant(&mut self, object: &Value, cur: u32) -> u32 {
        let id = match object {
            Value::Object(id) => *id,
            _ => return 0,
        };
        let need_snapshot = cur == 0
            || self
                .heap
                .get(id)
                .map(|o| o.enum_snapshot.is_none())
                .unwrap_or(true);
        if need_snapshot {
            let snap = self.build_enum_snapshot(id);
            if let Some(o) = self.heap.get_mut(id) {
                o.enum_snapshot = Some(snap);
            }
        }
        let n = self
            .heap
            .get(id)
            .and_then(|o| o.enum_snapshot.as_ref().map(|s| s.len()))
            .unwrap_or(0) as u32;
        if cur < n {
            cur + 1
        } else {
            if let Some(o) = self.heap.get_mut(id) {
                o.enum_snapshot = None;
            }
            0
        }
    }

    /// Lay out per-instance named slots for every Slot/Const instance trait
    /// along the superclass chain (super first), so absolute slot offsets
    /// match the class hierarchy.
    fn layout_instance_slots(&mut self, abc: &abc::AbcFile, ci: usize, inst: ObjId) {
        let mut chain = Vec::new();
        let mut cur = Some(ci);
        for _ in 0..512 {
            let Some(c) = cur else { break };
            chain.push(c);
            cur = self.classes[c].super_idx;
        }
        chain.reverse(); // superclass first
        for c in chain {
            let traits = self.classes[c].instance_traits.clone();
            // Trait multiname/default-value indices belong to the ABC that
            // defined class `c`, which may differ from the caller's ABC.
            let class_abc = self
                .abcs
                .get(self.classes[c].abc_id as usize)
                .cloned()
                .unwrap_or_else(|| Rc::new(abc.clone()));
            for tr in traits.iter() {
                if let abc::TraitKind::Slot { value, slot_id, type_name }
                | abc::TraitKind::Const { value, slot_id, type_name } = &tr.kind
                {
                    if let Some(name) = multiname_property_name(&class_abc, tr.name).filter(|n| !n.is_empty()) {
                        let v = match value {
                            Some(dv) => default_to_value(&class_abc, Some(*dv)),
                            None => default_slot_value(&class_abc, *type_name),
                        };
                        self.heap.place_slot(inst, *slot_id, &name, v);
                        if *type_name != 0 {
                            let assigned_sid = if *slot_id != 0 {
                                *slot_id
                            } else {
                                self.heap.get(inst).map(|o| o.slot_names.len()).unwrap_or(0) as u32
                            };
                            if let Some(tname) = multiname_name(&class_abc, *type_name) {
                                if !tname.is_empty() && tname != "*" {
                                    self.slot_types.insert((inst, assigned_sid as usize), tname);
                                }
                            }
                        }
                    }
                }
            }
        }
    }

    /// Create an instance of a class object and run its constructor with
    /// this = the new instance.
    /// Construct a value: a ClassObject creates and initializes an instance,
    /// while a plain Function object creates an ordinary object using its
    /// ES3 `prototype` (falling back to Object.prototype and latching it),
    /// then invokes the function with that object as `this`.
    fn construct_value(
        &mut self,
        abc: &abc::AbcFile,
        callee: Value,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        if let Value::Object(id) = &callee {
            if self.class_idx_by_obj.contains_key(id) {
                return self.construct_instance(abc, *id, args, offset);
            }
            // A bound script method is a method closure, not an ES3
            // constructor.  Constructing it must report #1064 instead of
            // invoking the method with a fresh object as `this`.
            let bound_method = self.heap.get(*id).and_then(|o| {
                if o.script_method.is_some() && o.closure_scopes.is_none() {
                    o.script_method.clone()
                } else {
                    None
                }
            });
            if let Some(method_ref) = bound_method {
                let method_name = self
                    .abcs
                    .get(method_ref.abc_id as usize)
                    .and_then(|a| {
                        let method = a.methods.get(method_ref.method as usize)?;
                        a.string(method.name)
                    })
                    .filter(|name| !name.is_empty())
                    .map(str::to_owned)
                    .unwrap_or_else(|| "anonymous".to_string());
                let err = self.new_error_obj(
                    "TypeError",
                    &format!("Error #1064: Cannot call method {method_name} as constructor."),
                    1064,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            let is_fn = self
                .heap
                .get(*id)
                .map(|o| o.is_function_obj)
                .unwrap_or(false);
            if is_fn {
                let proto = match self.heap.get(*id).and_then(|o| o.es3_prototype) {
                    Some(p) => p,
                    None => {
                        let p = self.class_proto_obj("Object").unwrap_or(*id);
                        if let Some(o) = self.heap.get_mut(*id) {
                            o.es3_prototype = Some(p);
                        }
                        p
                    }
                };
                let inst = self.heap.allocate(ScriptObject {
                    prototype: Some(proto),
                    ..Default::default()
                });
                let r = self.call_value(
                    abc,
                    callee.clone(),
                    Value::Object(inst),
                    args,
                    offset,
                )?;
                if let Value::Object(o) = r {
                    return Ok(Value::Object(o));
                }
                return Ok(Value::Object(inst));
            }
        }
        // `construct` on a non-Class/non-Function value is a non-constructor
        // error (#1007), not an ordinary missing-call error (#1006).
        let err = self.new_error_obj(
            "TypeError",
            "Error #1007: Instantiation attempted on a non-constructor.",
            1007,
        );
        Err(Avm2Error::Threw { value: err, offset })
    }

    /// Initialize an Array instance following Ruffle's AS3 Array constructor:
    /// a single Number argument is the length (validated as a uint), anything
    /// else is an element list. Length assignment goes through the prototype
    /// chain so Array subclasses can override `length`.
    fn init_array_instance(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if args.len() == 1 {
            if let Value::Number(n) = args[0] {
                if to_uint32(n) as f64 != n {
                    let msg = format!(
                        "Error #1005: Array index is not a positive integer ({}).",
                        fmt_number(n)
                    );
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("Error$/throwError()"),
                    });
                    let err = self.new_error_obj("RangeError", &msg, 1005);
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                self.set_property_vm(abc, id, "length", Value::Number(n), offset)?;
                return Ok(());
            }
            self.set_property_vm(abc, id, "length", Value::Number(1.0), offset)?;
            self.set_dynamic_prop(id, "0", args[0].clone());
            return Ok(());
        }
        self.set_property_vm(abc, id, "length", Value::Number(args.len() as f64), offset)?;
        for (i, a) in args.iter().enumerate() {
            self.set_dynamic_prop(id, &i.to_string(), a.clone());
        }
        Ok(())
    }

    fn construct_instance(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let init_args = args.clone();
        let result = self.construct_instance_impl(abc, class_id, args, offset, false)?;
        if let Value::Object(id) = &result {
            self.init_text_instance(abc, class_id, *id, &init_args, offset)?;
            return Ok(Value::Object(*id));
        }
        Ok(result)
    }

    /// Construct an object on behalf of the SWF player rather than ActionScript.
    /// The timeline can place display objects whose public constructors are
    /// abstract (for example, MorphShape) without making `new MorphShape()`
    /// legal.
    fn construct_timeline_instance(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        args: Vec<Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        // Timeline placement carries the source SWF's resource namespace.
        // Keep it even when domain lookup resolved a parent class object.
        // Use the same text initialization as ordinary construction: timeline
        // TextFields must have their default format and span state before the
        // document constructor accesses them.
        let init_args = args.clone();
        let result = self.construct_instance_impl_inner(abc, class_id, args, offset, true)?;
        if let Value::Object(id) = &result {
            self.init_text_instance(abc, class_id, *id, &init_args, offset)?;
        }
        Ok(result)
    }

}
