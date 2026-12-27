impl Avm2 {
    /// Create a child of the main application domain and return its public
    /// ApplicationDomain object. The object identity is the domain key used by
    /// LoaderInfo and by the native domain methods.
    fn new_child_application_domain(&mut self) -> ObjId {
        let parent = self.current_application_domain();
        let parent_global = parent
            .and_then(|p| self.application_domains.get(&p))
            .and_then(|state| state.global)
            .or(Some(self.global_scope));
        let proto = self.class_proto_obj("ApplicationDomain");
        let domain = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        let global = self.heap.allocate(ScriptObject {
            prototype: parent_global,
            ..Default::default()
        });
        self.application_domains.insert(
            domain,
            ApplicationDomainState {
                parent,
                global: Some(global),
                ..Default::default()
            },
        );
        domain
    }

    /// Select the domain for a Loader.load/loadBytes call. A LoaderContext
    /// with an explicit applicationDomain reuses that object; otherwise each
    /// load gets a fresh child domain of the current main domain.
    fn loader_request_domain(&mut self, args: &[Value]) -> ObjId {
        if let Some(Value::Object(context)) = args.get(1) {
            if let Some(Value::Object(domain)) = self.heap.lookup(*context, "applicationDomain") {
                let domain = self.application_domain_key(domain);
                if !self.application_domains.contains_key(&domain) {
                    let parent = self.current_application_domain();
                    let parent_global = parent
                        .and_then(|p| self.application_domains.get(&p))
                        .and_then(|state| state.global)
                        .or(Some(self.global_scope));
                    let global = self.heap.allocate(ScriptObject {
                        prototype: parent_global,
                        ..Default::default()
                    });
                    self.application_domains.insert(
                        domain,
                        ApplicationDomainState {
                            parent,
                            global: Some(global),
                            ..Default::default()
                        },
                    );
                }
                return domain;
            }
        }
        self.new_child_application_domain()
    }

    /// ApplicationDomain.currentDomain returns a fresh facade on each read.
    /// The facade keeps the underlying domain identity in a hidden property.
    fn application_domain_key(&self, id: ObjId) -> ObjId {
        match self.heap.lookup(id, "__application_domain") {
            Some(Value::Object(original)) => original,
            _ => id,
        }
    }

    fn current_domain_global(&self) -> Option<ObjId> {
        let domain = self.active_application_domain?;
        self.application_domains.get(&domain)?.global
    }

    fn domain_global_for(&self, domain: ObjId) -> Option<ObjId> {
        self.application_domains.get(&self.application_domain_key(domain))?.global
    }

    /// The domain of the ActionScript method calling a native function. This
    /// differs from the loader's active domain while a LoaderInfo event
    /// callback defined by the main SWF is running.
    fn caller_application_domain(&self) -> Option<ObjId> {
        self.frames
            .iter()
            .rev()
            .find(|frame| frame.builtin.is_none())
            .and_then(|frame| self.abc_domains.get(&frame.abc_id))
            .copied()
            .or(self.active_application_domain)
            .or_else(|| self.current_application_domain())
    }

    fn caller_domain_global(&self) -> Option<ObjId> {
        let domain = self.caller_application_domain()?;
        self.domain_global_for(domain)
    }

    pub fn enter_application_domain(&mut self, domain: ObjId) -> Option<ObjId> {
        self.active_application_domain.replace(domain)
    }

    pub fn leave_application_domain(&mut self, previous: Option<ObjId>) {
        self.active_application_domain = previous;
    }

    /// Exact-name visibility is deliberately different from
    /// `domain_definition_ci`: a qualified export must not be suppressed just
    /// because another package already exported the same local class name.
    fn domain_definition_exact(&self, domain: ObjId, name: &str) -> bool {
        let mut current = Some(domain);
        let mut visited = std::collections::HashSet::new();
        while let Some(d) = current {
            if !visited.insert(d) {
                break;
            }
            let Some(state) = self.application_domains.get(&d) else {
                break;
            };
            if state.definitions.contains_key(name) {
                return true;
            }
            current = state.parent;
        }
        false
    }

    /// Export a class into the domain that loaded its ABC. Both the local and
    /// namespace-qualified spellings are accepted by ActionScript definition
    /// lookup, while the class table itself remains ABC-specific.
    fn register_domain_class(&mut self, abc_id: u32, ci: usize) {
        let domain = self
            .abc_domains
            .get(&abc_id)
            .copied()
            .or(self.active_application_domain)
            .or_else(|| self.current_application_domain());
        let Some(domain) = domain else { return };
        let local = self.classes[ci].name.to_string();
        // `class_qualified_name` may select the first instance with the same
        // local name.  Use the exact instance registered for this runtime
        // class so two packages can export their own HTTPService-like names.
        let qualified = self
            .created
            .iter()
            .find_map(|(&(aid, idx), &rci)| {
                (aid == self.classes[ci].abc_id && rci == ci).then_some((aid, idx))
            })
            .and_then(|(aid, idx)| {
                let abc = self.abcs.get(aid as usize)?;
                let inst = abc.instances.get(idx as usize)?;
                multiname_to_qualified_name(abc, inst.name)
            })
            .unwrap_or_else(|| self.class_qualified_name(ci));
        let dotted = qualified.replace("::", ".");
        // Ruffle's Domain::export_class/export_definition deliberately do
        // nothing when the name is already visible in this domain or one of
        // its parents.  Local names retain the legacy fallback visibility;
        // qualified names use exact visibility so package-qualified aliases
        // are not lost to a same-local-name class.
        let mut names = Vec::new();
        if self.domain_definition_ci(domain, &local).is_none() {
            names.push(local.clone());
        }
        for name in [qualified, dotted] {
            if name == local {
                continue;
            }
            if !self.domain_definition_exact(domain, &name) && !names.contains(&name) {
                names.push(name);
            }
        }
        names.dedup();
        let class_obj = self.classes[ci].class_obj;
        let global = self.application_domains.get(&domain).and_then(|state| state.global);
        let state = self.application_domains.entry(domain).or_default();
        for name in names {
            state.definitions.insert(name.clone(), ci);
            if let Some(global) = global {
                self.heap.set_prop(
                    global,
                    Rc::from(name.as_str()),
                    Value::Object(class_obj),
                );
            }
        }
    }

    fn domain_script_value(&self, domain: ObjId, name: &str) -> Option<Value> {
        let local = if let Some(p) = name.rfind("::") {
            &name[p + 2..]
        } else if let Some(p) = name.rfind('.') {
            &name[p + 1..]
        } else {
            name
        };
        let dotted = name.replace("::", ".");
        let mut current = Some(domain);
        let mut visited = std::collections::HashSet::new();
        while let Some(d) = current {
            if !visited.insert(d) {
                break;
            }
            let Some(state) = self.application_domains.get(&d) else { break };
            if let Some(value) = state.values.get(name) {
                return Some(value.clone());
            }
            if local != name {
                if let Some(value) = state.values.get(local) {
                    return Some(value.clone());
                }
            }
            if dotted != name {
                if let Some(value) = state.values.get(&dotted) {
                    return Some(value.clone());
                }
            }
            current = state.parent;
        }
        None
    }

    fn domain_script_trait_blocked(
        &self,
        abc: &abc::AbcFile,
        abc_id: u32,
        tr: &abc::Trait,
    ) -> bool {
        let Some(name) = trait_export_name(abc, tr.name) else { return false };
        let Some(domain) = self
            .abc_domains
            .get(&abc_id)
            .copied()
            .or(self.active_application_domain)
            .or_else(|| self.current_application_domain())
        else {
            return false;
        };
        if let abc::TraitKind::Class { class, .. } = tr.kind {
            if let Some(ci) = self.domain_definition_ci(domain, &name) {
                let current = self.created.get(&(abc_id, class)).copied();
                if current == Some(ci) && self.classes[ci].abc_id == abc_id {
                    return false;
                }
            }
            return true;
        }
        self.domain_script_value(domain, &name).is_some()
    }

    /// Export a non-class script trait using the same parent-visibility rule
    /// as classes. The value is also installed on the domain's script global
    /// so FindPropStrict and callproperty resolve the exported function.
    fn register_domain_script_value(
        &mut self,
        abc: &abc::AbcFile,
        abc_id: u32,
        tr: &abc::Trait,
        value: Value,
    ) {
        let Some(export_name) = trait_export_name(abc, tr.name) else { return };
        let Some(local) = multiname_property_name(abc, tr.name) else { return };
        let domain = self
            .abc_domains
            .get(&abc_id)
            .copied()
            .or(self.active_application_domain)
            .or_else(|| self.current_application_domain());
        let Some(domain) = domain else { return };
        let dotted = export_name.replace("::", ".");
        let mut names = vec![local, export_name, dotted];
        names.retain(|name| {
            self.domain_definition_ci(domain, name).is_none()
                && self.domain_script_value(domain, name).is_none()
        });
        names.dedup();
        let global = self.application_domains.get(&domain).and_then(|state| state.global);
        let state = self.application_domains.entry(domain).or_default();
        for name in names {
            state.values.insert(name.clone(), value.clone());
            if let Some(global) = global {
                self.heap.set_prop(global, Rc::from(name.as_str()), value.clone());
            }
        }
    }

    /// Find a class in `domain`, then in its parents. Playerglobal builtins
    /// are shared by every domain; user classes from an unrelated ABC are
    /// deliberately not used as a fallback.
    fn domain_definition_ci(&self, domain: ObjId, name: &str) -> Option<usize> {
        let local = if let Some(p) = name.rfind("::") {
            &name[p + 2..]
        } else if let Some(p) = name.rfind('.') {
            &name[p + 1..]
        } else {
            name
        };
        let dotted = name.replace("::", ".");
        let mut current = Some(domain);
        let mut visited = std::collections::HashSet::new();
        while let Some(d) = current {
            if !visited.insert(d) {
                break;
            }
            if let Some(state) = self.application_domains.get(&d) {
                if let Some(&ci) = state.definitions.get(name) {
                    return Some(ci);
                }
                if local != name {
                    if let Some(&ci) = state.definitions.get(local) {
                        return Some(ci);
                    }
                }
                if dotted != name {
                    if let Some(&ci) = state.definitions.get(&dotted) {
                        return Some(ci);
                    }
                }
                current = state.parent;
            } else {
                break;
            }
        }
        for candidate in [name, local, dotted.as_str()] {
            if let Some(&ci) = self.class_by_name.get(candidate) {
                if self.classes.get(ci).map(|c| c.is_builtin).unwrap_or(false) {
                    return Some(ci);
                }
            }
        }
        None
    }

    fn lookup_definition_in_domain(
        &mut self,
        domain: Option<ObjId>,
        name: &str,
    ) -> Result<Option<ObjId>, Avm2Error> {
        if name.starts_with("Vector.<") || name.starts_with("__AS3__.vec::Vector.<") {
            if let Some(elem) = self.vector_elem_from_type_name(name) {
                let class_obj = self.ensure_vector_class(elem);
                return Ok(Some(class_obj));
            }
        }
        if let Some(elem) = Self::legacy_vector_alias_elem(name) {
            let class_obj = self.ensure_vector_class(elem);
            return Ok(Some(class_obj));
        }
        let found = domain
            .and_then(|d| self.domain_definition_ci(d, name))
            .map(|ci| self.classes[ci].class_obj);
        if let Some(class_obj) = found {
            self.ensure_script_for_value(&Value::Object(class_obj))?;
            return Ok(Some(class_obj));
        }

        // Top-level functions/constants live on the global objects. Do not
        // return a class object left behind by another loaded ABC here.
        let domain_global = domain
            .and_then(|d| self.application_domains.get(&d))
            .and_then(|state| state.global)
            .unwrap_or(self.script_global);
        for scope in [self.global_scope, domain_global] {
            if let Some(Value::Object(id)) = self.heap.lookup(scope, name) {
                if !self.class_idx_by_obj.contains_key(&id) {
                    return Ok(Some(id));
                }
            }
        }
        let local = if let Some(p) = name.rfind("::") {
            &name[p + 2..]
        } else if let Some(p) = name.rfind('.') {
            &name[p + 1..]
        } else {
            name
        };
        if local != name {
            for scope in [self.global_scope, domain_global] {
                if let Some(Value::Object(id)) = self.heap.lookup(scope, local) {
                    if !self.class_idx_by_obj.contains_key(&id) {
                        return Ok(Some(id));
                    }
                }
            }
        }
        Ok(None)
    }

    /// Global getDefinitionByName always uses the main/current domain, not
    /// the domain of a Loader's content. This is why a child-domain class is
    /// visible through LoaderInfo.applicationDomain but not through the
    /// unqualified global function.
    fn lookup_definition(&mut self, name: &str) -> Result<Option<ObjId>, Avm2Error> {
        let domain = self.caller_application_domain();
        self.lookup_definition_in_domain(domain, name)
    }

    fn domain_has_definition_in_domain(&self, domain: Option<ObjId>, name: &str) -> bool {
        if let Some(param) = vector_parameter_from_name(name) {
            return self.domain_has_definition_in_domain(domain, param);
        }
        if name == "Vector" {
            return false;
        }
        if let Some(domain) = domain {
            if self.domain_definition_ci(domain, name).is_some() {
                return true;
            }
        }
        let domain_global = domain
            .and_then(|d| self.application_domains.get(&d))
            .and_then(|state| state.global)
            .unwrap_or(self.script_global);
        for scope in [self.global_scope, domain_global] {
            if let Some(Value::Object(id)) = self.heap.lookup(scope, name) {
                if !self.class_idx_by_obj.contains_key(&id) {
                    return true;
                }
            }
        }
        false
    }

    fn domain_has_definition(&self, name: &str) -> bool {
        self.domain_has_definition_in_domain(self.caller_application_domain(), name)
    }

    fn domain_has_definition_for(&self, receiver: &Value, name: &str) -> bool {
        let domain = match receiver {
            Value::Object(id) if self.object_is_application_domain(*id) => {
                Some(self.application_domain_key(*id))
            }
            _ => self.current_application_domain(),
        };
        self.domain_has_definition_in_domain(domain, name)
    }

    fn domain_get_definition_in_domain(
        &mut self,
        domain: Option<ObjId>,
        name: &str,
    ) -> Result<Option<ObjId>, Avm2Error> {
        if let Some(param) = vector_parameter_from_name(name) {
            let Some(param_id) = self.domain_get_definition_in_domain(domain, param)? else {
                return Ok(None);
            };
            let elem = self.vector_elem_from_type_value(&Value::Object(param_id));
            let class_obj = self.ensure_vector_class(elem);
            return Ok(Some(class_obj));
        }
        if name == "Vector" {
            return Ok(None);
        }
        self.lookup_definition_in_domain(domain, name)
    }

    fn domain_get_definition(&mut self, name: &str) -> Result<Option<ObjId>, Avm2Error> {
        let domain = self.caller_application_domain();
        self.domain_get_definition_in_domain(domain, name)
    }

    fn domain_get_definition_for(
        &mut self,
        receiver: &Value,
        name: &str,
    ) -> Result<Option<ObjId>, Avm2Error> {
        let domain = match receiver {
            Value::Object(id) if self.object_is_application_domain(*id) => {
                Some(self.application_domain_key(*id))
            }
            _ => self.current_application_domain(),
        };
        self.domain_get_definition_in_domain(domain, name)
    }

    /// Install SWF resources in both the legacy active tables and the owning
    /// domain. The per-domain copies let a class constructed through another
    /// ApplicationDomain use its own timeline and embedded assets.
    pub fn register_symbol_timelines(
        &mut self,
        timelines: HashMap<u16, Rc<SymbolTimelineDef>>,
        class_ids: HashMap<String, u16>,
    ) {
        if let Some(state) = self
            .active_application_domain
            .and_then(|domain| self.application_domains.get_mut(&domain))
        {
            state.resources_loaded = true;
            state.symbol_timelines = timelines.clone();
            state.class_symbol_ids = class_ids.clone();
        }
        self.symbol_timelines = timelines;
        self.class_symbol_ids = class_ids;
    }

    fn insert_symbol_class_alias(
        aliases: &mut HashMap<String, u16>,
        name: &str,
        char_id: u16,
    ) {
        // SymbolClass permits several names for one character.  Keep the
        // first mapping for a duplicate class name, but retain every distinct
        // alias for the same character (Flex embed classes commonly do this).
        aliases.entry(name.to_string()).or_insert(char_id);
        let local = if let Some(pos) = name.rfind("::") {
            &name[pos + 2..]
        } else if let Some(pos) = name.rfind('.') {
            &name[pos + 1..]
        } else {
            name
        };
        aliases.entry(local.to_string()).or_insert(char_id);
    }

    fn root_symbol_class_aliases_for_bitmaps(
        &self,
        assets: &HashMap<u16, crate::bitmap::BitmapData>,
    ) -> HashMap<String, u16> {
        let Some(bytes) = self.root_loader_bytes.as_deref() else {
            return HashMap::new();
        };
        let Ok(swf) = crate::swf::parse_swf(bytes) else {
            return HashMap::new();
        };
        let root_ids: std::collections::HashSet<u16> = swf
            .dictionary
            .iter()
            .filter_map(|(id, character)| match &**character {
                crate::swf::Character::Bitmap(_) => Some(*id),
                _ => None,
            })
            .collect();
        let asset_ids: std::collections::HashSet<u16> = assets.keys().copied().collect();
        // root_loader_bytes belongs to the main movie.  Do not import its
        // aliases into a loaded child movie whose bitmap dictionary differs.
        if root_ids != asset_ids {
            return HashMap::new();
        }
        let mut aliases = HashMap::new();
        for tag in &swf.tags {
            if let crate::swf::Tag::SymbolClass(classes) = tag {
                for (char_id, name) in classes {
                    if root_ids.contains(char_id) && !name.is_empty() {
                        Self::insert_symbol_class_alias(&mut aliases, name, *char_id);
                    }
                }
            }
        }
        aliases
    }

    pub fn register_bitmap_assets(
        &mut self,
        assets: HashMap<u16, crate::bitmap::BitmapData>,
    ) {
        let aliases = self.root_symbol_class_aliases_for_bitmaps(&assets);
        if let Some(state) = self
            .active_application_domain
            .and_then(|domain| self.application_domains.get_mut(&domain))
        {
            state.resources_loaded = true;
            state.class_symbol_ids.extend(aliases.clone());
            state.bitmap_assets = assets.clone();
        }
        self.class_symbol_ids.extend(aliases);
        self.bitmap_assets = assets;
    }

    pub fn register_bytearray_assets(&mut self, assets: HashMap<u16, Rc<Vec<u8>>>) {
        if let Some(state) = self
            .active_application_domain
            .and_then(|domain| self.application_domains.get_mut(&domain))
        {
            state.resources_loaded = true;
            state.embedded_bytearrays = assets.clone();
        }
        self.embedded_bytearrays = assets;
    }

    fn active_domain_state(&self) -> Option<&ApplicationDomainState> {
        let domain = self.active_application_domain?;
        self.application_domains.get(&domain)
    }

    fn symbol_timeline_for(&self, char_id: u16) -> Option<Rc<SymbolTimelineDef>> {
        if let Some(state) = self.active_domain_state() {
            if state.resources_loaded {
                return state.symbol_timelines.get(&char_id).cloned();
            }
        }
        self.symbol_timelines.get(&char_id).cloned()
    }

    fn class_symbol_id_for(&self, class_name: &str) -> Option<u16> {
        let local = if let Some(p) = class_name.rfind("::") {
            &class_name[p + 2..]
        } else if let Some(p) = class_name.rfind('.') {
            &class_name[p + 1..]
        } else {
            class_name
        };
        if let Some(state) = self.active_domain_state() {
            if state.resources_loaded {
                return state
                    .class_symbol_ids
                    .get(class_name)
                    .or_else(|| state.class_symbol_ids.get(local))
                    .copied();
            }
        }
        self.class_symbol_ids
            .get(class_name)
            .or_else(|| self.class_symbol_ids.get(local))
            .copied()
    }

    fn bitmap_asset_for_id(&self, char_id: u16) -> Option<crate::bitmap::BitmapData> {
        if let Some(state) = self.active_domain_state() {
            if state.resources_loaded {
                return state.bitmap_assets.get(&char_id).cloned();
            }
        }
        self.bitmap_assets.get(&char_id).cloned()
    }

    fn embedded_bytearray_for_id(&self, char_id: u16) -> Option<Rc<Vec<u8>>> {
        if let Some(state) = self.active_domain_state() {
            if state.resources_loaded {
                return state.embedded_bytearrays.get(&char_id).cloned();
            }
        }
        self.embedded_bytearrays.get(&char_id).cloned()
    }

    /// Resolve a display symbol's linkage class in the active SWF domain.
    /// The global class table is only a compatibility fallback before the
    /// first SWF resource table has been installed.
    fn class_index_for_name(&self, name: &str) -> Option<usize> {
        if let Some(domain) = self.active_application_domain {
            if self
                .application_domains
                .get(&domain)
                .map(|state| state.resources_loaded)
                .unwrap_or(false)
            {
                return self.domain_definition_ci(domain, name);
            }
        }
        let local = if let Some(p) = name.rfind("::") {
            &name[p + 2..]
        } else if let Some(p) = name.rfind('.') {
            &name[p + 1..]
        } else {
            name
        };
        self.class_by_name
            .get(name)
            .or_else(|| self.class_by_name.get(local))
            .copied()
    }

    /// Construction of a class always uses the resources of the ABC that
    /// defined it, even when the caller holds that class through a different
    /// ApplicationDomain object.
    fn construct_instance_impl(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        args: Vec<Value>,
        offset: usize,
        allow_abstract: bool,
    ) -> Result<Value, Avm2Error> {
        let domain = self.class_idx_by_obj.get(&class_id).and_then(|ci| {
            self.abc_domains.get(&self.classes[*ci].abc_id).copied()
        });
        let previous = self.active_application_domain;
        if let Some(domain) = domain {
            self.active_application_domain = Some(domain);
        }
        let result = self.construct_instance_impl_inner(
            abc,
            class_id,
            args,
            offset,
            allow_abstract,
        );
        self.active_application_domain = previous;
        result
    }
}
