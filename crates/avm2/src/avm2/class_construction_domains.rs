impl Avm2 {
    /// Flex MXML compilers give each class a private `_documentDescriptor_`
    /// slot.  The AVM2 slot layout has to preserve those slots independently,
    /// while the small runtime's property keys otherwise collapse private
    /// namespaces to their local name.  Give only the derived slot a unique
    /// explicit namespace; the base slot keeps its original key.  This is a
    /// compatibility normalization of the stored ABC, not a change to method
    /// dispatch or scope lookup.
    fn normalize_flex_descriptor_private_slots(&mut self) {
        let abc_count = self.abcs.len();
        for abc_id in 0..abc_count {
            let Some(abc_rc) = self.abcs.get(abc_id).cloned() else {
                continue;
            };
            let mut normalized = (*abc_rc).clone();
            let mut targets: Vec<u32> = Vec::new();
            for rci in 0..self.classes.len() {
                if self.classes[rci].abc_id != abc_id as u32 {
                    continue;
                }
                for tr in &self.classes[rci].instance_traits {
                    if !matches!(tr.kind, abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. }) {
                        continue;
                    }
                    let Some(local) = (match normalized.multiname(tr.name) {
                        Some(abc::Multiname::QName { namespace, name })
                        | Some(abc::Multiname::QNameA { namespace, name }) => {
                            let local = normalized.string(*name).unwrap_or("").to_string();
                            let is_private = normalized
                                .namespace(*namespace)
                                .map(|ns| ns.kind == 0x05)
                                .unwrap_or(false);
                            is_private.then_some(local)
                        }
                        _ => None,
                    }) else {
                        continue;
                    };
                    if local != "_documentDescriptor_" {
                        continue;
                    }
                    let mut ancestor = self.classes[rci].super_idx;
                    let mut duplicate = false;
                    while let Some(ai) = ancestor {
                        if self.classes[ai].abc_id != abc_id as u32 {
                            break;
                        }
                        if self.classes[ai].instance_traits.iter().any(|atr| {
                            matches!(atr.kind, abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. })
                                && multiname_name(&normalized, atr.name).as_deref() == Some("_documentDescriptor_")
                        }) {
                            duplicate = true;
                            break;
                        }
                        ancestor = self.classes[ai].super_idx;
                    }
                    if duplicate && !targets.contains(&tr.name) {
                        // Do not rewrite a multiname shared with static or
                        // activation traits; those have different slot rules.
                        let shared_static = normalized.classes.iter().any(|c| {
                            c.traits.iter().any(|t| t.name == tr.name)
                        }) || normalized.scripts.iter().any(|s| {
                            s.traits.iter().any(|t| t.name == tr.name)
                        }) || normalized.method_bodies.iter().any(|b| {
                            b.traits.iter().any(|t| t.name == tr.name)
                        });
                        let users = normalized.instances.iter().filter(|inst| {
                            inst.traits.iter().any(|t| t.name == tr.name)
                        }).count();
                        if !shared_static && users == 1 {
                            targets.push(tr.name);
                        }
                    }
                }
            }
            let mut changed = false;
            for mn_idx in targets {
                let Some(mn) = normalized.constant_pool.multinames.get(mn_idx as usize).cloned() else {
                    continue;
                };
                let (old_namespace, name) = match mn {
                    abc::Multiname::QName { namespace, name }
                    | abc::Multiname::QNameA { namespace, name } => (namespace, name),
                    _ => continue,
                };
                if normalized.namespace(old_namespace).map(|ns| ns.kind) != Some(0x05) {
                    continue;
                }
                let uri = format!("__rustflash_flex_descriptor_{abc_id}_{mn_idx}");
                let string_idx = normalized.constant_pool.strings.len() as u32;
                normalized.constant_pool.strings.push(uri);
                let namespace_idx = normalized.constant_pool.namespaces.len() as u32;
                normalized.constant_pool.namespaces.push(abc::Namespace {
                    kind: 0x19,
                    name: string_idx,
                });
                normalized.constant_pool.multinames[mn_idx as usize] = match mn {
                    abc::Multiname::QName { .. } => abc::Multiname::QName {
                        namespace: namespace_idx,
                        name,
                    },
                    abc::Multiname::QNameA { .. } => abc::Multiname::QNameA {
                        namespace: namespace_idx,
                        name,
                    },
                    _ => unreachable!(),
                };
                changed = true;
            }
            if changed {
                let new_rc = Rc::new(normalized);
                self.abc_ptrs.insert(Rc::as_ptr(&new_rc) as usize, abc_id as u32);
                self.abcs[abc_id] = new_rc;
            }
        }
    }

    fn init_sound_instance(&mut self, id: ObjId, args: &[Value]) {
        self.sound_init_load_state(id, args);
        let Some(ci) = self.class_idx_for_instance(id) else {
            return;
        };
        let class_name = self.classes[ci].name.clone();
        let Some(char_id) = self.lookup_class_timeline_id(&class_name) else {
            return;
        };
        let Some(bytes) = self.root_loader_bytes.clone() else {
            return;
        };
        let Ok(swf) = crate::swf::parse_swf(&bytes) else {
            return;
        };
        let Some(character) = swf.dictionary.get(&char_id) else {
            return;
        };
        let crate::swf::Character::Sound(sound) = &**character else {
            return;
        };
        let total = sound.data.len() as f64;
        self.heap.set_prop(id, Rc::from("bytesLoaded"), Value::Number(total));
        self.heap.set_prop(id, Rc::from("bytesTotal"), Value::Number(total));
        // Duration in ms at the sound's sample rate (corpus
        // sound_embeddedprops).
        let length_ms = f64::from(sound.n_samples) * 1000.0 / f64::from(sound.rate());
        self.heap
            .set_prop(id, Rc::from("length"), Value::Number(length_ms));
        self.heap
            .set_prop(id, Rc::from("isBuffering"), Value::Bool(false));
        self.heap
            .set_prop(id, Rc::from("isURLInaccessible"), Value::Bool(false));
        self.heap.set_prop(id, Rc::from("url"), Value::Null);
    }

    /// Sound load-state bookkeeping (corpus sound_load_multiple): `new
    /// Sound(urlRequest)` starts loading, so a later `load()` reports
    /// #2037 "Functions called in incorrect sequence".
    fn sound_init_load_state(&mut self, id: ObjId, args: &[Value]) {
        if self.heap.lookup(id, "__load_state").is_some() {
            return;
        }
        let state = if args.first().map(|v| matches!(v, Value::Object(_))).unwrap_or(false) {
            "loading"
        } else {
            "new"
        };
        self.heap
            .set_prop(id, Rc::from("__load_state"), Value::String(Rc::from(state)));
    }

    fn construct_instance_impl_inner(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        args: Vec<Value>,
        offset: usize,
        allow_abstract: bool,
    ) -> Result<Value, Avm2Error> {
        let ci = *self
            .class_idx_by_obj
            .get(&class_id)
            .ok_or(Avm2Error::InvalidIndex { what: "class", index: class_id.0, offset })?;
        // Normalize only when the class being constructed actually has a
        // duplicate private Flex descriptor slot.  Once normalized, its
        // multiname is explicit and this check becomes inexpensive/no-op.
        let needs_descriptor_normalization = self.classes[ci].instance_traits.iter().any(|tr| {
            if !matches!(tr.kind, abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. }) {
                return false;
            }
            let Some(abc_rc) = self.abcs.get(self.classes[ci].abc_id as usize) else {
                return false;
            };
            let Some(abc::Multiname::QName { namespace, .. }) = abc_rc.multiname(tr.name) else {
                return false;
            };
            if abc_rc.namespace(*namespace).map(|ns| ns.kind) != Some(0x05)
                || multiname_name(abc_rc, tr.name).as_deref() != Some("_documentDescriptor_")
            {
                return false;
            }
            let mut ancestor = self.classes[ci].super_idx;
            while let Some(ai) = ancestor {
                if self.classes[ai].abc_id != self.classes[ci].abc_id {
                    break;
                }
                if self.classes[ai].instance_traits.iter().any(|atr| {
                    matches!(atr.kind, abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. })
                        && self.abcs.get(self.classes[ai].abc_id as usize).and_then(|a| multiname_name(a, atr.name)).as_deref() == Some("_documentDescriptor_")
                }) {
                    return true;
                }
                ancestor = self.classes[ai].super_idx;
            }
            false
        });
        if needs_descriptor_normalization {
            self.normalize_flex_descriptor_private_slots();
        }
        let abc_rc = self
            .abcs
            .get(self.classes[ci].abc_id as usize)
            .cloned()
            .unwrap_or_else(|| Rc::new(abc.clone()));
        let abc = abc_rc.as_ref();
        self.ensure_script_for_value(&Value::Object(class_id))?;
        let proto = self.classes[ci].proto_obj;
        let class_obj = self.classes[ci].class_obj;
        let ctor = self.classes[ci].ctor;
        let class_name = self.classes[ci].name.clone();
        let is_builtin = ctor == u32::MAX;
        if is_builtin {
            // Pixel Bender classes (Shader/ShaderData/ShaderJob/...)
            // construct through their own runtime (pixelbender_runtime.rs).
            if let Some(v) = self.pixelbender_construct(&class_name, proto, &args, offset)? {
                return Ok(v);
            }
            // flash.media.AV* / flash.automation.* (av_automation_classes.rs).
            if let Some(v) = self.av_construct(&class_name, proto, &args, offset)? {
                return Ok(v);
            }
        }
        if !is_builtin {
            // Interfaces (classes without a constructor body) cannot be
            // instantiated: VerifyError #1001 names the missing method as
            // `ClassName()`.
            let has_ctor_body = self
                .abcs
                .get(self.classes[ci].abc_id as usize)
                .map(|a| a.method_bodies.iter().any(|b| b.method == ctor))
                .unwrap_or(false);
            if !has_ctor_body {
                let err = self.new_error_obj(
                    "VerifyError",
                    &format!("Error #1001: The method {class_name}() is not implemented."),
                    1001,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            // Flash also rejects instances that do not implement every
            // interface method (VerifyError #1001 at construction).
            if let Some(err) = self.interface_unimplemented_error(ci, offset) {
                return Err(err);
            }
        }
        if !allow_abstract && is_builtin {
            let construction_error = match &*class_name {
                "Class" => Some((
                    "TypeError",
                    1115,
                    "Error #1115: Class$ is not a constructor.".to_string(),
                )),
                "Math" => Some((
                    "TypeError",
                    1076,
                    "Error #1076: Math is not a constructor.".to_string(),
                )),
                name
                    if matches!(
                        name,
                        "Accessibility"
                            | "AVM1Movie"
                            | "Capabilities"
                            | "Context3D"
                            | "CubeTexture"
                            | "DisplayObject"
                            | "DisplayObjectContainer"
                            | "DRMManager"
                            | "DRMPlaybackTimeWindow"
                            | "DRMVoucher"
                            | "ExternalInterface"
                            | "GameInputControl"
                            | "Graphics"
                            | "IME"
                            | "IndexBuffer3D"
                            | "InteractiveObject"
                            | "JSON"
                            | "Keyboard"
                            | "LoaderInfo"
                            | "MessageChannel"
                            | "MorphShape"
                            | "Mouse"
                            | "Multitouch"
                            | "ObjectEncoding"
                            | "Program3D"
                            | "RectangleTexture"
                            | "Security"
                            | "SecurityDomain"
                            | "SharedObject"
                            | "Stage"
                            | "Stage3D"
                            | "StageVideo"
                            | "StaticText"
                            | "System"
                            | "TextLine"
                            | "TextLineMirrorRegion"
                            | "TextSnapshot"
                            | "Texture"
                            | "Utils3D"
                            | "VertexBuffer3D"
                            | "Worker"
                            | "WorkerDomain"
                    ) =>
                {
                    let suffix = if name == "SecurityDomain" { "" } else { "$" };
                    Some((
                        "ArgumentError",
                        2012,
                        format!("Error #2012: {name}{suffix} class cannot be instantiated."),
                    ))
                }
                _ => None,
            };
            if let Some((error_class, error_id, message)) = construction_error {
                let err = self.new_error_obj(error_class, &message, error_id);
                return Err(Avm2Error::Threw { value: err, offset });
            }
        }
        // Abstract display base classes (and user subclasses that inherit
        // straight from them without passing through a concrete display
        // class) cannot be instantiated: ArgumentError #2012.
        if !allow_abstract && self.class_is_display_object(ci) {
            let mut cur = Some(ci);
            let mut abstract_hit = false;
            for _ in 0..MAX_PROTO_DEPTH {
                let Some(c) = cur else { break };
                let n: &str = &self.classes[c].name;
                if matches!(
                    n,
                    "Sprite" | "MovieClip" | "Shape" | "Bitmap" | "TextField"
                        | "SimpleButton" | "Loader" | "Video" | "MorphShape"
                ) {
                    break;
                }
                if matches!(
                    n,
                    "DisplayObject" | "InteractiveObject" | "DisplayObjectContainer"
                        | "Stage" | "AVM1Movie"
                ) {
                    abstract_hit = true;
                    break;
                }
                cur = self.classes[c].super_idx;
            }
            if abstract_hit {
                let msg = format!(
                    "Error #2012: {}$ class cannot be instantiated.",
                    class_name
                );
                let err = self.new_error_obj("ArgumentError", &msg, 2012);
                return Err(Avm2Error::Threw { value: err, offset });
            }
        }
        // Abstract filter base class (and user subclasses that do not extend a
        // concrete filter) cannot be instantiated: ArgumentError #2012.
        if !allow_abstract {
            let mut cur = Some(ci);
            let mut saw_filter = false;
            let mut concrete = false;
            for _ in 0..MAX_PROTO_DEPTH {
                let Some(c) = cur else { break };
                let n: &str = &self.classes[c].name;
                if matches!(
                    n,
                    "BlurFilter" | "ColorMatrixFilter" | "DropShadowFilter"
                        | "GlowFilter" | "BevelFilter" | "GradientBevelFilter"
                        | "GradientGlowFilter" | "ShaderFilter"
                        | "ConvolutionFilter" | "DisplacementMapFilter"
                ) {
                    concrete = true;
                    break;
                }
                if n == "BitmapFilter" {
                    saw_filter = true;
                    break;
                }
                cur = self.classes[c].super_idx;
            }
            if saw_filter && !concrete {
                let msg = format!(
                    "Error #2012: {}$ class cannot be instantiated.",
                    class_name
                );
                let err = self.new_error_obj("ArgumentError", &msg, 2012);
                return Err(Avm2Error::Threw { value: err, offset });
            }
        }
        if let Some(elem) = self.vector_class_elem.get(&class_id).cloned() {
            let length = args.first().map(|v| v.as_uint32() as usize).unwrap_or(0);
            let is_fixed = args.get(1).map(|v| v.as_bool()).unwrap_or(false);
            let items = vec![Self::vector_default(&elem); length.min(1 << 20)];
            let id = self.heap.allocate(ScriptObject {
                prototype: Some(proto),
                vector: Some(VectorObj { elem, fixed: is_fixed, items }),
                ..Default::default()
            });
            return Ok(Value::Object(id));
        }
        if is_builtin && &*class_name == "Object" {
            if let Some(Value::Object(id)) = args.first() {
                return Ok(Value::Object(*id));
            }
        }
        if is_builtin {
            match &*class_name {
                "String" => {
                    let s = match args.first() {
                        Some(v) => self.value_to_string(v),
                        None => String::new(),
                    };
                    return Ok(Value::String(Rc::from(s)));
                }
                "Number" => {
                    return Ok(Value::Number(args.first().map(|v| v.as_number()).unwrap_or(0.0)));
                }
                "int" => {
                    return Ok(Value::Number(f64::from(
                        args.first().map(|v| v.as_int32()).unwrap_or(0),
                    )));
                }
                "uint" => {
                    return Ok(Value::Number(f64::from(
                        args.first().map(|v| v.as_uint32()).unwrap_or(0),
                    )));
                }
                "Boolean" => {
                    return Ok(Value::Bool(args.first().map(|v| v.as_bool()).unwrap_or(false)));
                }
                "XML" | "XMLList" => {
                    return self.construct_xml_value(abc, &class_name, &args, offset, false);
                }
                "XMLDocument" | "XMLNode" => {
                    return self.construct_legacy_xml(abc, &class_name, &args, offset);
                }
                "QName" => {
                    let (uri, local): (Option<Rc<str>>, Rc<str>) = if args.len() >= 2 {
                        // Ruffle globals/q_name.rs `q_name_constructor`.
                        let ns = match &args[0] {
                            Value::Object(id) => {
                                if let Some((u, _)) =
                                    self.heap.get(*id).and_then(|o| o.qname.clone())
                                {
                                    u
                                } else if let Some(n) = self
                                    .heap
                                    .get(*id)
                                    .and_then(|o| o.namespace_uri.clone())
                                {
                                    Some(n.clone())
                                } else {
                                    Some(Rc::from(
                                        self.coerce_to_string_vm(abc, &args[0], offset, 0)?
                                            .as_str(),
                                    ))
                                }
                            }
                            Value::Null => None,
                            Value::Undefined => Some(Rc::from("")),
                            v => Some(Rc::from(
                                self.coerce_to_string_vm(abc, v, offset, 0)?.as_str(),
                            )),
                        };
                        let local = match &args[1] {
                            Value::Object(id) => {
                                if let Some((_, l)) =
                                    self.heap.get(*id).and_then(|o| o.qname.clone())
                                {
                                    l
                                } else {
                                    Rc::from(
                                        self.coerce_to_string_vm(abc, &args[1], offset, 0)?
                                            .as_str(),
                                    )
                                }
                            }
                            Value::Undefined => Rc::from(""),
                            other => Rc::from(self.coerce_to_string_vm(abc, other, offset, 0)?.as_str()),
                        };
                        (ns, local)
                    } else if let Some(Value::Object(id)) = args.first() {
                        if let Some((u, l)) =
                            self.heap.get(*id).and_then(|o| o.qname.clone())
                        {
                            (u, l)
                        } else {
                            let s = self.coerce_to_string_vm(abc, &args[0], offset, 0)?;
                            if s == "*" {
                                (None, Rc::from("*"))
                            } else {
                                (Some(Rc::from("")), Rc::from(s.as_str()))
                            }
                        }
                    } else {
                        let local = match args.first() {
                            None | Some(Value::Undefined) => String::new(),
                            Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                        };
                        if local == "*" {
                            (None, Rc::from("*"))
                        } else {
                            (Some(Rc::from("")), Rc::from(local.as_str()))
                        }
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        qname: Some((uri, local)),
                        ..Default::default()
                    });
                    return Ok(Value::Object(id));
                }
                "Namespace" => {
                    let (prefix, uri): (Option<Rc<str>>, Rc<str>) = match args.len() {
                        0 => (Some(Rc::from("")), Rc::from("")),
                        1 => match &args[0] {
                            Value::Object(id) => {
                                if let Some((u, _)) =
                                    self.heap.get(*id).and_then(|o| o.qname.clone())
                                {
                                    let pref = match &u {
                                        Some(s) if !s.is_empty() => None,
                                        _ => Some(Rc::from("")),
                                    };
                                    (pref, u.unwrap_or_else(|| Rc::from("")))
                                } else if let Some(ns) = self
                                    .heap
                                    .get(*id)
                                    .and_then(|o| o.namespace_uri.clone())
                                {
                                    let p = self
                                        .heap
                                        .get(*id)
                                        .and_then(|o| o.namespace_prefix.clone());
                                    (p, ns)
                                } else {
                                    let s = self.coerce_to_string_vm(abc, &args[0], offset, 0)?;
                                    let pref = if s.is_empty() {
                                        Some(Rc::from(""))
                                    } else {
                                        None
                                    };
                                    (pref, Rc::from(s.as_str()))
                                }
                            }
                            v => {
                                let s = self.coerce_to_string_vm(abc, v, offset, 0)?;
                                let pref = if s.is_empty() {
                                    Some(Rc::from(""))
                                } else {
                                    None
                                };
                                (pref, Rc::from(s.as_str()))
                            }
                        },
                        _ => {
                            let prefix_arg = &args[0];
                            let uri_arg = &args[1];
                            let namespace_uri = match uri_arg {
                                Value::Object(id) => {
                                    if let Some((u, _)) =
                                        self.heap.get(*id).and_then(|o| o.qname.clone())
                                    {
                                        u.unwrap_or_else(|| Rc::from("")).to_string()
                                    } else {
                                        self.coerce_to_string_vm(abc, uri_arg, offset, 0)?
                                    }
                                }
                                v => self.coerce_to_string_vm(abc, v, offset, 0)?,
                            };
                            let prefix_str =
                                self.coerce_to_string_vm(abc, prefix_arg, offset, 0)?;
                            let mut resulting_prefix = if matches!(
                                prefix_arg,
                                Value::Undefined | Value::Null
                            ) {
                                None
                            } else {
                                Some(prefix_str.clone())
                            };
                            if namespace_uri.is_empty()
                                && !resulting_prefix.as_deref().map_or(false, |s| s.is_empty())
                            {
                                let msg = format!(
                                    "Error #1098: Illegal prefix {prefix_str} for no namespace."
                                );
                                let err = self.new_error_obj("TypeError", &msg, 1098);
                                return Err(Avm2Error::Threw { value: err, offset });
                            }
                            if !prefix_str.is_empty() && !Self::is_xml_name(&prefix_str) {
                                resulting_prefix = None;
                            }
                            (
                                resulting_prefix.map(|s| Rc::from(s.as_str())),
                                Rc::from(namespace_uri.as_str()),
                            )
                        }
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        namespace_uri: Some(uri),
                        namespace_prefix: prefix,
                        ..Default::default()
                    });
                    return Ok(Value::Object(id));
                }
                "RegExp" => {
                    return self.alloc_regexp_from_args(abc, &args, offset);
                }
                "Point" => {
                    let x = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                    let y = args.get(1).map(|v| v.as_number()).unwrap_or(0.0);
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("x"), Value::Number(x));
                    self.heap.set_prop(id, Rc::from("y"), Value::Number(y));
                    return Ok(Value::Object(id));
                }
                "Rectangle" => {
                    let x = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                    let y = args.get(1).map(|v| v.as_number()).unwrap_or(0.0);
                    let w = args.get(2).map(|v| v.as_number()).unwrap_or(0.0);
                    let h = args.get(3).map(|v| v.as_number()).unwrap_or(0.0);
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("x"), Value::Number(x));
                    self.heap.set_prop(id, Rc::from("y"), Value::Number(y));
                    self.heap.set_prop(id, Rc::from("width"), Value::Number(w));
                    self.heap.set_prop(id, Rc::from("height"), Value::Number(h));
                    return Ok(Value::Object(id));
                }
                "URLRequest" => {
                    let url = match args.first() {
                        Some(Value::Undefined) | Some(Value::Null) | None => String::new(),
                        Some(v) => self.value_to_string(v),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap
                        .set_prop(id, Rc::from("url"), Value::String(Rc::from(url)));
                    self.heap.set_prop(id, Rc::from("method"), Value::String(Rc::from("GET")));
                    self.heap.set_prop(id, Rc::from("data"), Value::Undefined);
                    self.heap
                        .set_prop(id, Rc::from("contentType"), Value::String(Rc::from("application/x-www-form-urlencoded")));
                    return Ok(Value::Object(id));
                }
                "FrameLabel" => {
                    let name = match args.first() {
                        Some(Value::String(s)) => Rc::clone(s),
                        Some(v) => Rc::from(self.value_to_string(v).as_str()),
                        None => Rc::from(""),
                    };
                    let frame = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("name"), Value::String(name));
                    self.heap
                        .set_prop(id, Rc::from("frame"), Value::Number(f64::from(frame)));
                    return Ok(Value::Object(id));
                }
                "Scene" => {
                    let name = match args.first() {
                        Some(Value::String(s)) => Rc::clone(s),
                        Some(v) => Rc::from(self.value_to_string(v).as_str()),
                        None => Rc::from(""),
                    };
                    let labels = args.get(1).cloned().unwrap_or(Value::Null);
                    let num_frames = args.get(2).map(|v| v.as_int32()).unwrap_or(0);
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("name"), Value::String(name));
                    self.heap.set_prop(id, Rc::from("labels"), labels);
                    self.heap.set_prop(
                        id,
                        Rc::from("numFrames"),
                        Value::Number(f64::from(num_frames)),
                    );
                    return Ok(Value::Object(id));
                }
                "Matrix" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(v) if !matches!(v, Value::Undefined) => v.as_number(),
                        _ => d,
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, v) in [
                        ("a", num(0, 1.0) as f32 as f64),
                        ("b", num(1, 0.0) as f32 as f64),
                        ("c", num(2, 0.0) as f32 as f64),
                        ("d", num(3, 1.0) as f32 as f64),
                        ("tx", num(4, 0.0)),
                        ("ty", num(5, 0.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    return Ok(Value::Object(id));
                }
                "ColorTransform" => {
                    let mul = |i: usize| match args.get(i) {
                        Some(v) if !matches!(v, Value::Undefined) => v.as_number(),
                        _ => 1.0,
                    };
                    let off = |i: usize| match args.get(i) {
                        Some(v) if !matches!(v, Value::Undefined) => v.as_number(),
                        _ => 0.0,
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, v) in [
                        ("redMultiplier", mul(0)),
                        ("greenMultiplier", mul(1)),
                        ("blueMultiplier", mul(2)),
                        ("alphaMultiplier", mul(3)),
                        ("redOffset", off(4)),
                        ("greenOffset", off(5)),
                        ("blueOffset", off(6)),
                        ("alphaOffset", off(7)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v as f32 as f64));
                    }
                    return Ok(Value::Object(id));
                }
                "Matrix3D" => {
                    return self.construct_matrix3d(abc, &args, offset);
                }
                "Vector3D" => {
                    return self.construct_vector3d(abc, &args, offset);
                }
                "Date" => {
                    let ms = self.construct_date_ms(abc, &args, offset)?;
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        date_ms: Some(ms),
                        ..Default::default()
                    });
                    return Ok(Value::Object(id));
                }
                "Collator" => {
                    // flash.globalization.Collator(localeIDName, initialMode =
                    // "sorting") — collator_locale_ids corpus: null locale →
                    // #2007 requestedLocaleIDName (checked first), null mode
                    // → #2007 initialMode, anything else but "sorting"/
                    // "matching" → #1508. Frames: Collator/ctor() + Collator().
                    let locale_arg = args.first().cloned().unwrap_or(Value::Null);
                    let mode_arg = if args.len() >= 2 {
                        args[1].clone()
                    } else {
                        Value::String(Rc::from("sorting"))
                    };
                    for (name, v) in [
                        ("requestedLocaleIDName", locale_arg.clone()),
                        ("initialMode", mode_arg.clone()),
                    ] {
                        if matches!(v, Value::Null | Value::Undefined) || is_string_null_value(&v) {
                            self.frames.push(FrameInfo {
                                abc_id: 0,
                                method: 0,
                                class: None,
                                builtin: Some("flash.globalization::Collator()"),
                            });
                            self.frames.push(FrameInfo {
                                abc_id: 0,
                                method: 0,
                                class: None,
                                builtin: Some("flash.globalization::Collator/ctor()"),
                            });
                            let err = self.new_error_obj(
                                "TypeError",
                                &format!("Error #2007: Parameter {name} must be non-null."),
                                2007,
                            );
                            self.frames.pop();
                            self.frames.pop();
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                    }
                    let locale = self.value_to_string(&locale_arg);
                    let mode = self.value_to_string(&mode_arg);
                    if mode != "sorting" && mode != "matching" {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.globalization::Collator()"),
                        });
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.globalization::Collator/ctor()"),
                        });
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #1508: The value specified for argument initialMode is invalid.",
                            1508,
                        );
                        self.frames.pop();
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(
                        id,
                        Rc::from("requestedLocaleIDName"),
                        Value::String(Rc::from(locale)),
                    );
                    self.heap
                        .set_prop(id, Rc::from("initialMode"), Value::String(Rc::from(mode.clone())));
                    self.heap.set_prop(
                        id,
                        Rc::from("lastOperationStatus"),
                        Value::String(Rc::from("noError")),
                    );
                    let matching = mode == "matching";
                    for f in [
                        "ignoreCase",
                        "ignoreCharacterWidth",
                        "ignoreDiacritics",
                        "ignoreKanaType",
                        "ignoreSymbols",
                    ] {
                        self.heap.set_prop(id, Rc::from(f), Value::Bool(matching));
                    }
                    self.heap
                        .set_prop(id, Rc::from("numericComparison"), Value::Bool(false));
                    return Ok(Value::Object(id));
                }
                "ContentElement" => {
                    // avmplus: the abstract base class is not
                    // instantiable — only subclasses (TextElement,
                    // GraphicElement, ...) construct (content_element_basic).
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.text.engine::ContentElement()"),
                    });
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("Error$/throwError()"),
                    });
                    let err = self.new_error_obj(
                        "ArgumentError",
                        "Error #2012: ContentElement class cannot be instantiated.",
                        2012,
                    );
                    self.frames.pop();
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                "Timer" => {
                    let delay = match args.first() {
                        Some(Value::Undefined) | None => 0.0,
                        Some(v) => v.as_number(),
                    };
                    if !delay.is_finite() || delay < 0.0 {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.utils::Timer()"),
                        });
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("Error$/throwError()"),
                        });
                        let err = self.new_error_obj(
                            "RangeError",
                            "Error #2066: The Timer delay specified is out of range.",
                            2066,
                        );
                        self.frames.pop();
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let repeat_count = match args.get(1) {
                        Some(Value::Undefined) | None => 0,
                        Some(v) => v.as_int32(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap
                        .set_prop(id, Rc::from("delay"), Value::Number(delay));
                    self.heap.set_prop(
                        id,
                        Rc::from("repeatCount"),
                        Value::Number(f64::from(repeat_count)),
                    );
                    self.heap
                        .set_prop(id, Rc::from("currentCount"), Value::Number(0.0));
                    self.heap
                        .set_prop(id, Rc::from("running"), Value::Bool(false));
                    let seq = self.next_timer_seq;
                    self.next_timer_seq += 1;
                    self.timer_states.push((
                        id,
                        TimerState {
                            delay_ms: delay,
                            repeat_count,
                            current_count: 0,
                            running: false,
                            next_due_ms: 0.0,
                            seq,
                        },
                    ));
                    return Ok(Value::Object(id));
                }
                "PNGEncoderOptions" => {
                    let fast = args.first().map(|v| v.as_bool()).unwrap_or(false);
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("fastCompression"), Value::Bool(fast));
                    return Ok(Value::Object(id));
                }
                "JPEGEncoderOptions" => {
                    let q = match args.first() {
                        None | Some(Value::Undefined) | Some(Value::Null) => 80,
                        Some(v) => v.as_int32(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("quality"), Value::Number(q as f64));
                    return Ok(Value::Object(id));
                }
                "NetStreamPlayOptions" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, value) in [
                        ("len", Some(-1.0)),
                        ("offset", Some(-1.0)),
                        ("oldStreamName", None),
                        ("start", Some(-2.0)),
                        ("streamName", None),
                        ("transition", None),
                    ] {
                        let v = value.map(Value::Number).unwrap_or(Value::Null);
                        self.heap.set_prop(id, Rc::from(name), v);
                    }
                    return Ok(Value::Object(id));
                }
                "PrintJobOptions" => {
                    let print_as_bitmap = match args.first() {
                        Some(v) if !matches!(v, Value::Undefined | Value::Null) => v.as_bool(),
                        _ => false,
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(
                        id,
                        Rc::from("printAsBitmap"),
                        Value::Bool(print_as_bitmap),
                    );
                    return Ok(Value::Object(id));
                }
                "JPEGXREncoderOptions" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    return Ok(Value::Object(id));
                }
                "FileFilter" => {
                    // flash.net.FileFilter(description, extension, macType).
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (i, name) in [(0, "description"), (1, "extension")] {
                        let v = match args.get(i) {
                            Some(v) if !matches!(v, Value::Undefined | Value::Null) => {
                                Value::String(Rc::from(self.value_to_string(v)))
                            }
                            _ => Value::Null,
                        };
                        self.heap.set_prop(id, Rc::from(name), v);
                    }
                    let mac = match args.get(2) {
                        Some(v) if !matches!(v, Value::Undefined | Value::Null) => {
                            Value::String(Rc::from(self.value_to_string(v)))
                        }
                        _ => Value::Null,
                    };
                    self.heap.set_prop(id, Rc::from("macType"), mac);
                    return Ok(Value::Object(id));
                }
                "ConvolutionFilter" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, v) in [
                        ("matrixX", num(0, 0.0)),
                        ("matrixY", num(1, 0.0)),
                        ("divisor", num(3, 1.0)),
                        ("bias", num(4, 0.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    for (name, v) in [
                        ("preserveAlpha", args.get(5).map(|v| v.as_bool()).unwrap_or(true)),
                        ("clamp", args.get(6).map(|v| v.as_bool()).unwrap_or(true)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Bool(v));
                    }
                    self.heap.set_prop(id, Rc::from("color"), Value::Number(args.get(7).map(|v| v.as_uint32()).unwrap_or(0) as f64));
                    self.heap.set_prop(id, Rc::from("alpha"), Value::Number(num(8, 0.0)));
                    let matrix = match args.get(2) {
                        Some(Value::Object(_)) => args[2].clone(),
                        _ => Value::Null,
                    };
                    self.heap.set_prop(id, Rc::from("matrix"), matrix);
                    return Ok(Value::Object(id));
                }
                "BlurFilter" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("blurX"), Value::Number(num(0, 4.0)));
                    self.heap.set_prop(id, Rc::from("blurY"), Value::Number(num(1, 4.0)));
                    self.heap.set_prop(id, Rc::from("quality"), Value::Number(args.get(2).map(|v| v.as_int32()).unwrap_or(1) as f64));
                    return Ok(Value::Object(id));
                }
                "GlowFilter" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, v) in [
                        ("color", num(0, 16711680.0)),
                        ("alpha", num(1, 1.0)),
                        ("blurX", num(2, 6.0)),
                        ("blurY", num(3, 6.0)),
                        ("strength", num(4, 2.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    self.heap.set_prop(id, Rc::from("quality"), Value::Number(args.get(5).map(|v| v.as_int32()).unwrap_or(1) as f64));
                    self.heap.set_prop(id, Rc::from("inner"), Value::Bool(args.get(6).map(|v| v.as_bool()).unwrap_or(false)));
                    self.heap.set_prop(id, Rc::from("knockout"), Value::Bool(args.get(7).map(|v| v.as_bool()).unwrap_or(false)));
                    return Ok(Value::Object(id));
                }
                "DropShadowFilter" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, v) in [
                        ("distance", num(0, 4.0)),
                        ("angle", num(1, 45.0)),
                        ("color", num(2, 0.0)),
                        ("alpha", num(3, 1.0)),
                        ("blurX", num(4, 4.0)),
                        ("blurY", num(5, 4.0)),
                        ("strength", num(6, 1.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    self.heap.set_prop(id, Rc::from("quality"), Value::Number(args.get(7).map(|v| v.as_int32()).unwrap_or(1) as f64));
                    self.heap.set_prop(id, Rc::from("inner"), Value::Bool(args.get(8).map(|v| v.as_bool()).unwrap_or(false)));
                    self.heap.set_prop(id, Rc::from("knockout"), Value::Bool(args.get(9).map(|v| v.as_bool()).unwrap_or(false)));
                    self.heap.set_prop(id, Rc::from("hideObject"), Value::Bool(args.get(10).map(|v| v.as_bool()).unwrap_or(false)));
                    return Ok(Value::Object(id));
                }
                "BevelFilter" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    for (name, v) in [
                        ("distance", num(0, 4.0)),
                        ("angle", num(1, 45.0)),
                        ("highlightColor", num(2, 16777215.0)),
                        ("highlightAlpha", num(3, 1.0)),
                        ("shadowColor", num(4, 0.0)),
                        ("shadowAlpha", num(5, 1.0)),
                        ("blurX", num(6, 4.0)),
                        ("blurY", num(7, 4.0)),
                        ("strength", num(8, 1.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    self.heap.set_prop(id, Rc::from("quality"), Value::Number(args.get(9).map(|v| v.as_int32()).unwrap_or(1) as f64));
                    let btype = match args.get(10) {
                        Some(v) if !matches!(v, Value::Undefined | Value::Null) => Value::String(Rc::from(self.value_to_string(v))),
                        _ => Value::String(Rc::from("inner")),
                    };
                    self.heap.set_prop(id, Rc::from("type"), btype);
                    self.heap.set_prop(id, Rc::from("knockout"), Value::Bool(args.get(11).map(|v| v.as_bool()).unwrap_or(false)));
                    return Ok(Value::Object(id));
                }
                "GradientGlowFilter" | "GradientBevelFilter" => {
                    let is_glow = &*class_name == "GradientGlowFilter";
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    let colors = match args.get(2) { Some(Value::Object(_)) => args[2].clone(), _ => Value::Null };
                    let alphas = match args.get(3) { Some(Value::Object(_)) => args[3].clone(), _ => Value::Null };
                    let ratios = match args.get(4) { Some(Value::Object(_)) => args[4].clone(), _ => Value::Null };
                    for (name, v) in [
                        ("distance", num(0, 4.0)),
                        ("angle", num(1, 45.0)),
                        ("blurX", num(5, 4.0)),
                        ("blurY", num(6, 4.0)),
                        ("strength", num(7, 1.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    self.heap.set_prop(id, Rc::from("colors"), colors);
                    self.heap.set_prop(id, Rc::from("alphas"), alphas);
                    self.heap.set_prop(id, Rc::from("ratios"), ratios);
                    let quality_idx = if is_glow { 8 } else { 8 };
                    self.heap.set_prop(id, Rc::from("quality"), Value::Number(args.get(quality_idx).map(|v| v.as_int32()).unwrap_or(1) as f64));
                    let ftype = match args.get(9) {
                        Some(v) if !matches!(v, Value::Undefined | Value::Null) => Value::String(Rc::from(self.value_to_string(v))),
                        // Flash's GradientGlow/GradientBevel default type is
                        // "inner" (as in playerglobal and the corpus output).
                        _ => Value::String(Rc::from("inner")),
                    };
                    self.heap.set_prop(id, Rc::from("type"), ftype);
                    self.heap.set_prop(id, Rc::from("knockout"), Value::Bool(args.get(10).map(|v| v.as_bool()).unwrap_or(false)));
                    return Ok(Value::Object(id));
                }
                "ColorMatrixFilter" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    // matrix == null -> identity; otherwise store a copy of
                    // the array (mutating the input later must not affect
                    // the filter; holes read as 0 in the conversion).
                    let matrix = match args.first() {
                        Some(Value::Object(a))
                            if self.heap.get(*a).map(|o| o.is_array).unwrap_or(false) =>
                        {
                            let len = self.array_length_of(*a);
                            let entries = self.array_own_entries(*a);
                            match self.new_array_with(Vec::new(), Some(len)) {
                                Value::Object(cid) => {
                                    for (i, v) in entries {
                                        self.array_set(cid, i, v);
                                    }
                                    Value::Object(cid)
                                }
                                other => other,
                            }
                        }
                        _ => {
                            let identity: [f64; 20] = [
                                1.0, 0.0, 0.0, 0.0, 0.0, //
                                0.0, 1.0, 0.0, 0.0, 0.0, //
                                0.0, 0.0, 1.0, 0.0, 0.0, //
                                0.0, 0.0, 0.0, 1.0, 0.0,
                            ];
                            self.new_array_with(
                                identity.iter().map(|&v| Value::Number(v)).collect(),
                                None,
                            )
                        }
                    };
                    self.heap.set_prop(id, Rc::from("matrix"), matrix);
                    return Ok(Value::Object(id));
                }
                "DisplacementMapFilter" => {
                    let num = |i: usize, d: f64| match args.get(i) {
                        Some(Value::Undefined) | Some(Value::Null) | None => d,
                        Some(v) => v.as_number(),
                    };
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    let map = match args.first() { Some(Value::Object(_)) => args[0].clone(), _ => Value::Null };
                    let point = match args.get(1) { Some(Value::Object(_)) => args[1].clone(), _ => Value::Null };
                    self.heap.set_prop(id, Rc::from("mapBitmap"), map);
                    self.heap.set_prop(id, Rc::from("mapPoint"), point);
                    for (name, v) in [
                        ("componentX", num(2, 0.0)),
                        ("componentY", num(3, 0.0)),
                        ("scaleX", num(4, 0.0)),
                        ("scaleY", num(5, 0.0)),
                        ("color", num(7, 0.0)),
                        ("alpha", num(8, 0.0)),
                    ] {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
                    }
                    let mode = match args.get(6) {
                        Some(v) if !matches!(v, Value::Undefined | Value::Null) => Value::String(Rc::from(self.value_to_string(v))),
                        _ => Value::String(Rc::from("wrap")),
                    };
                    self.heap.set_prop(id, Rc::from("mode"), mode);
                    return Ok(Value::Object(id));
                }
                "ShaderFilter" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(id, Rc::from("leftExtension"), Value::Number(0.0));
                    self.heap.set_prop(id, Rc::from("topExtension"), Value::Number(0.0));
                    self.heap.set_prop(id, Rc::from("rightExtension"), Value::Number(0.0));
                    self.heap.set_prop(id, Rc::from("bottomExtension"), Value::Number(0.0));
                    return Ok(Value::Object(id));
                }
                "ByteArray" => {
                    let enc = self
                        .heap
                        .lookup(class_obj, "defaultObjectEncoding")
                        .map(|v| v.as_uint32())
                        .unwrap_or(3);
                    let mut data = match args.first() {
                        Some(Value::Object(source)) => self
                            .heap
                            .get(*source)
                            .and_then(|o| o.bytearray.clone())
                            .unwrap_or_default(),
                        _ => crate::avm2_bytearray::ByteArrayData::new(),
                    };
                    data.position = 0;
                    data.object_encoding = enc;
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        bytearray: Some(data),
                        ..Default::default()
                    });
                    return Ok(Value::Object(id));
                }
                "BitmapData" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.init_bitmapdata_instance(id, &args, offset)?;
                    return Ok(Value::Object(id));
                }
                "Bitmap" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        display: Some(DisplayObject::default()),
                        ..Default::default()
                    });
                    self.init_bitmap_instance(id, &args, offset)?;
                    return Ok(Value::Object(id));
                }
                "GraphicsBitmapFill" => {
                    // AS3: GraphicsBitmapFill(bitmapData:BitmapData = null,
                    // matrix:Matrix = null, repeat:Boolean = true,
                    // smooth:Boolean = false)
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(
                        id,
                        Rc::from("bitmapData"),
                        args.first().cloned().unwrap_or(Value::Null),
                    );
                    self.heap.set_prop(
                        id,
                        Rc::from("matrix"),
                        args.get(1).cloned().unwrap_or(Value::Null),
                    );
                    let repeat = match args.get(2) {
                        None | Some(Value::Undefined) => true,
                        Some(v) => v.as_bool(),
                    };
                    let smooth = match args.get(3) {
                        None | Some(Value::Undefined) => false,
                        Some(v) => v.as_bool(),
                    };
                    self.heap.set_prop(id, Rc::from("repeat"), Value::Bool(repeat));
                    self.heap.set_prop(id, Rc::from("smooth"), Value::Bool(smooth));
                    return Ok(Value::Object(id));
                }
                "GraphicsTrianglePath" => {
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(
                        id,
                        Rc::from("vertices"),
                        args.first().cloned().unwrap_or(Value::Null),
                    );
                    self.heap.set_prop(
                        id,
                        Rc::from("indices"),
                        args.get(1).cloned().unwrap_or(Value::Null),
                    );
                    self.heap.set_prop(
                        id,
                        Rc::from("uvtData"),
                        args.get(2).cloned().unwrap_or(Value::Null),
                    );
                    let culling = match args.get(3) {
                        None | Some(Value::Undefined) => "none".to_string(),
                        Some(v) => self.value_to_string(v),
                    };
                    if !matches!(culling.as_str(), "none" | "positive" | "negative") {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.display::GraphicsTrianglePath()"),
                        });
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("Error$/throwError()"),
                        });
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2008: Parameter culling must be one of the accepted values.",
                            2008,
                        );
                        self.frames.pop();
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    self.heap.set_prop(
                        id,
                        Rc::from("culling"),
                        Value::String(Rc::from(culling)),
                    );
                    return Ok(Value::Object(id));
                }
                "GraphicsPath" => {
                    let winding = match args.get(2) {
                        None | Some(Value::Undefined) => "evenOdd".to_string(),
                        Some(v) => self.value_to_string(v),
                    };
                    if !matches!(winding.as_str(), "evenOdd" | "nonZero") {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.display::GraphicsPath()"),
                        });
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("Error$/throwError()"),
                        });
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2008: Parameter winding must be one of the accepted values.",
                            2008,
                        );
                        self.frames.pop();
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let id = self.heap.allocate(ScriptObject {
                        prototype: Some(proto),
                        ..Default::default()
                    });
                    self.heap.set_prop(
                        id,
                        Rc::from("commands"),
                        args.first().cloned().unwrap_or(Value::Null),
                    );
                    self.heap.set_prop(
                        id,
                        Rc::from("data"),
                        args.get(1).cloned().unwrap_or(Value::Null),
                    );
                    self.heap.set_prop(
                        id,
                        Rc::from("winding"),
                        Value::String(Rc::from(winding)),
                    );
                    return Ok(Value::Object(id));
                }
                "Function" => {
                    let id = self.heap.allocate(ScriptObject {
                        builtin: Some(BuiltinFn::Noop),
                        ..Default::default()
                    });
                    self.ensure_function_object(id, 0);
                    return Ok(Value::Object(id));
                }
                _ => {}
            }
        }
        let linked_bitmap_asset = if self.class_is_kind(ci, "Bitmap")
            || self.class_is_kind(ci, "BitmapData")
        {
            self.bitmap_asset_for_class(ci)
        } else {
            None
        };
        let inst = self.heap.allocate(ScriptObject {
            prototype: Some(proto),
            is_array: self.class_is_array(ci),
            is_dictionary: self.class_is_dictionary(ci),
            display: if self.class_is_display_object(ci) {
                Some(DisplayObject::default())
            } else {
                None
            },
            bitmap: if self.class_is_kind(ci, "Bitmap") {
                Some(BitmapObjState::default())
            } else {
                None
            },
            ..Default::default()
        });
        if self.class_is_kind(ci, "BitmapData") {
            self.bitmapdata_early_invalid.insert(inst);
        }
        // Builtin Rectangle has no script constructor body.  Initialize its
        // four fields for Rectangle subclasses as well; ConstructSuper does
        // not invoke the builtin constructor for these objects.
        if self.class_is_kind(ci, "Rectangle") {
            for (name, value) in [
                ("x", args.first()),
                ("y", args.get(1)),
                ("width", args.get(2)),
                ("height", args.get(3)),
            ] {
                let value = value.map(|v| v.as_number()).unwrap_or(0.0);
                self.heap.set_prop(inst, Rc::from(name), Value::Number(value));
            }
        }
        // ActionScript-created display objects carry the default instance
        // name `instanceN` unless the timeline supplies one (Ruffle
        // `set_default_instance_name`, consumed only when unnamed).
        if self.class_is_display_object(ci)
            && self.pending_child_placement.is_none()
            && self.pending_root_timeline.is_none()
        {
            if let Some(d) = self.heap.display_object_mut(inst) {
                if d.name.is_none() {
                    let name = format!("instance{}", self.instance_counter);
                    self.instance_counter = self.instance_counter.wrapping_add(1);
                    d.name = Some(Rc::from(name.as_str()));
                }
            }
        }
        if self.class_is_kind(ci, "XMLSocket") {
            self.init_xml_socket_instance(inst);
        }
        if self.class_is_kind(ci, "ShaderParameter") {
            self.heap.set_prop(inst, Rc::from("value"), Value::Null);
        }
        if self.class_is_kind(ci, "NetStream") {
            self.heap
                .set_prop(inst, Rc::from("client"), Value::Object(inst));
        }
        if self.class_is_kind(ci, "SoundChannel") {
            let st_proto = self.class_proto_obj("SoundTransform");
            let st = self.heap.allocate(ScriptObject {
                prototype: st_proto,
                ..Default::default()
            });
            self.sound_transform_init(st, 1.0, 0.0);
            self.heap
                .set_prop(inst, Rc::from("soundTransform"), Value::Object(st));
        }
        if !is_builtin {
            self.init_legacy_instance(abc, ci, inst, &args, offset)?;
        }
        if &*class_name == "ApplicationDomain" {
            let parent = match args.first() {
                Some(Value::Object(domain))
                    if self.application_domains.contains_key(domain) =>
                {
                    Some(*domain)
                }
                _ => None,
            };
            let parent_global = parent
                .and_then(|domain| self.domain_global_for(domain))
                .or(Some(self.global_scope));
            let global = self.heap.allocate(ScriptObject {
                prototype: parent_global,
                ..Default::default()
            });
            self.application_domains.insert(
                inst,
                ApplicationDomainState {
                    parent,
                    global: Some(global),
                    ..Default::default()
                },
            );
        }
        if self.pending_root_timeline.is_some() && !self.pending_child_root {
            self.init_root_loader_info(inst);
        }
        if self.pending_child_root {
            if let Some(info) = self.pending_loader_info {
                self.heap
                    .set_prop(inst, Rc::from("loaderInfo"), Value::Object(info));
            }
        }
        if self.class_is_kind(ci, "TextField") {
            if let Some(state) = self.heap.display_object_mut(inst) {
                state.bounds = (0.0, 0.0, 100.0, 100.0);
                state.rect_bounds = state.bounds;
                state.bounds_valid = true;
                state.rect_bounds_valid = true;
            }
        }
        if let Some(asset) = linked_bitmap_asset {
            if self.class_is_kind(ci, "BitmapData") {
                let bd = crate::avm2_bitmapdata::BitmapData::from_argb_pixels(
                    asset.width as u32,
                    asset.height as u32,
                    true,
                    asset.pixels.clone(),
                )
                .ok();
                if let Some(o) = self.heap.get_mut(inst) {
                    o.bitmap_data = bd;
                }
            } else {
                let did = self.alloc_bitmap_data_object(&asset);
                let (bw, bh) = self.bitmap_data_dims(did);
                if let Some(o) = self.heap.get_mut(inst) {
                    if let Some(b) = o.bitmap.as_mut() {
                        b.bitmap_data = Some(did);
                        b.width = bw;
                        b.height = bh;
                    }
                }
            }
        }
        self.layout_instance_slots(abc, ci, inst);
        if let Some(char_id) = self.lookup_class_timeline_id(&class_name) {
            let embedded = self.embedded_bytearray_for_id(char_id);
            if self.class_is_kind(ci, "ByteArray") && embedded.is_none() {
                // Ruffle's byte_array_allocator: a ByteArray subclass with a
                // SymbolClass binding must resolve that binding to BinaryData.
                // A missing character is invalid SWF data, not an empty array.
                let url = self.root_loader_url.clone();
                let err = self.new_error_obj(
                    "Error",
                    &format!("Error #2136: The SWF file {url} contains invalid data."),
                    2136,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            if let Some(bytes) = embedded {
                if let Some(o) = self.heap.get_mut(inst) {
                    o.bytearray = Some(crate::avm2_bytearray::ByteArrayData {
                        bytes: bytes.as_ref().clone(),
                        position: 0,
                        endian: crate::avm2_bytearray::Endian::BigEndian,
                        object_encoding: 3,
                    });
                }
            }
        }
        if self.class_is_kind(ci, "ByteArray")
            && self.heap.get(inst).map(|o| o.bytearray.is_none()).unwrap_or(false)
        {
            // Unlinked ByteArray subclasses still have a valid, empty
            // native buffer before their constructor body (and therefore
            // objectEncoding is available before super()). Bound subclasses
            // keep the embedded payload installed above.
            let enc = self
                .heap
                .lookup(class_obj, "defaultObjectEncoding")
                .map(|v| v.as_uint32())
                .unwrap_or(3);
            if let Some(o) = self.heap.get_mut(inst) {
                o.bytearray = Some(crate::avm2_bytearray::ByteArrayData {
                    bytes: Vec::new(),
                    position: 0,
                    endian: crate::avm2_bytearray::Endian::BigEndian,
                    object_encoding: enc,
                });
            }
        }
        if self.class_is_kind(ci, "Sound") {
            // Sound's native counters exist from allocation onward. Embedded
            // sound data is published by super(), not before it.
            self.heap.set_prop(inst, Rc::from("bytesLoaded"), Value::Number(0.0));
            self.heap.set_prop(inst, Rc::from("bytesTotal"), Value::Number(0.0));
        }
        if !is_builtin && self.class_is_error(ci) {
            let stack = self.capture_stack_trace();
            if let Some(o) = self.heap.get_mut(inst) {
                o.captured_stack = Some(stack);
            }
        }
        if is_builtin && &*class_name == "ElementFormat" {
            let font_description = match args.first() {
                Some(Value::Object(id)) => *id,
                _ => {
                    let prototype = self.class_proto_obj("FontDescription");
                    self.heap.allocate(ScriptObject {
                        prototype,
                        ..Default::default()
                    })
                }
            };
            self.heap.set_prop(
                inst,
                Rc::from("fontDescription"),
                Value::Object(font_description),
            );
        }
        if is_builtin && &*class_name == "Scene" {
            let name = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
            let labels = args.get(1).cloned().unwrap_or(Value::Null);
            let num_frames = args.get(2).map(|v| v.as_number()).unwrap_or(0.0);
            self.heap.set_prop(inst, Rc::from("name"), Value::String(Rc::from(name)));
            self.heap.set_prop(inst, Rc::from("labels"), labels);
            self.heap.set_prop(inst, Rc::from("numFrames"), Value::Number(num_frames));
        }
        if is_builtin && &*class_name == "SpaceJustifier" {
            let string_arg = |index: usize, default: &str, vm: &Self| match args.get(index) {
                None | Some(Value::Undefined) => default.to_string(),
                Some(v) => vm.value_to_string(v),
            };
            let locale = string_arg(0, "en", self);
            let line_justification = string_arg(1, "unjustified", self);
            let letter_spacing = args.get(2).map(|v| v.as_bool()).unwrap_or(false);
            let number_arg = |index: usize, default: f64| {
                args.get(index).map(|v| v.as_number()).unwrap_or(default)
            };
            for (name, value) in [
                ("locale", Value::String(Rc::from(locale))),
                ("lineJustification", Value::String(Rc::from(line_justification))),
                ("letterSpacing", Value::Bool(letter_spacing)),
                ("minimumSpacing", Value::Number(number_arg(3, 0.5))),
                ("optimumSpacing", Value::Number(number_arg(4, 1.0))),
                ("maximumSpacing", Value::Number(number_arg(5, 1.5))),
            ] {
                self.heap.set_prop(inst, Rc::from(name), value);
            }
        }
        if is_builtin && matches!(&*class_name, "FrameLabel" | "CurrencyParseResult") {
            if &*class_name == "FrameLabel" {
                let name = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                let frame = args.get(1).map(|v| v.as_number()).unwrap_or(0.0);
                self.heap.set_prop(inst, Rc::from("name"), Value::String(Rc::from(name)));
                self.heap.set_prop(inst, Rc::from("frame"), Value::Number(frame));
            } else {
                let value = args.first().map(|v| v.as_number()).unwrap_or(f64::NAN);
                let symbol = match args.get(1) {
                    None | Some(Value::Undefined) => String::new(),
                    Some(v) => self.value_to_string(v),
                };
                self.heap.set_prop(inst, Rc::from("value"), Value::Number(value));
                self.heap
                    .set_prop(inst, Rc::from("currencyString"), Value::String(Rc::from(symbol)));
            }
        }
        // Timeline TextFields need the common placement/text initialization
        // path even though their built-in constructor has no script body.
        if is_builtin
            && !(self.class_is_kind(ci, "TextField") && self.pending_child_placement.is_some())
        {
            if &*class_name == "Dictionary" {
                let weak = args.first().map(|v| v.as_bool()).unwrap_or(false);
                if let Some(o) = self.heap.get_mut(inst) {
                    o.dict_weak_keys = weak;
                }
            }
            if &*class_name == "ContextMenu" {
                let builtins_proto = self.class_proto_obj("ContextMenuBuiltInItems");
                let builtins = self.heap.allocate(ScriptObject {
                    prototype: builtins_proto,
                    ..Default::default()
                });
                for field in [
                    "forwardAndBack", "loop", "play", "print", "quality", "rewind",
                    "save", "zoom",
                ] {
                    self.heap.set_prop(builtins, Rc::from(field), Value::Bool(true));
                }
                let custom_items = self.new_array_with(Vec::new(), None);
                let clipboard_proto = self.class_proto_obj("ContextMenuClipboardItems");
                let clipboard = self.heap.allocate(ScriptObject {
                    prototype: clipboard_proto,
                    ..Default::default()
                });
                for field in [
                    "cut", "copy", "paste", "selectAll", "clear", "delete",
                ] {
                    self.heap.set_prop(clipboard, Rc::from(field), Value::Bool(true));
                }
                self.heap
                    .set_prop(inst, Rc::from("builtInItems"), Value::Object(builtins));
                self.heap
                    .set_prop(inst, Rc::from("customItems"), custom_items);
                self.heap
                    .set_prop(inst, Rc::from("clipboardItems"), Value::Object(clipboard));
                self.heap
                    .set_prop(inst, Rc::from("clipboardMenu"), Value::Bool(false));
            }
            if &*class_name == "ContextMenuItem" {
                let caption = args
                    .first()
                    .map(|v| self.value_to_string(v))
                    .unwrap_or_default();
                let separator_before = args.get(1).map(|v| v.as_bool()).unwrap_or(false);
                let enabled = args.get(2).map(|v| v.as_bool()).unwrap_or(true);
                let visible = args.get(3).map(|v| v.as_bool()).unwrap_or(true);
                self.heap.set_prop(
                    inst,
                    Rc::from("caption"),
                    Value::String(Rc::from(caption)),
                );
                self.heap.set_prop(
                    inst,
                    Rc::from("separatorBefore"),
                    Value::Bool(separator_before),
                );
                self.heap
                    .set_prop(inst, Rc::from("enabled"), Value::Bool(enabled));
                self.heap
                    .set_prop(inst, Rc::from("visible"), Value::Bool(visible));
                self.heap.set_prop(inst, Rc::from("data"), Value::Null);
            }
            if &*class_name == "Array" {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("Array()"),
                });
                let r = self.init_array_instance(abc, inst, &args, offset);
                self.frames.pop();
                r?;
            } else if self.class_is_error(ci) {
                let stack = self.capture_stack_trace();
                if let Some(o) = self.heap.get_mut(inst) {
                    o.captured_stack = Some(stack);
                }
                let msg = match args.first() {
                    None | Some(Value::Undefined) => String::new(),
                    Some(v) => self.value_to_string(v),
                };
                let id = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                // Flash subclasses that explicitly assign `this.name =
                // prototype.name` in their constructor keep their own name;
                // the older flash.errors subclasses leave `Error` (set by
                // the base Error constructor).
                let sets_own_name = matches!(
                    &*class_name,
                    "Error"
                        | "ArgumentError"
                        | "DefinitionError"
                        | "EvalError"
                        | "RangeError"
                        | "ReferenceError"
                        | "SecurityError"
                        | "SyntaxError"
                        | "TypeError"
                        | "URIError"
                        | "VerifyError"
                        | "UninitializedError"
                );
                let name = if sets_own_name {
                    self.heap
                        .lookup(proto, "name")
                        .map(|v| self.value_to_string(&v))
                        .unwrap_or_else(|| class_name.to_string())
                } else {
                    "Error".to_string()
                };
                self.heap.set_prop(inst, Rc::from("message"), Value::String(Rc::from(msg)));
                self.heap.set_prop(inst, Rc::from("name"), Value::String(Rc::from(name)));
                self.heap.set_prop(inst, Rc::from("errorID"), Value::Number(id as f64));
                if &*class_name == "DRMManagerError" {
                    let sub = args.get(2).map(|v| v.as_int32()).unwrap_or(0);
                    self.heap.set_prop(inst, Rc::from("subErrorID"), Value::Number(sub as f64));
                }
            } else if &*class_name == "EventDispatcher" {
                // EventDispatcher(target): the constructor argument is the
                // real event target for dispatches through this instance
                // (movieclip_dispatchevent_target).
                if let Some(v @ Value::Object(_)) = args.first().cloned() {
                    self.heap.set_prop(inst, Rc::from("__ed_target"), v);
                }
            } else if self.class_is_event(ci) {
                self.init_event_props(inst, &args);
                if &*class_name == "NetFilterEvent" {
                    // flash.events.NetFilterEvent(type, bubbles, cancelable,
                    // header:ByteArray, data:ByteArray).
                    let hv = args.get(3).cloned().unwrap_or(Value::Null);
                    let dv = args.get(4).cloned().unwrap_or(Value::Null);
                    self.heap.set_prop(inst, Rc::from("header"), hv);
                    self.heap.set_prop(inst, Rc::from("data"), dv);
                }
            } else if &*class_name == "Loader" {
                self.init_loader_instance(inst);
            } else if &*class_name == "URLLoader" {
                if matches!(args.first(), Some(Value::Object(_))) {
                    self.url_loader_load(abc, inst, &args, offset)?;
                }
            } else if &*class_name == "PerspectiveProjection" {
                self.init_perspective_projection(inst);
            } else if &*class_name == "URLVariables" {
                match args.first() {
                    None | Some(Value::Undefined) | Some(Value::Null) => {}
                    Some(v) => {
                        let text = self.value_to_string(v);
                        self.url_variables_decode_into(inst, &text);
                    }
                }
            } else if &*class_name == "URLStream" {
                self.init_url_stream_instance(inst);
            } else if &*class_name == "SoundTransform" {
                let volume = match args.first() {
                    None | Some(Value::Undefined) => 1.0,
                    Some(v) => v.as_number(),
                };
                let pan = match args.get(1) {
                    None | Some(Value::Undefined) => 0.0,
                    Some(v) => v.as_number(),
                };
                self.sound_transform_init(inst, volume, pan);
            } else if &*class_name == "JPEGLoaderContext" {
                let check_policy = args.first().map(|v| v.as_bool()).unwrap_or(false);
                let deblocking = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                self.heap.set_prop(inst, Rc::from("checkPolicyFile"), Value::Bool(check_policy));
                self.heap.set_prop(inst, Rc::from("deblockingFilter"), Value::Number(deblocking as f64));
                self.heap.set_prop(inst, Rc::from("applicationDomain"), Value::Null);
            } else if &*class_name == "LoaderContext" {
                if let Some(value) = args.first() {
                    self.heap.set_prop(inst, Rc::from("securityDomain"), value.clone());
                }
                if let Some(value) = args.get(1) {
                    self.heap.set_prop(inst, Rc::from("applicationDomain"), value.clone());
                } else {
                    self.heap.set_prop(inst, Rc::from("applicationDomain"), Value::Null);
                }
            }
            // The builtin path returns before the general timeline
            // placement block below; a button's state children are built
            // here and must observe the button already parented/named
            // (`root` walks the parent chain, simplebutton_childprops).
            if self.class_is_kind(ci, "SimpleButton") {
                self.apply_pending_timeline_placement(inst, ci);
            }
            if self.class_is_kind(ci, "SimpleButton") {
                let char_id = self
                    .pending_ctor_bookkeeping
                    .as_ref()
                    .and_then(|c| c.char_id);
                self.init_simple_button_instance(inst, ci, char_id)?;
            }
            return Ok(Value::Object(inst));
        }
        // User-defined Loader subclasses (notably mx.core::FlexLoader) do
        // not pass through the builtin Loader constructor branch above.
        // Initialize their LoaderInfo before the script constructor runs so
        // SWFLoader can register contentLoaderInfo event handlers.
        if !is_builtin && self.class_is_kind(ci, "Loader") {
            self.init_loader_instance(inst);
        }
        let class_abc = self
            .abcs
            .get(self.classes[ci].abc_id as usize)
            .cloned()
            .unwrap_or_else(|| Rc::new(abc.clone()));
        let has_body = class_abc.method_bodies.iter().any(|b| b.method == ctor);
        // Timeline placements commit their identity before the constructor
        // runs: a goto issued from a constructor re-enters timeline sync and
        // must see this child as an existing placement.
        let mut placement_char_id: Option<u16> = None;
        if let Some(bk) = self.pending_ctor_bookkeeping.take() {
            placement_char_id = bk.char_id;
            self.timeline_objs.insert(bk.so_id, inst);
            self.timeline_so_of.insert(inst, bk.so_id);
            self.timeline_char_of.insert(inst, bk.char_id);
            self.timeline_uid_of.insert(inst, bk.uid);
            if let Some(d) = self.heap.display_object_mut(inst) {
                // Depth is part of the reuse identity (the fallback match
                // compares depths); commit it alongside the maps.
                d.depth = bk.depth;
            }
            let kids = self.timeline_children_of.entry(bk.parent).or_default();
            if !kids.contains(&inst) {
                kids.push(inst);
            }
            self.timeline_depth_lists
                .entry(bk.parent)
                .or_default()
                .insert(bk.depth, inst);
        }
        // Keep the timeline text payload while placing the child. It is
        // applied after TextField's built-in state exists, but before the
        // linked constructor body runs.
        let pending_timeline_text = self.pending_child_placement.as_ref().map(|(_, _, _, text, html)| {
            (text.clone(), html.clone())
        });
        // Timeline children are placed (named, parented, subtree constructed)
        // before their constructor body runs, so `this.name` / `this.parent` /
        // nested children are visible in constructors (Ruffle places children
        // on the render list before constructing their AVM2 side).
        self.apply_pending_timeline_placement(inst, ci);
        let is_root_timeline = self.pending_root_timeline.is_some();
        let attach_char = match self.pending_symbol_timeline.take() {
            Some(cid) => Some(cid),
            None if !is_root_timeline && self.constructing_timeline_child == 0 => {
                self.lookup_class_timeline_id(&class_name)
            }
            None => None,
        };
        if let Some(cid) = attach_char {
            if self.symbol_timeline_for(cid).is_some() {
                self.attach_symbol_timeline(inst, cid)?;
            }
        }
        if is_root_timeline && self.pending_child_root {
            // The loaded document root is not in the dictionary's SymbolClass
            // map.  Install its reserved root definition before running the
            // constructor so label gotos have the same metadata as a main root.
            const LOADED_ROOT_DEF_ID: u16 = 0xFFFF;
            if let Some(def) = self.symbol_timeline_for(LOADED_ROOT_DEF_ID) {
                let total = def.frames.len() as i32;
                self.obj_timelines.insert(
                    inst,
                    ObjTimelineState {
                        char_id: LOADED_ROOT_DEF_ID,
                        current_frame: 1,
                        so_map: HashMap::new(),
                    },
                );
                self.frame_info.insert(
                    inst,
                    TimelineFrameInfo {
                        current_frame: 1,
                        total_frames: total,
                        playing: true,
                    },
                );
            }
        }
        if let Some(specs) = self.pending_root_timeline.take() {
            // Install frame-0 timeline children and refresh their instance
            // slots before the document constructor body runs; Flash exposes
            // named timeline children as soon as the constructor starts.
            let is_loaded_child = self.pending_child_root;
            if !is_loaded_child {
                self.root_obj = Some(inst);
            }
            if let Some(d) = self.heap.display_object_mut(inst) {
                if !is_loaded_child {
                    d.root_self = true;
                    d.stage = self.stage_obj;
                }
                d.instantiated_by_timeline = true;
                if d.name.is_none() {
                    d.name = Some(Rc::from("root1"));
                }
            }
            if !is_loaded_child {
                self.attach_root_to_stage(inst);
            }
            self.defer_timeline_children(inst, &specs);
        }
        if pending_timeline_text.is_some() && self.class_is_kind(ci, "TextField") {
            // A SymbolClass-linked TextField subclass must see the SWF's
            // initial text from its own constructor. Ordinary `new MyText()`
            // calls have no pending placement and therefore still start with
            // an empty field.
            self.init_text_instance(abc, class_id, inst, &args, offset)?;
            let (initial_text, initial_html) = pending_timeline_text.unwrap();
            if let Some(html) = initial_html {
                self.text_field_set_html(inst, html);
            } else {
                if let Some(text) = initial_text {
                    self.heap.set_prop(
                        inst,
                        Rc::from("text"),
                        Value::String(Rc::from(text)),
                    );
                }
                self.text_field_reset_spans(inst);
            }
        }
        if self.class_is_kind(ci, "SimpleButton") {
            self.init_simple_button_instance(inst, ci, placement_char_id)?;
        }
        if has_body {
            if self.constructing_timeline_child > 0 {
                // Defer the constructor body until the enclosing
                // `sync_timeline_children` has placed every sibling, so
                // `instanceN` allocation and `numChildren` inside the
                // body match Ruffle's place-then-construct order.
                self.deferred_timeline_ctors.push(DeferredTimelineCtor {
                    inst,
                    class_abc,
                    ctor,
                    class_obj,
                });
            } else {
                self.cur_class.push(class_obj);
                let r = self.call_method(&class_abc, ctor, Value::Object(inst), args);
                self.cur_class.pop();
                r?;
            }
        }
        // Constructors without a super call still need their timeline
        // children before the object is returned to ActionScript. A timeline
        // child whose body is deferred by the outer placement sync must keep
        // its reserve until that body reaches ConstructSuper.
        if !has_body || self.constructing_timeline_child == 0 {
            self.construct_deferred_timeline_children(inst)?;
        }
        Ok(Value::Object(inst))
    }

    /// Apply a timeline placement's name/parent/linkage to a freshly
    /// allocated instance: children are placed (named, parented) before
    /// their constructor body runs, so `this.name` / `this.parent` /
    /// `parent.<name>` and nested children are visible in constructors.
    fn apply_pending_timeline_placement(&mut self, inst: ObjId, ci: usize) {
        if let Some((parent, name, children, _, _)) = self.pending_child_placement.take() {
            if let Some(d) = self.heap.display_object_mut(inst) {
                d.name = Some(name.clone());
                d.parent = Some(parent);
                d.instantiated_by_timeline = true;
            }
            // Ruffle's button path exposes the un-constructed object through
            // `parent.<name>` before its states and constructor run
            // (`set_on_parent_field` in `construct_avm2`), so the state
            // clips' constructors observe the assignment.
            if self.class_is_kind(ci, "SimpleButton") {
                self.heap.set_prop(parent, name, Value::Object(inst));
            }
            // Flash places the child on the display list before its
            // constructor runs, so `parent.numChildren` / `addChildAt`
            // inside the constructor see this child (construct_frame_list).
            // `sync_timeline_children`'s later `link_child` is idempotent.
            if let Some(d) = self.heap.display_object_mut(parent) {
                d.link_child(inst);
            }
            // When a VM timeline attaches below, it syncs frame 1 from
            // the symbol template itself; pre-syncing the walk snapshot
            // here would construct the same children twice under two
            // identity spaces. Otherwise reserve the placements now and
            // construct their AVM2 objects from ConstructSuper.
            if !children.is_empty() && self.pending_symbol_timeline.is_none() {
                self.defer_timeline_children(inst, &children);
            }
        }
    }

    /// Look up a property on the superclass prototype of the class currently
    /// executing (CallSuper / CallSuperVoid).
    /// The callee for a super CALL: the super's method value — or, for a
    /// getter name (`super.getter()` in AS3 invokes the getter and then
    /// calls the returned function, mirroring CallProperty-on-getter), the
    /// getter's result (corpus `class_supercalls_errors`).
    fn super_call_callee(
        &mut self,
        abc: &abc::AbcFile,
        base: &Value,
        name: &str,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let f = self.super_lookup(name).unwrap_or(Value::Undefined);
        if !matches!(f, Value::Undefined) {
            return Ok(f);
        }
        if let Value::Object(id) = base {
            if let Some(proto) = self.executing_super_proto_of(*id) {
                if let Some(getter) = self.lookup_accessor_from(proto, name, true) {
                    return self
                        .call_value(abc, getter, base.clone(), Vec::new(), offset);
                }
            }
            // `super.fnSlot()` calls the function stored in the
            // superclass's slot/property (corpus
            // `class_supercalls_mismatched`: a var holding a closure).
            let stored = self
                .heap
                .get(*id)
                .and_then(|o| {
                    o.slot_names
                        .iter()
                        .position(|n| &**n == name)
                        .and_then(|i| o.slots.get(i).cloned())
                        .or_else(|| {
                            o.props
                                .iter()
                                .find(|(k, _)| &**k == name)
                                .map(|(_, v)| v.clone())
                        })
                });
            if let Some(v) = stored {
                if self.is_callable_value(&v) {
                    return Ok(v);
                }
            }
        }
        // Ruffle raises #1070 for a missing super method on real classes;
        // playerglobal stub supers legitimately lack many methods, so those
        // stay a no-op (the long-standing Flex workaround).
        let super_info = self
            .cur_class
            .last()
            .and_then(|c| self.class_idx_by_obj.get(c).copied())
            .and_then(|ci| self.classes[ci].super_idx)
            .map(|si| (self.classes[si].is_builtin, self.classes[si].name.to_string()));
        if let Some((false, cls_name)) = super_info {
            let err = self.new_error_obj(
                "TypeError",
                &format!("Error #1070: Method {name} not found on {cls_name}."),
                1070,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        }
        Ok(Value::Undefined)
    }

    fn super_lookup(&self, name: &str) -> Option<Value> {
        let proto = match self.cur_class.last() {
            Some(&cur) => {
                let ci = *self.class_idx_by_obj.get(&cur)?;
                let si = self.classes[ci].super_idx?;
                self.classes[si].proto_obj
            }
            // Script initializers have no class context; avmplus resolves
            // their `super` calls against Object (corpus `supercalls_weird`:
            // `super.hasOwnProperty(...)` in a script init).
            None => {
                let oci = *self.class_by_name.get("Object")?;
                self.classes[oci].proto_obj
            }
        };
        self.heap.lookup(proto, name)
    }

    /// Ruffle `op_get_super`/`op_set_super`/`op_call_super`: the super-op
    /// receiver must coerce to the current class's bound superclass before
    /// the super member is resolved — a mismatched base is TypeError #1034
    /// and never runs the target member (corpus `supercalls_coerce`). Null
    /// receivers pass through so the later null check still yields #1009.
    fn coerce_super_receiver(
        &mut self,
        abc: &abc::AbcFile,
        base: Value,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        // Class-object receivers pass the check: avmplus's weird super
        // calls on class objects (supercalls_weird) do not coerce even
        // though the bound superclass is unrelated.
        if matches!(&base, Value::Object(id) if self.class_idx_by_obj.contains_key(id)) {
            return Ok(base);
        }
        let super_ci = self
            .cur_class
            .last()
            .and_then(|c| self.class_idx_by_obj.get(c).copied())
            .and_then(|ci| self.classes[ci].super_idx);
        match super_ci {
            Some(si) => {
                if matches!(base, Value::Null | Value::Undefined) {
                    return Ok(base);
                }
                if self.value_matches_class_obj(&base, si) {
                    return Ok(base);
                }
                let sn = self.classes[si].name.to_string();
                Err(self.type_coercion_error(&base, &sn, offset))
            }
            None => Ok(base),
        }
    }

    /// The class object whose trait defines `(abc_id, method)`, cached.
    /// Script functions return `None`. Used to keep `cur_class` correct
    /// during ordinary instance-method calls (super resolution).
    fn method_owner_class(&mut self, abc: &abc::AbcFile, method: u32) -> Option<ObjId> {
        let abc_id = self.abc_id_for(abc);
        if let Some(hit) = self.method_class_cache.get(&(abc_id, method)) {
            return *hit;
        }
        let mut owner = None;
        for ci in 0..self.classes.len() {
            let c = &self.classes[ci];
            if c.abc_id != abc_id {
                continue;
            }
            if c.ctor == method || c.cinit == method {
                owner = Some(c.class_obj);
                break;
            }
            let hit = c.instance_traits.iter().chain(c.class_traits.iter()).any(|tr| {
                matches!(
                    tr.kind,
                    abc::TraitKind::Method { method: m, .. }
                        | abc::TraitKind::Function { function: m, .. }
                        | abc::TraitKind::Getter { method: m, .. }
                        | abc::TraitKind::Setter { method: m, .. }
                        if m == method
                )
            });
            if hit {
                owner = Some(c.class_obj);
                break;
            }
        }
        self.method_class_cache.insert((abc_id, method), owner);
        owner
    }

    /// The superclass prototype of the class that owns instance `id`.
    fn super_proto_of(&self, id: ObjId) -> Option<ObjId> {
        let ci = self.class_idx_for_instance(id)?;
        let si = self.classes[ci].super_idx?;
        Some(self.classes[si].proto_obj)
    }

    /// Superclass prototype for `GetSuper`/`SetSuper`: AVM2 resolves these
    /// against the class that defined the currently executing method, not the
    /// receiver's dynamic class (so an inherited getter calling `super` does
    /// not re-enter itself on a subclass instance).
    fn executing_super_proto_of(&self, id: ObjId) -> Option<ObjId> {
        if let Some(&cur) = self.cur_class.last() {
            if let Some(&ci) = self.class_idx_by_obj.get(&cur) {
                if let Some(si) = self.classes[ci].super_idx {
                    return Some(self.classes[si].proto_obj);
                }
            }
        }
        self.super_proto_of(id)
    }

    /// `Class.length`: the class constructor's declared parameter count,
    /// with Flash's fixed arities for builtin natives.
    fn class_object_length(&self, class_obj: ObjId) -> u32 {
        let Some(&ci) = self.class_idx_by_obj.get(&class_obj) else {
            return 1;
        };
        let c = &self.classes[ci];
        match &*c.name {
            "Date" => 7,
            "Namespace" => 2,
            _ if c.is_builtin => 1,
            _ => self
                .abcs
                .get(c.abc_id as usize)
                .and_then(|abc| abc.methods.get(c.ctor as usize))
                .map(|m| m.param_count)
                .unwrap_or(0),
        }
    }

    /// VerifyError #1001 when a class (or a superclass) declares an
    /// interface it does not fully implement.
    fn interface_unimplemented_error(&mut self, ci: usize, offset: usize) -> Option<Avm2Error> {
        let mut names: Vec<Rc<str>> = Vec::new();
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let c = cur?;
            names.extend(self.classes[c].interfaces.iter().cloned());
            cur = self.classes[c].super_idx;
        }
        for iname in names {
            let Some(&ici) = self.class_by_name.get(&iname) else {
                continue;
            };
            let iabc = self.abcs.get(self.classes[ici].abc_id as usize)?.clone();
            let mut missing: Option<String> = None;
            for tr in self.classes[ici].instance_traits.iter() {
                if !matches!(
                    tr.kind,
                    abc::TraitKind::Method { .. }
                        | abc::TraitKind::Function { .. }
                        | abc::TraitKind::Getter { .. }
                        | abc::TraitKind::Setter { .. }
                ) {
                    continue;
                }
                let Some(tname) = multiname_name(&iabc, tr.name).filter(|n| !n.is_empty()) else {
                    continue;
                };
                // Implemented when any class in the chain declares a method,
                // getter or setter with the same name.
                let mut ok = false;
                let mut cc = Some(ci);
                for _ in 0..MAX_PROTO_DEPTH {
                    let Some(k) = cc else { break };
                    if let Some(cabc) = self.abcs.get(self.classes[k].abc_id as usize) {
                        if self.classes[k].instance_traits.iter().any(|t| {
                            matches!(
                                t.kind,
                                abc::TraitKind::Method { .. }
                                    | abc::TraitKind::Function { .. }
                                    | abc::TraitKind::Getter { .. }
                                    | abc::TraitKind::Setter { .. }
                            ) && multiname_name(cabc, t.name).as_deref() == Some(&*tname)
                        }) {
                            ok = true;
                            break;
                        }
                    }
                    cc = self.classes[k].super_idx;
                }
                if !ok {
                    missing = Some(tname);
                    break;
                }
            }
            if let Some(tname) = missing {
                let err = self.new_error_obj(
                    "VerifyError",
                    &format!("Error #1001: The method {tname}() is not implemented."),
                    1001,
                );
                return Some(Avm2Error::Threw { value: err, offset });
            }
        }
        None
    }

    fn class_idx_for_instance(&self, id: ObjId) -> Option<usize> {
        if let Some(&ci) = self.class_idx_by_proto.get(&id) {
            return Some(ci);
        }
        let mut cur = self.heap.get(id)?.prototype;
        for _ in 0..MAX_PROTO_DEPTH {
            let p = cur?;
            if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                return Some(ci);
            }
            cur = self.heap.get(p)?.prototype;
        }
        None
    }

    fn object_is_application_domain(&self, id: ObjId) -> bool {
        let Some(mut ci) = self.class_idx_for_instance(id) else {
            return false;
        };
        for _ in 0..MAX_PROTO_DEPTH {
            if &*self.classes[ci].name == "ApplicationDomain" {
                return true;
            }
            let Some(si) = self.classes[ci].super_idx else {
                break;
            };
            ci = si;
        }
        false
    }

    fn current_application_domain(&self) -> Option<ObjId> {
        let ci = *self.class_by_name.get("ApplicationDomain")?;
        let class_obj = self.classes[ci].class_obj;
        match self.heap.lookup(class_obj, "currentDomain") {
            Some(Value::Object(id)) => Some(id),
            _ => None,
        }
    }

    fn accessibility_override_error(
        &mut self,
        method: &str,
        code: i32,
        offset: usize,
    ) -> Avm2Error {
        let frame = match method {
            "get_accRole" => {
                "flash.accessibility::AccessibilityImplementation/get_accRole()"
            }
            _ => "flash.accessibility::AccessibilityImplementation/get_accState()",
        };
        let message = format!(
            "Error #{code}: AccessibilityImplementation.{method}() must be overridden from its default."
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
        let err = self.new_error_obj("Error", &message, code);
        self.frames.pop();
        self.frames.pop();
        Avm2Error::Threw { value: err, offset }
    }

    fn domain_memory_length_error(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj("Error", "Error #1504: End of file.", 1504);
        Avm2Error::Threw { value: err, offset }
    }

    fn ensure_default_domain_memory(&mut self, domain: ObjId) -> ObjId {
        if let Some(&memory) = self.default_domain_memory.get(&domain) {
            return memory;
        }
        let prototype = self
            .class_by_name
            .get("ByteArray")
            .map(|&ci| self.classes[ci].proto_obj);
        let memory = self.heap.allocate(ScriptObject {
            prototype,
            bytearray: Some(crate::avm2_bytearray::ByteArrayData::from_bytes(vec![0; 1024])),
            ..Default::default()
        });
        self.default_domain_memory.insert(domain, memory);
        memory
    }

    fn domain_memory_location(
        &mut self,
        address: i32,
        width: usize,
        offset: usize,
    ) -> Result<(ObjId, usize), Avm2Error> {
        let Some(domain) = self.current_application_domain() else {
            return Err(self.domain_memory_range_error(offset));
        };
        let memory = match self.domain_memory.get(&domain).copied() {
            Some(memory) => memory,
            None => self.ensure_default_domain_memory(domain),
        };
        let len = self
            .heap
            .get(memory)
            .and_then(|o| o.bytearray.as_ref())
            .map(|ba| ba.length())
            .unwrap_or(0);
        let valid = address >= 0
            && (address as usize)
                .checked_add(width)
                .map(|end| end <= len)
                .unwrap_or(false);
        if !valid {
            return Err(self.domain_memory_range_error(offset));
        }
        Ok((memory, address as usize))
    }

    fn domain_memory_read_array<const N: usize>(
        &mut self,
        address: i32,
        offset: usize,
    ) -> Result<[u8; N], Avm2Error> {
        let (memory, start) = self.domain_memory_location(address, N, offset)?;
        let Some(ba) = self
            .heap
            .get(memory)
            .and_then(|o| o.bytearray.as_ref())
        else {
            return Err(Avm2Error::InvalidIndex {
                what: "domain memory",
                index: memory.0,
                offset,
            });
        };
        let mut out = [0u8; N];
        out.copy_from_slice(&ba.bytes[start..start + N]);
        Ok(out)
    }

    fn domain_memory_write_array<const N: usize>(
        &mut self,
        address: i32,
        data: [u8; N],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let (memory, start) = self.domain_memory_location(address, N, offset)?;
        let Some(ba) = self
            .heap
            .get_mut(memory)
            .and_then(|o| o.bytearray.as_mut())
        else {
            return Err(Avm2Error::InvalidIndex {
                what: "domain memory",
                index: memory.0,
                offset,
            });
        };
        ba.bytes[start..start + N].copy_from_slice(&data);
        Ok(())
    }

    fn domain_memory_range_error(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "RangeError",
            "Error #1506: The specified range is invalid.",
            1506,
        );
        Avm2Error::Threw { value: err, offset }
    }

    /// `avm2.intrinsics.memory.casi32`: little-endian 32-bit compare-and-swap
    /// on the current ApplicationDomain's ByteArray. The address is a byte
    /// offset and must be four-byte aligned and fully inside the buffer.
    fn domain_memory_casi32(&mut self, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        let address = args.first().map(Value::as_int32).unwrap_or(0);
        let expected = args.get(1).map(Value::as_int32).unwrap_or(0);
        let update = args.get(2).map(Value::as_int32).unwrap_or(0);
        if address & 3 != 0 {
            return Err(self.domain_memory_range_error(offset));
        }
        let old = i32::from_le_bytes(self.domain_memory_read_array::<4>(address, offset)?);
        if old == expected {
            self.domain_memory_write_array(address, update.to_le_bytes(), offset)?;
        }
        Ok(Value::Number(f64::from(old)))
    }

    /// Resolve a name against the superclass prototype of `id`'s class
    /// (GetSuper).
    fn proto_super_lookup(&self, id: ObjId, name: &str) -> Option<Value> {
        let proto = self.executing_super_proto_of(id)?;
        self.heap.lookup(proto, name)
    }

    /// Decode and branch-resolve a method body once. The loaded-ABC cache in
    /// `exec_body_impl` owns the resulting `Rc`; temporary ABCs use this same
    /// decoder without caching.
    fn decode_body(
        body: &abc::MethodBody,
        abc: &abc::AbcFile,
    ) -> Result<DecodedBody, Avm2Error> {
        let mut cur = abc::Cursor::new(&body.code);
        let mut prog: Vec<(usize, abc::Op)> = Vec::new();
        let mut decode_fail: Option<VerifyFailure> = None;
        while cur.remaining() > 0 {
            let off = cur.offset();
            match cur.read_op() {
                Ok(op) => prog.push((off, op)),
                Err(abc::AbcError::InvalidOpcode { byte, .. }) => {
                    // Flash reports illegal opcodes as catchable VerifyError
                    // #1011 when the method first runs.
                    decode_fail = Some(VerifyFailure::IllegalOpcode { byte, offset: off });
                    break;
                }
                Err(other) => return Err(Avm2Error::Abc(other)),
            }
        }

        // If the only decode failure is in padding after a terminator, try a
        // control-flow decoder.  It can recover a later branch target without
        // changing the linear decoding behavior of ordinary methods.
        if decode_fail.is_some()
            && prog.last().map(|(_, op)| is_terminator(op)).unwrap_or(false)
        {
            let recovered = Self::decode_body_reachable(body, abc)?;
            if recovered.verify_error.is_none() {
                return Ok(recovered);
            }
        }

        // ABC branch operands are signed byte offsets relative to the end of
        // the branch instruction (`next_off`), not absolute byte positions.
        for i in 0..prog.len() {
            let start_off = prog[i].0 as i64;
            let next_off = prog.get(i + 1).map(|(o, _)| *o).unwrap_or(body.code.len()) as i64;
            let resolve = |raw: i32, next: i64| -> i32 { (next + i64::from(raw)) as i32 };
            match &mut prog[i].1 {
                abc::Op::Jump { offset }
                | abc::Op::IfTrue { offset }
                | abc::Op::IfFalse { offset }
                | abc::Op::IfEq { offset }
                | abc::Op::IfNe { offset }
                | abc::Op::IfLt { offset }
                | abc::Op::IfLe { offset }
                | abc::Op::IfGt { offset }
                | abc::Op::IfGe { offset }
                | abc::Op::IfNge { offset }
                | abc::Op::IfNgt { offset }
                | abc::Op::IfNle { offset }
                | abc::Op::IfNlt { offset }
                | abc::Op::IfStrictEq { offset }
                | abc::Op::IfStrictNe { offset } => {
                    *offset = resolve(*offset, next_off);
                }
                abc::Op::LookupSwitch { default_offset, case_offsets } => {
                    // LookupSwitch offsets are relative to the start of the
                    // instruction rather than its end.
                    *default_offset = resolve(*default_offset, start_off);
                    for off in case_offsets.iter_mut() {
                        *off = resolve(*off, start_off);
                    }
                }
                _ => {}
            }
        }
        let mut pos_of: HashMap<usize, usize> = HashMap::with_capacity(prog.len());
        for (i, (off, _)) in prog.iter().enumerate() {
            pos_of.insert(*off, i);
        }
        let verify_error = decode_fail.or_else(|| {
            let cp = &abc.constant_pool;
            let sentinel_pools = cp.ints.first() == Some(&0)
                && cp.uints.first() == Some(&0)
                && cp.doubles.first() == Some(&0.0);
            verify_decoded(
                abc,
                &prog,
                &pos_of,
                body,
                abc.methods
                    .get(body.method as usize)
                    .map(|m| m.flags)
                    .unwrap_or(0),
                sentinel_pools,
            )
        });
        Ok(DecodedBody { prog, pos_of, verify_error })
    }

    /// Control-flow recovery used only when linear decoding encounters an
    /// illegal byte after a terminator.  Unreachable padding is never decoded;
    /// reachable branch and exception targets are decoded normally.
    fn decode_body_reachable(
        body: &abc::MethodBody,
        abc: &abc::AbcFile,
    ) -> Result<DecodedBody, Avm2Error> {
        let mut decoded: HashMap<usize, abc::Op> = HashMap::new();
        let mut visited: std::collections::HashSet<usize> = std::collections::HashSet::new();
        let mut work = vec![0usize];
        let mut decode_fail: Option<VerifyFailure> = None;
        while let Some(off) = work.pop() {
            if off >= body.code.len() || !visited.insert(off) {
                continue;
            }
            let mut cur = abc::Cursor::new(&body.code[off..]);
            let mut op = match cur.read_op() {
                Ok(op) => op,
                Err(abc::AbcError::InvalidOpcode { byte, .. }) => {
                    if decode_fail.is_none() {
                        decode_fail = Some(VerifyFailure::IllegalOpcode { byte, offset: off });
                    }
                    continue;
                }
                Err(other) => return Err(Avm2Error::Abc(other)),
            };
            let next_off = off + cur.offset();
            let resolve = |raw: i32, next: i64| -> i32 { (next + i64::from(raw)) as i32 };
            match &mut op {
                abc::Op::Jump { offset }
                | abc::Op::IfTrue { offset }
                | abc::Op::IfFalse { offset }
                | abc::Op::IfEq { offset }
                | abc::Op::IfNe { offset }
                | abc::Op::IfLt { offset }
                | abc::Op::IfLe { offset }
                | abc::Op::IfGt { offset }
                | abc::Op::IfGe { offset }
                | abc::Op::IfNge { offset }
                | abc::Op::IfNgt { offset }
                | abc::Op::IfNle { offset }
                | abc::Op::IfNlt { offset }
                | abc::Op::IfStrictEq { offset }
                | abc::Op::IfStrictNe { offset } => {
                    *offset = resolve(*offset, next_off as i64);
                }
                abc::Op::LookupSwitch { default_offset, case_offsets } => {
                    *default_offset = resolve(*default_offset, off as i64);
                    for target in case_offsets.iter_mut() {
                        *target = resolve(*target, off as i64);
                    }
                }
                _ => {}
            }
            if !op_is_safe(&op) {
                for ex in &body.exceptions {
                    if off >= ex.from_offset as usize && off < ex.to_offset as usize {
                        work.push(ex.target_offset as usize);
                    }
                }
            }
            for target in branch_targets(&op) {
                if target >= 0 {
                    work.push(target as usize);
                }
            }
            if !is_terminator(&op) && next_off < body.code.len() {
                work.push(next_off);
            }
            decoded.insert(off, op);
        }
        let mut prog: Vec<(usize, abc::Op)> = decoded
            .into_iter()
            .map(|(off, op)| (off, op))
            .collect();
        prog.sort_by_key(|(off, _)| *off);
        let mut pos_of: HashMap<usize, usize> = HashMap::with_capacity(prog.len());
        for (i, (off, _)) in prog.iter().enumerate() {
            pos_of.insert(*off, i);
        }
        let cp = &abc.constant_pool;
        let sentinel_pools = cp.ints.first() == Some(&0)
            && cp.uints.first() == Some(&0)
            && cp.doubles.first() == Some(&0.0);
        let verify_error = decode_fail.or_else(|| {
            verify_decoded(
                abc,
                &prog,
                &pos_of,
                body,
                abc.methods
                    .get(body.method as usize)
                    .map(|m| m.flags)
                    .unwrap_or(0),
                sentinel_pools,
            )
        });
        Ok(DecodedBody { prog, pos_of, verify_error })
    }

    fn exec_body(
        &mut self,
        abc: &abc::AbcFile,
        body: &abc::MethodBody,
        locals: &mut Vec<Value>,
        start_offset: Option<usize>,
        initial_stack: Vec<Value>,
    ) -> Result<Value, Avm2Error> {
        // Scopes pushed during this activation must not leak into nested
        // calls or later activations. `mark` is also this activation's scope
        // frame base: `getscopeobject i` indexes `scopes[mark + i]` (the
        // current frame only), never caller frames.
        let mark = self.scopes.len();
        let r = self.exec_body_impl(abc, body, locals, mark, start_offset, initial_stack);
        self.scopes.truncate(mark);
        self.scope_static.truncate(mark);
        r
    }

}
