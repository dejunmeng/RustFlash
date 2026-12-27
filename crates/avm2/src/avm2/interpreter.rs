/// True when a lexical multiname is a QName in the method's private
/// namespace — the only lookups that may resolve activation locals.
fn multiname_is_private_qname(abc: &abc::AbcFile, index: u32) -> bool {
    match abc.multiname(index) {
        Some(abc::Multiname::QName { namespace, .. })
        | Some(abc::Multiname::QNameA { namespace, .. }) => abc
            .namespace(*namespace)
            // 0x05 CONSTANT_PrivateNamespace and 0x17
            // CONSTANT_PackageInternalNs are both "method private"
            // namespaces (Flash emits 0x05 for closure variables such as
            // `Test.as$38::a`, corpus `closures`); lookups through them
            // must see activation body traits.
            .map(|n| n.kind == 0x17 || n.kind == 0x05)
            .unwrap_or(false),
        Some(abc::Multiname::Multiname { namespace_set, .. })
        | Some(abc::Multiname::MultinameA { namespace_set, .. }) => abc
            .constant_pool
            .namespace_sets
            .get(*namespace_set as usize)
            .is_some_and(|set| {
                set.iter().any(|&namespace| {
                    abc.namespace(namespace)
                        .is_some_and(|n| n.kind == 0x17 || n.kind == 0x05)
                })
            }),
        _ => false,
    }
}

/// True when a call multiname names `flash.utils.describeType` (playerglobal's
/// AS3 wrapper, unlike `avmplus.describeType`, rejects `undefined` with #1010).
fn call_is_flash_utils_describe(abc: &abc::AbcFile, index: u32, name: &str) -> bool {
    if !name.ends_with("describeType") {
        return false;
    }
    match abc.multiname(index) {
        Some(abc::Multiname::QName { namespace, .. })
        | Some(abc::Multiname::QNameA { namespace, .. }) => {
            abc.namespace_name(*namespace) == Some("flash.utils")
        }
        Some(abc::Multiname::Multiname { namespace_set, .. })
        | Some(abc::Multiname::MultinameA { namespace_set, .. }) => abc
            .constant_pool
            .namespace_sets
            .get(*namespace_set as usize)
            .is_some_and(|set| {
                set.iter()
                    .any(|&ns| abc.namespace_name(ns) == Some("flash.utils"))
            }),
        _ => false,
    }
}

impl Avm2 {
    /// Return the class object to which an ABC method is bound. Methods in
    /// instance/class traits are class-bound; script traits are bound to the
    /// script global. A method with no such trait is freestanding.
    fn method_bound_class(&self, abc: &abc::AbcFile, method: u32) -> Option<ObjId> {
        let uses_method = |tr: &abc::Trait| match tr.kind {
            abc::TraitKind::Method { method: m, .. }
            | abc::TraitKind::Getter { method: m, .. }
            | abc::TraitKind::Setter { method: m, .. } => m == method,
            _ => false,
        };
        let abc_id = self.abc_id_for(abc);
        for ci in 0..abc.classes.len() {
            let in_instance = abc
                .instances
                .get(ci)
                .is_some_and(|inst| inst.traits.iter().any(&uses_method));
            let in_class = abc
                .classes
                .get(ci)
                .is_some_and(|cls| cls.traits.iter().any(&uses_method));
            if in_instance || in_class {
                if let Some(runtime_ci) = self.created.get(&(abc_id, ci as u32)).copied() {
                    if let Some(owner) = self.classes.get(runtime_ci).map(|c| c.class_obj) {
                        return Some(owner);
                    }
                }
            }
        }
        if abc
            .scripts
            .iter()
            .any(|script| script.traits.iter().any(&uses_method))
        {
            return Some(self.caller_domain_global().unwrap_or(self.script_global));
        }
        None
    }

    /// True when `method` is declared on a class's static (class) trait list
    /// rather than its instance trait list.
    fn method_is_class_trait(&self, abc: &abc::AbcFile, method: u32) -> bool {
        abc.classes.iter().any(|cls| {
            cls.traits.iter().any(|tr| match tr.kind {
                abc::TraitKind::Method { method: m, .. }
                | abc::TraitKind::Getter { method: m, .. }
                | abc::TraitKind::Setter { method: m, .. } => m == method,
                _ => false,
            })
        })
    }

    fn method_not_associated_error(
        &mut self,
        abc: &abc::AbcFile,
        method: u32,
        _offset: usize,
    ) -> Avm2Error {
        let name = self.method_display_name(abc, method);
        let message = format!("Error #1107: The method {name} is not associated with a class.");
        let value = self.new_error_obj("VerifyError", &message, 1107);
        // Method-association failures are verification errors. They must
        // bypass the offending method's own catch and be caught by its caller.
        Avm2Error::Threw {
            value,
            offset: usize::MAX,
        }
    }

    fn exec_body_impl(
        &mut self,
        abc: &abc::AbcFile,
        body: &abc::MethodBody,
        locals: &mut Vec<Value>,
        frame_base: usize,
        start_offset: Option<usize>,
        initial_stack: Vec<Value>,
    ) -> Result<Value, Avm2Error> {
        // Loaded ABCs are immutable, so decode each method only once. Keep
        // unregistered borrows on the uncached path: their addresses may be
        // reused after a short-lived test ABC is dropped.
        let cache_key = self
            .abc_ptrs
            .get(&(abc as *const abc::AbcFile as usize))
            .map(|id| (*id, body.method));
        let decoded = if let Some(key) = cache_key {
            if let Some(cached) = self.decoded_bodies.get(&key) {
                Rc::clone(cached)
            } else {
                let decoded = Rc::new(Self::decode_body(body, abc)?);
                self.decoded_bodies.insert(key, Rc::clone(&decoded));
                decoded
            }
        } else {
            Rc::new(Self::decode_body(body, abc)?)
        };
        if let Some(failure) = decoded.verify_error.clone() {
            if std::env::var("RUSTFLASH_DEBUG_AVM2").is_ok() {
                eprintln!("TEMP verify fail method={} off={:?} prog_head={:?}", body.method, failure, decoded.prog.iter().take(24).collect::<Vec<_>>());
            }
            // Re-thrown on every call of the offending method (Flash/Ruffle).
            // `usize::MAX` marks a pre-execution verification failure so the
            // method's own try/catch cannot catch it (only its caller can).
            return Err(self.verify_failure_error(abc, body.method, &failure, usize::MAX));
        }
        if std::env::var("RF_DEBUG_RENDER").is_ok()
            && self.abc_id_for(abc) == 1
            && matches!(body.method, 60 | 61 | 82 | 83 | 101 | 102 | 225 | 226)
        {
            eprintln!("RF_VISCALL m={} locals={:?} frames={:?}", body.method, locals.iter().take(3).collect::<Vec<_>>(), self.frames.iter().rev().take(2).collect::<Vec<_>>());
        }
        let prog = &decoded.prog;
        let pos_of = &decoded.pos_of;
        let script_slot_base = {
            let abc_id = self.abc_id_for(abc);
            self.slot_base_for_method(abc_id, body.method)
        };

        let mut stack: Vec<Value> = initial_stack;
        let mut pc = 0usize;
        if let Some(off) = start_offset {
            pc = *pos_of.get(&off).ok_or(Avm2Error::InvalidIndex {
                what: "exception target",
                index: off as u32,
                offset: 0,
            })?;
        }
        let mut steps: u64 = 0;
        while pc < prog.len() {
            steps += 1;
            if steps > 100_000_000 {
                let (offset, _op) = &prog[pc];
                return Err(Avm2Error::InvalidIndex { what: "step limit", index: pc as u32, offset: *offset });
            }
            let (offset, op) = &prog[pc];
            if std::env::var("RF_DEBUG_RENDER").is_ok()
                && self.abc_id_for(abc) == 0
                && body.method == 74
                && matches!(offset, 60..=110)
            {
                eprintln!(
                    "RF_M74 off={} op={:?} stack={:?} locs={:?}",
                    offset,
                    op,
                    stack.iter().rev().take(4).collect::<Vec<_>>(),
                    locals.iter().take(5).collect::<Vec<_>>()
                );
            }
            if !matches!(op, abc::Op::Coerce { .. } | abc::Op::PushScope | abc::Op::PushWith) {
                self.pending_coerce = None;
            }
            if let Some(top) = self.offset_stack.last_mut() {
                *top = *offset;
            }
            match op {
                // -- constants --
                abc::Op::PushInt { value } => {
                    let n = abc.constant_pool.int(*value).ok_or(Avm2Error::InvalidIndex {
                        what: "int",
                        index: *value,
                        offset: *offset,
                    })?;
                    stack.push(Value::Number(f64::from(n)));
                }
                abc::Op::PushUint { value } => {
                    let n = abc.constant_pool.uint(*value).ok_or(Avm2Error::InvalidIndex {
                        what: "uint",
                        index: *value,
                        offset: *offset,
                    })?;
                    stack.push(Value::Number(f64::from(n)));
                }
                abc::Op::PushDouble { value } => {
                    let n = abc.constant_pool.double(*value).ok_or(Avm2Error::InvalidIndex {
                        what: "double",
                        index: *value,
                        offset: *offset,
                    })?;
                    stack.push(Value::Number(n));
                }
                abc::Op::PushString { value } => {
                    let s = abc.constant_pool.string(*value).ok_or(Avm2Error::InvalidIndex {
                        what: "string",
                        index: *value,
                        offset: *offset,
                    })?;
                    let s = self.intern_literal_string(s);
                    stack.push(Value::String(s));
                }
                abc::Op::PushByte { value } => stack.push(Value::Number(f64::from(*value as i8))),
                abc::Op::PushShort { value } => stack.push(Value::Number(f64::from(*value))),
                abc::Op::PushTrue => stack.push(Value::Bool(true)),
                abc::Op::PushFalse => stack.push(Value::Bool(false)),
                abc::Op::PushNull => stack.push(Value::Null),
                abc::Op::PushUndefined => stack.push(Value::Undefined),
                abc::Op::PushNaN => stack.push(Value::Number(f64::NAN)),

                // -- stack --
                abc::Op::Pop => {
                    pop!(stack, *offset);
                }
                abc::Op::Dup => {
                    let v = stack.last().cloned().ok_or(Avm2Error::StackUnderflow { offset: *offset })?;
                    stack.push(v);
                }
                abc::Op::Swap => {
                    if stack.len() < 2 {
                        return Err(Avm2Error::StackUnderflow { offset: *offset });
                    }
                    let n = stack.len();
                    stack.swap(n - 1, n - 2);
                }

                // -- arithmetic --
                abc::Op::Add => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    let v = self.add_values(abc, &a, &b, *offset)?;
                    stack.push(v);
                }
                abc::Op::AddI => binop!(
                    |a: &Value, b: &Value| Value::Number(f64::from(a.as_int32().wrapping_add(b.as_int32()))),
                    stack,
                    *offset
                ),
                abc::Op::Subtract => binop!(Value::sub, stack, *offset),
                abc::Op::SubtractI => binop!(
                    |a: &Value, b: &Value| Value::Number(f64::from(a.as_int32().wrapping_sub(b.as_int32()))),
                    stack,
                    *offset
                ),
                abc::Op::Multiply => binop!(Value::mul, stack, *offset),
                abc::Op::MultiplyI => binop!(
                    |a: &Value, b: &Value| Value::Number(f64::from(a.as_int32().wrapping_mul(b.as_int32()))),
                    stack,
                    *offset
                ),
                abc::Op::Divide => binop!(Value::div, stack, *offset),
                abc::Op::Modulo => binop!(Value::rem, stack, *offset),
                abc::Op::Negate => unop!(Value::neg, stack, *offset),
                abc::Op::NegateI => {
                    unop!(|a: &Value| Value::Number(f64::from(a.as_int32().wrapping_neg())), stack, *offset)
                }
                abc::Op::Not => unop!(Value::not, stack, *offset),
                abc::Op::BitAnd => binop!(Value::bit_and, stack, *offset),
                abc::Op::BitOr => binop!(Value::bit_or, stack, *offset),
                abc::Op::BitXor => binop!(Value::bit_xor, stack, *offset),
                abc::Op::BitNot => unop!(Value::bit_not, stack, *offset),
                abc::Op::LShift => binop!(Value::lshift, stack, *offset),
                abc::Op::RShift => binop!(Value::rshift, stack, *offset),
                abc::Op::URShift => binop!(Value::urshift, stack, *offset),
                abc::Op::Increment => {
                    let v = pop!(stack, *offset);
                    stack.push(Value::Number(v.as_number() + 1.0));
                }
                abc::Op::IncrementI => {
                    let v = pop!(stack, *offset);
                    stack.push(Value::Number(f64::from(v.as_int32().wrapping_add(1))));
                }
                abc::Op::Decrement => {
                    let v = pop!(stack, *offset);
                    stack.push(Value::Number(v.as_number() - 1.0));
                }
                abc::Op::DecrementI => {
                    let v = pop!(stack, *offset);
                    stack.push(Value::Number(f64::from(v.as_int32().wrapping_sub(1))));
                }

                // -- conversions --
                abc::Op::ConvertS => {
                    let a = pop!(stack, *offset);
                    let prim = self.to_primitive_vm(abc, &a, true, *offset, 0)?;
                    let s = prim.as_string();
                    stack.push(Value::String(Rc::from(s)));
                }
                abc::Op::ConvertD => {
                    let a = pop!(stack, *offset);
                    let p = self.to_primitive_vm(abc, &a, false, *offset, 0)?;
                    stack.push(Value::Number(self.vm_to_number(&p)));
                }
                abc::Op::ConvertI => {
                    let a = pop!(stack, *offset);
                    let p = self.to_primitive_vm(abc, &a, false, *offset, 0)?;
                    stack.push(Value::Number(f64::from(to_int32(self.vm_to_number(&p)))));
                }
                abc::Op::ConvertU => {
                    let a = pop!(stack, *offset);
                    let p = self.to_primitive_vm(abc, &a, false, *offset, 0)?;
                    stack.push(Value::Number(f64::from(to_uint32(self.vm_to_number(&p)))));
                }
                abc::Op::ConvertO => unop!(|a: &Value| a.clone(), stack, *offset),
                abc::Op::ConvertB => unop!(|a: &Value| Value::Bool(a.as_bool()), stack, *offset),
                abc::Op::Coerce { index } => {
                    // Numeric coercion to the multiname's primitive type;
                    // unknown type names coerce to nothing (identity).
                    let v = pop!(stack, *offset);
                    let name = multiname_name(abc, *index);
                    let out = match name.as_deref() {
                        Some("int") => Value::Number(f64::from(v.as_int32())),
                        Some("uint") => Value::Number(f64::from(v.as_uint32())),
                        Some("double") | Some("number") | Some("float") | Some("Number") => {
                            Value::Number(v.as_number())
                        }
                        Some("Boolean") => Value::Bool(v.as_bool()),
                        Some("String") => match v {
                            Value::Null => string_null_value(),
                            Value::Undefined => Value::Null,
                            Value::String(ref s) if is_string_null_string(s) => v,
                            other => Value::String(Rc::from(other.as_string())),
                        },
                        Some(n)
                            if n.starts_with("Vector.<")
                                || n.starts_with("__AS3__.vec::Vector.<") =>
                        {
                            if let Some(elem) = self.vector_elem_from_type_name(n) {
                                self.coerce_to_vector_type(&v, &elem, *offset)?
                            } else {
                                v
                            }
                        }
                        _ => {
                            // Class-type coercion: the `coerce` opcode
                            // throws TypeError #1034 on a mismatch (unlike
                            // `astype`, which yields null); null/undefined
                            // coerce to null.
                            let local = name
                                .as_deref()
                                .map(|n| n.rsplit("::").next().unwrap_or(n))
                                .map(|n| n.rsplit('.').next().unwrap_or(n));
                            match local {
                                Some(n)
                                    if !n.is_empty()
                                        && n != "*"
                                        && !matches!(v, Value::Null | Value::Undefined)
                                        && !self.type_matches(&v, n) =>
                                {
                                    return Err(self.type_coercion_error(&v, n, *offset));
                                }
                                _ => {
                                    if matches!(v, Value::Undefined) {
                                        // typed class coerce of undefined -> null
                                        // (any class type including Object;
                                        // only `*`/untyped keeps undefined)
                                        if let Some(n) = local {
                                            if !n.is_empty() && n != "*" {
                                                Value::Null
                                            } else {
                                                v
                                            }
                                        } else {
                                            v
                                        }
                                    } else {
                                        // Minimal scope-optimizer signal (avmplus):
                                        // a successful class-typed coerce fixes the
                                        // static type GetLex resolves scope names
                                        // against (test `scope_optimizations`).
                                        if let (Value::Object(oid), Some(n)) = (&v, local) {
                                            if let Some(&ci) = self.class_by_name.get(n) {
                                                let cls = self.classes[ci].class_obj;
                                                self.pending_coerce = Some((*oid, cls));
                                            }
                                        }
                                        v
                                    }
                                }
                            }
                        }
                    };
                    stack.push(out);
                }
                abc::Op::CoerceA => {
                    // Abstract coercion: values already carry dynamic
                    // representation here, so this is the identity.
                    let v = pop!(stack, *offset);
                    stack.push(v);
                }
                // Unit coercions to a primitive type; mirror the `convert_*`
                // ops above (values already carry their dynamic form here).
                abc::Op::CoerceS => {
                    let a = pop!(stack, *offset);
                    match a {
                        Value::Null => stack.push(string_null_value()),
                        Value::Undefined => stack.push(Value::Null),
                        Value::String(_) => stack.push(a),
                        _ => {
                            // `coerce s` stringifies through ToPrimitive
                            // (proxy handlers' toString/valueOf fire); the
                            // primitive result is stringified fully.
                            let prim = self.to_primitive_vm(abc, &a, true, *offset, 0)?;
                            if matches!(prim, Value::Null) {
                                stack.push(string_null_value());
                            } else if is_string_null_value(&prim) {
                                stack.push(prim);
                            } else {
                                let s = prim.as_string();
                                stack.push(Value::String(Rc::from(s)));
                            }
                        }
                    }
                }
                abc::Op::CoerceB => unop!(|a: &Value| Value::Bool(a.as_bool()), stack, *offset),
                abc::Op::CoerceD => {
                    let a = pop!(stack, *offset);
                    let p = self.to_primitive_vm(abc, &a, false, *offset, 0)?;
                    stack.push(Value::Number(self.vm_to_number(&p)));
                }
                abc::Op::CoerceI => {
                    let a = pop!(stack, *offset);
                    let p = self.to_primitive_vm(abc, &a, false, *offset, 0)?;
                    stack.push(Value::Number(f64::from(to_int32(self.vm_to_number(&p)))));
                }
                abc::Op::CoerceU => {
                    let a = pop!(stack, *offset);
                    let p = self.to_primitive_vm(abc, &a, false, *offset, 0)?;
                    stack.push(Value::Number(f64::from(to_uint32(self.vm_to_number(&p)))));
                }
                // `coerce o` (coerce to Object): `undefined` becomes `null`,
                // everything else passes through.
                abc::Op::CoerceO => unop!(
                    |a: &Value| if matches!(a, Value::Undefined) {
                        Value::Null
                    } else {
                        a.clone()
                    },
                    stack,
                    *offset
                ),
                abc::Op::IsType { index } => {
                    let v = pop!(stack, *offset);
                    let name = multiname_name(abc, *index).ok_or(Avm2Error::InvalidIndex {
                        what: "multiname",
                        index: *index,
                        offset: *offset,
                    })?;
                    let ok = self.type_matches(&v, &name);
                    stack.push(Value::Bool(ok));
                }
                abc::Op::AsType { type_name } => {
                    let v = pop!(stack, *offset);
                    let name = multiname_name(abc, *type_name).ok_or(Avm2Error::InvalidIndex {
                        what: "multiname",
                        index: *type_name,
                        offset: *offset,
                    })?;
                    let out = if self.type_matches(&v, &name) { v } else { Value::Null };
                    stack.push(out);
                }
                abc::Op::AsTypeLate => {
                    // Late `as` validates its runtime type before coercing the
                    // value, matching Ruffle's `op_as_type_late`:
                    // undefined -> #1010, primitive/null -> #1009, and a
                    // non-class object -> #1041.
                    let type_val = pop!(stack, *offset);
                    if matches!(type_val, Value::Undefined) {
                        return Err(self.undefined_reference_error(*offset));
                    }
                    let name = match &type_val {
                        Value::Object(id) => {
                            let Some(ci) = self.class_idx_by_obj.get(id).copied() else {
                                let err = self.new_error_obj(
                                    "TypeError",
                                    "Error #1041: The right-hand side of operator must be a class.",
                                    1041,
                                );
                                return Err(Avm2Error::Threw { value: err, offset: *offset });
                            };
                            self.classes[ci].name.to_string()
                        }
                        _ => return Err(self.null_reference_error(*offset)),
                    };
                    let v = pop!(stack, *offset);
                    let out = if self.type_matches(&v, &name) { v } else { Value::Null };
                    stack.push(out);
                }
                abc::Op::IsTypeLate => {
                    // Late `is` check: like `AsTypeLate`, the target type is
                    // resolved at runtime and popped from the stack (pushed by
                    // a preceding `getlex`), with the value below it. Pushes a
                    // Bool instead of the coerced value.
                    let type_val = pop!(stack, *offset);
                    let v = pop!(stack, *offset);
                    let name = match &type_val {
                        Value::Object(id) => self
                            .class_idx_by_obj
                            .get(id)
                            .map(|ci| self.classes[*ci].name.to_string()),
                        Value::String(s) => Some(s.to_string()),
                        _ => None,
                    };
                    let ok = match name {
                        Some(ref n) => self.type_matches(&v, n.as_str()),
                        None => false,
                    };
                    stack.push(Value::Bool(ok));
                }

                // -- debug / breakpoint metadata & markers (ignored) --
                abc::Op::Debug { .. }
                | abc::Op::DebugFile { .. }
                | abc::Op::DebugLine { .. }
                | abc::Op::Bkpt
                | abc::Op::BkptLine { .. }
                | abc::Op::Label
                | abc::Op::Nop => {}

                // -- equality & comparison (push Bool) --
                abc::Op::StrictEquals => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    stack.push(Value::Bool(self.xml_values_strict_eq(&a, &b)));
                }
                abc::Op::Equals => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    stack.push(Value::Bool(
                        self.xml_values_abstract_eq(abc, &a, &b, *offset)?,
                    ));
                }
                abc::Op::GreaterThan => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    stack.push(Value::Bool(Value::compare(&a, &b) == Some(Ordering::Greater)));
                }
                abc::Op::GreaterEquals => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    stack.push(Value::Bool(matches!(
                        Value::compare(&a, &b),
                        Some(Ordering::Greater | Ordering::Equal)
                    )));
                }
                abc::Op::LessThan => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    stack.push(Value::Bool(Value::compare(&a, &b) == Some(Ordering::Less)));
                }
                abc::Op::LessEquals => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    stack.push(Value::Bool(matches!(
                        Value::compare(&a, &b),
                        Some(Ordering::Less | Ordering::Equal)
                    )));
                }

                // -- typeof --
                abc::Op::TypeOf => {
                    let v = pop!(stack, *offset);
                    let s = match &v {
                        Value::Undefined => "undefined",
                        Value::Null => "object",
                        Value::Bool(_) => "boolean",
                        Value::Number(_) => "number",
                        Value::String(_) => "string",
                        Value::Object(oid) => {
                            // `typeof` of an XML/XMLList object is "xml".
                            // Only objects that actually carry an E4X payload
                            // count: an ordinary instance whose prototype was
                            // replaced with an XML object is still "object".
                            let is_xml = self
                                .heap
                                .get(*oid)
                                .map(|o| o.xml.is_some())
                                .unwrap_or(false);
                            if is_xml {
                                "xml"
                            } else if self.is_function_value(&v) {
                                "function"
                            } else {
                                "object"
                            }
                        }
                    };
                    stack.push(Value::String(Rc::from(s)));
                }

                // -- `name in obj` (prototype-chain existence test) --
                abc::Op::In => {
                    // The object is the right operand (on top), the property
                    // name below it — mirroring the `is`/`as` operand order.
                    let obj = pop!(stack, *offset);
                    if matches!(obj, Value::Null | Value::Undefined) {
                        return Err(self.null_or_undefined_error(&obj, *offset));
                    }
                    let name_val = pop!(stack, *offset);
                    let ok = match obj {
                        Value::Object(id) => {
                            if self.xml_state(id).is_some() {
                                let name = self.coerce_to_string_vm(abc, &name_val, *offset, 0)?;
                                self.xml_has_own_property(id, &name).unwrap_or(false)
                                    || self.heap.lookup(id, &name).is_some()
                            } else if self.is_dictionary_obj(id) {
                                if let Value::Object(key_id) = name_val {
                                    self.heap
                                        .get(id)
                                        .map(|o| o.dict_objects.iter().any(|(k, _)| *k == key_id))
                                        .unwrap_or(false)
                                } else {
                                    let name = self.coerce_to_string_vm(abc, &name_val, *offset, 0)?;
                                    self.heap.lookup(id, &name).is_some()
                                }
                            } else if self.object_is_proxy(id) {
                                let name = self.coerce_to_string_vm(abc, &name_val, *offset, 0)?;
                                let r = self.call_proxy_hook(
                                    abc,
                                    id,
                                    "hasProperty",
                                    vec![Value::String(Rc::from(name.as_str()))],
                                    *offset,
                                )?;
                                r.as_bool()
                            } else {
                                let name = self.coerce_to_string_vm(abc, &name_val, *offset, 0)?;
                                let mut cur = Some(id);
                                let mut found = false;
                                for _ in 0..MAX_PROTO_DEPTH {
                                    let Some(oid) = cur else { break };
                                    let Some(o) = self.heap.get(oid) else { break };
                                    if (o.is_array && name == "length")
                                        || self.object_has_own_property(oid, &name)
                                    {
                                        found = true;
                                        break;
                                    }
                                    cur = o.prototype;
                                }
                                found
                            }
                        }
                        _ => false,
                    };
                    stack.push(Value::Bool(ok));
                }

                // -- `value is Type` with a runtime type on the stack --
                abc::Op::InstanceOf => {
                    // Validate the right-hand side first, as Ruffle does:
                    // non-class/non-function objects and primitives throw
                    // #1040 before the left-hand value is null-checked.
                    let type_val = pop!(stack, *offset);
                    let mut rhs_interface = false;
                    let name = match &type_val {
                        Value::Object(id) => {
                            let is_class = self.class_idx_by_obj.contains_key(id);
                            let is_function = self
                                .heap
                                .get(*id)
                                .map(|o| o.is_function_obj)
                                .unwrap_or(false);
                            if !is_class && !is_function {
                                let err = self.new_error_obj(
                                    "TypeError",
                                    "Error #1040: The right-hand side of instanceof must be a class or function.",
                                    1040,
                                );
                                return Err(Avm2Error::Threw { value: err, offset: *offset });
                            }
                            let resolved = self
                                .class_idx_by_obj
                                .get(id)
                                .copied()
                                .or_else(|| self.class_idx_for_instance(*id));
                            if let Some(ci) = resolved {
                                rhs_interface = self.classes[ci].is_interface;
                            }
                            resolved.map(|ci| self.classes[ci].name.to_string())
                        }
                        _ => {
                            let err = self.new_error_obj(
                                "TypeError",
                                "Error #1040: The right-hand side of instanceof must be a class or function.",
                                1040,
                            );
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                        }
                    };
                    let v = pop!(stack, *offset);
                    if matches!(v, Value::Undefined) {
                        return Err(self.undefined_reference_error(*offset));
                    }
                    // `instanceof` follows only the class inheritance chain;
                    // interfaces never match (unlike `is`/`as`).
                    let ok = if matches!(v, Value::Null) || rhs_interface {
                        false
                    } else {
                        name.as_ref().map(|n| self.instanceof_matches(&v, n)).unwrap_or(false)
                    };
                    stack.push(Value::Bool(ok));
                }

                // -- local register kill / inc / dec --
                abc::Op::Kill { index } => {
                    if let Some(l) = locals.get_mut(*index as usize) {
                        *l = Value::Undefined;
                    }
                }
                abc::Op::IncLocal { index } | abc::Op::IncLocalI { index } => {
                    if let Some(l) = locals.get_mut(*index as usize) {
                        let n = l.as_number() + 1.0;
                        *l = Value::Number(n);
                    }
                }
                abc::Op::DecLocal { index } | abc::Op::DecLocalI { index } => {
                    if let Some(l) = locals.get_mut(*index as usize) {
                        let n = l.as_number() - 1.0;
                        *l = Value::Number(n);
                    }
                }

                // -- locals --
                abc::Op::GetLocal { index } => {
                    let v = locals.get(*index as usize).cloned().ok_or(Avm2Error::InvalidIndex {
                        what: "local",
                        index: *index,
                        offset: *offset,
                    })?;
                    stack.push(v);
                }
                abc::Op::SetLocal { index } => {
                    let v = pop!(stack, *offset);
                    *locals
                        .get_mut(*index as usize)
                        .ok_or(Avm2Error::InvalidIndex { what: "local", index: *index, offset: *offset })? = v;
                }

                // -- scope / properties --
                abc::Op::GetGlobalScope => {
                    let global = if self.root_loader_bytes.is_some() {
                        self.caller_domain_global().unwrap_or(self.script_global)
                    } else {
                        self.global_scope
                    };
                    stack.push(Value::Object(global));
                }
                abc::Op::GetLex { index } => {
                    let name = multiname_scope_name(abc, *index)
                        .or_else(|| multiname_property_name(abc, *index))
                        .ok_or(Avm2Error::InvalidIndex {
                            what: "multiname",
                            index: *index,
                            offset: *offset,
                        })?;
                    // E4X filter expressions use `with (xml) { @name ... }`.
                    // GetLex must read that attribute from the XML scope rather
                    // than treating it as a lexical global variable.
                    let attribute_lex = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameA { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                            | Some(abc::Multiname::RTQNameLA { .. })
                            | Some(abc::Multiname::QNameA { .. })
                    );
                    let scoped = if attribute_lex {
                        let scopes = self.scopes.clone();
                        let mut xml_value = None;
                        for &scope in scopes.iter().rev() {
                            if self.xml_state(scope).is_some() {
                                xml_value = self.xml_get_property(scope, &name, true)?;
                                break;
                            }
                        }
                        match xml_value {
                            Some(v) => Some(v),
                            None => self.lookup_scoped_vm(abc, &name, *offset, !multiname_is_private_qname(abc, *index))?,
                        }
                    } else {
                        self.lookup_scoped_vm(abc, &name, *offset, !multiname_is_private_qname(abc, *index))?
                    };
                    // GetLex searches the current scope chain, then the global scope.
                    let v = match scoped {
                        Some(v) => v,
                        None => {
                            if let Some(elem) = Self::legacy_vector_alias_elem(&name) {
                                let class_obj = self.ensure_vector_class(elem);
                                Value::Object(class_obj)
                            } else {
                            if std::env::var("RF_DEBUG_RENDER").is_ok() {
                                let describe = |vm: &Self, id: ObjId| {
                                    let cn = vm.class_idx_by_obj.get(&id).map(|ci| vm.classes[*ci].name.to_string())
                                        .or_else(|| vm.class_idx_by_proto.get(&id).map(|ci| vm.classes[*ci].name.to_string()));
                                    let props: Vec<_> = vm.heap.get(id).map(|o| o.props.iter().filter(|(k,_)| k.contains("instance") || k.contains("dispatch")).map(|(k,v)| (k.to_string(), format!("{v:?}"))).collect()).unwrap_or_default();
                                    let slots: Vec<_> = vm.heap.get(id).map(|o| o.slot_names.iter().enumerate().filter(|(_,n)| n.contains("instance") || n.contains("dispatch")).map(|(i,n)| (n.to_string(), format!("{:?}", o.slots.get(i)))).collect()).unwrap_or_default();
                                    let static_cls = vm.heap.get(id).and_then(|o| o.scope_static_class);
                                    let inst_cls = vm.class_idx_for_instance(id).map(|ci| vm.classes[ci].name.to_string());
                                    let bm = vm.heap.get(id).and_then(|o| o.bitmap.as_ref()).map(|b| (b.bitmap_data.map(|d| d.0), b.width, b.height));
                                    let has_disp = vm.heap.display_object(id).is_some();
                                    (id, cn, inst_cls, bm, has_disp, slots, props, static_cls)
                                };
                                eprintln!(
                                    "RF_LEXMISS m={} off={} name={name} scopes={:?} cur={:?} global={:?}",
                                    body.method, offset,
                                    self.scopes.iter().rev().take(6).map(|&s| describe(self, s)).collect::<Vec<_>>(),
                                    self.cur_class.last().map(|&c| describe(self, c)),
                                    describe(self, self.global_scope)
                                );
                            }
                            let local = name
                                .rsplit(&['.', ':'][..])
                                .next()
                                .unwrap_or(&name);
                            let err = self.new_error_obj(
                                "ReferenceError",
                                &format!("Error #1065: Variable {local} is not defined."),
                                1065,
                            );
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                            }
                        }
                    };
                    if std::env::var("RF_ROWINFO").is_ok() && name == "rowInfo" {
                        eprintln!("RF_ROWINFO GetLex m={} off={} v={v:?} class={:?} scopes={:?}", body.method, offset, self.cur_class.last().and_then(|&c| self.class_idx_by_obj.get(&c)).map(|ci| self.classes[*ci].name.to_string()), self.scopes.iter().rev().take(4).map(|&s| (s, self.class_idx_by_obj.get(&s).map(|ci| self.classes[*ci].name.to_string()), self.heap.get(s).and_then(|o| o.prototype).and_then(|p| self.class_idx_by_proto.get(&p)).map(|ci| self.classes[*ci].name.to_string()), self.heap.get(s).map(|o| o.slot_names.iter().zip(o.slots.iter()).filter(|(n,_)| &***n == "rowInfo").map(|(n,v)| (n.to_string(), format!("{v:?}"))).collect::<Vec<_>>()))).collect::<Vec<_>>());
                    }
                    self.ensure_script_for_value(&v)?;
                    // A class script's init may install its traits with their
                    // defaults (null) when it runs; re-resolve so a class
                    // trait the body never assigns stays null (avmplus,
                    // `getouterscope_two_classobjects`).
                    let v = self
                        .lookup_scoped_vm(
                            abc,
                            &name,
                            *offset,
                            !multiname_is_private_qname(abc, *index),
                        )?
                        .unwrap_or(v);
                    if std::env::var("RF_DEBUG_RENDER").is_ok()
                        && self.abc_id_for(abc) == 1
                        && matches!(body.method, 415 | 416 | 454 | 455)
                        && (name.contains("ChildIndex") || name.contains("numChildren"))
                    {
                        eprintln!(
                            "RF_CHILDLEX m={} off={} name={name} v={v:?} scopes={:?}",
                            body.method,
                            offset,
                            self.scopes.iter().rev().take(3).map(|&s| (
                                s,
                                self.heap.get(s).and_then(|o| {
                                    o.slot_names.iter().position(|n| n.contains("ChildIndex") || n.contains("numChildren")).map(|i| (o.slot_names[i].to_string(), o.slots.get(i).cloned()))
                                })
                            )).collect::<Vec<_>>()
                        );
                    }
                    stack.push(v);
                }
                abc::Op::GetProperty { index } => {
                    let attribute = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameA { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                            | Some(abc::Multiname::RTQNameLA { .. })
                            | Some(abc::Multiname::QNameA { .. })
                    );
                    let lazy_key = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameL { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameL)
                            | Some(abc::Multiname::RTQNameLA)
                            | Some(abc::Multiname::RTQName { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                    );
                    let (v, name) = if lazy_key {
                        let valid_dyn_ns = multiname_valid_dynamic_name(abc, *index);
                        let is_lazy_name_only = matches!(
                            abc.multiname(*index),
                            Some(abc::Multiname::MultinameL { .. })
                                | Some(abc::Multiname::MultinameLA { .. })
                        );
                        let preserve_object_key = self.dynamic_key_preserves_object_identity(&stack);
                        let key = self.pop_dynamic_key(abc, *index, &mut stack, *offset, preserve_object_key)?;
                        let base = pop!(stack, *offset);
                        let legacy = key.legacy.clone();
                        let v = match &base {
                            Value::Object(id) if self.is_dictionary_obj(*id) => {
                                let interp = self.in_interpreter_mode();
                                let fast = is_lazy_name_only && (valid_dyn_ns || interp);
                                if let Some(qid) = key.qname_obj {
                                    if fast && interp {
                                        // Interpreter mode always uses the
                                        // object-key fast path for QName keys.
                                        self.heap
                                            .dict_object_get(*id, qid)
                                            .unwrap_or(Value::Undefined)
                                    } else {
                                        // JIT mode parses QName keys into a
                                        // multiname in the slow path, ignoring
                                        // the base multiname's namespace set.
                                        self.dict_get_key(abc, *id, key, *offset)?
                                    }
                                } else if is_lazy_name_only {
                                    if fast {
                                        if matches!(key.kind, DynPropKeyKind::Object(_))
                                            || valid_dyn_ns
                                            || matches!(key.kind, DynPropKeyKind::Namespaced(_))
                                        {
                                            self.dict_get_key(abc, *id, key, *offset)?
                                        } else if let Some(v) =
                                            self.dictionary_trait_lookup(*id, &key.legacy)
                                        {
                                            v
                                        } else {
                                            let qual = match &key.kind {
                                                DynPropKeyKind::Namespaced(q) => q.clone(),
                                                _ => key.legacy.clone(),
                                            };
                                            return Err(self.dictionary_ref_error(1081, &qual, *offset));
                                        }
                                    } else if let Some(v) =
                                        self.dictionary_trait_lookup(*id, &key.legacy)
                                    {
                                        v
                                    } else {
                                        let qual = match &key.kind {
                                            DynPropKeyKind::Namespaced(q) => q.clone(),
                                            _ => key.legacy.clone(),
                                        };
                                        return Err(self.dictionary_ref_error(1081, &qual, *offset));
                                    }
                                } else {
                                    self.dict_get_key(abc, *id, key, *offset)?
                                }
                            }
                            _ => {
                                let is_proxy = matches!(&base, Value::Object(oid)
                                    if self.object_is_proxy(*oid) && !self.is_dictionary_obj(*oid));
                                if is_lazy_name_only
                                    && !valid_dyn_ns
                                    && key.qname_obj.is_none()
                                    && !is_proxy
                                {
                                    let interp = self.in_interpreter_mode();
                                    let fast_index = interp
                                        && key.numeric
                                        && matches!(&base, Value::Object(oid) if self
                                            .heap
                                            .get(*oid)
                                            .map(|o| {
                                                o.is_array
                                                    || o.vector.is_some()
                                                    || o.bytearray.is_some()
                                            })
                                            .unwrap_or(false));
                                    if !fast_index {
                                        return Err(self.value_dynamic_ref_error(
                                            1081, &key.legacy, &base, *offset,
                                        ));
                                    }
                                }
                                let prop_key = match &key.kind {
                                    DynPropKeyKind::Namespaced(q) => q.clone(),
                                    _ => key.legacy.clone(),
                                };
                                if let Value::Object(oid) = &base {
                                    if self.object_is_proxy(*oid) && !self.is_dictionary_obj(*oid) {
                                        let q = self.qname_value_for_key(&key);
                                        self.proxy_get_property(
                                            abc, *oid, &prop_key, q, *offset,
                                        )?
                                    } else {
                                        self.resolve_property_ext_impl(
                                            abc, &base, &prop_key, *offset, key.numeric, attribute, false,
                                        )?
                                    }
                                } else {
                                    self.resolve_property_ext_impl(
                                        abc, &base, &prop_key, *offset, key.numeric, attribute, false,
                                    )?
                                }
                            }
                        };
                        let v = match &base {
                            Value::Object(oid)
                                if !self.is_dictionary_obj(*oid)
                                    && !self.object_is_proxy(*oid) =>
                            {
                                self.bind_method_value(*oid, &legacy, v)
                            }
                            _ => v,
                        };
                        (v, legacy)
                    } else {
                        let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                        let base = pop!(stack, *offset);
                        let v = if let Value::Object(oid) = &base {
                            if self.object_is_proxy(*oid) && !self.is_dictionary_obj(*oid) {
                                let q = self.qname_value_for_multiname(abc, *index);
                                self.proxy_get_property(abc, *oid, &name, q, *offset)?
                            } else {
                                let raw = self.resolve_property_ext(abc, &base, &name, *offset, false, attribute)?;
                                self.bind_method_value(*oid, &name, raw)
                            }
                        } else {
                            let r = self.resolve_property_ext(abc, &base, &name, *offset, false, attribute)?;
                            // Primitive boxes are sealed: a missing property
                            // raises ReferenceError #1069 ("and there is no
                            // default value"), not undefined. Minimal diff
                            // here because `resolve_property_ext` lives in an
                            // out-of-scope file.
                            if matches!(r, Value::Undefined)
                                && matches!(base, Value::Number(_) | Value::String(_) | Value::Bool(_))
                            {
                                let type_name = match &base {
                                    Value::String(_) => "String",
                                    Value::Bool(_) => "Boolean",
                                    _ => "Number",
                                };
                                let local = name.rsplit(&['.', ':'][..]).next().unwrap_or(&name);
                                let msg = format!(
                                    "Error #1069: Property {local} not found on {type_name} and there is no default value."
                                );
                                let err = self.new_error_obj("ReferenceError", &msg, 1069);
                                return Err(Avm2Error::Threw { value: err, offset: *offset });
                            }
                            r
                        };
                        (v, name)
                    };
                    stack.push(v);
                }
                abc::Op::SetProperty { index } => {
                    let attribute = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameA { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                            | Some(abc::Multiname::RTQNameLA { .. })
                            | Some(abc::Multiname::QNameA { .. })
                    );
                    let v = pop!(stack, *offset);
                    let lazy_key = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameL { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameL)
                            | Some(abc::Multiname::RTQNameLA)
                            | Some(abc::Multiname::RTQName { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                    );
                    if lazy_key {
                        let valid_dyn_ns = multiname_valid_dynamic_name(abc, *index);
                        let is_lazy_name_only = matches!(
                            abc.multiname(*index),
                            Some(abc::Multiname::MultinameL { .. })
                                | Some(abc::Multiname::MultinameLA { .. })
                        );
                        let preserve_object_key = self.dynamic_key_preserves_object_identity(&stack);
                        let key = self.pop_dynamic_key(abc, *index, &mut stack, *offset, preserve_object_key)?;
                        let base = pop!(stack, *offset);
                        match base {
                            Value::Object(id) if self.is_dictionary_obj(id) => {
                                let interp = self.in_interpreter_mode();
                                let fast = is_lazy_name_only && (valid_dyn_ns || interp);
                                if let Some(qid) = key.qname_obj {
                                    if fast && interp {
                                        // Interpreter mode uses the object-key
                                        // fast path for QName keys.
                                        self.heap.dict_object_set(id, qid, v);
                                    } else {
                                        // JIT mode parses QName keys into a
                                        // multiname, independent of the base
                                        // multiname's namespace set.
                                        self.dict_set_key(abc, id, key, v, *offset)?
                                    }
                                } else if is_lazy_name_only {
                                    if fast {
                                        if matches!(key.kind, DynPropKeyKind::Object(_))
                                            || valid_dyn_ns
                                        {
                                            self.dict_set_key(abc, id, key, v, *offset)?
                                        } else {
                                            // Interpreter fast path fell back to
                                            // the slow path (non-object key) and
                                            // the namespace set is invalid.
                                            let qual = match &key.kind {
                                                DynPropKeyKind::Namespaced(q) => q.clone(),
                                                _ => key.legacy.clone(),
                                            };
                                            return Err(self.dictionary_ref_error(1056, &qual, *offset));
                                        }
                                    } else {
                                        // JIT mode with an invalid dynamic name
                                        // always takes the slow path, even for
                                        // object keys.
                                        let qual = match &key.kind {
                                            DynPropKeyKind::Namespaced(q) => q.clone(),
                                            _ => key.legacy.clone(),
                                        };
                                        return Err(self.dictionary_ref_error(1056, &qual, *offset));
                                    }
                                } else {
                                    self.dict_set_key(abc, id, key, v, *offset)?
                                }
                            }
                            Value::Object(id) => {
                                let is_proxy =
                                    self.object_is_proxy(id) && !self.is_dictionary_obj(id);
                                if is_lazy_name_only
                                    && !valid_dyn_ns
                                    && key.qname_obj.is_none()
                                    && !is_proxy
                                {
                                    let interp = self.in_interpreter_mode();
                                    let fast_index = interp
                                        && key.numeric
                                        && self
                                            .heap
                                            .get(id)
                                            .map(|o| {
                                                o.is_array
                                                    || o.vector.is_some()
                                                    || o.bytearray.is_some()
                                            })
                                            .unwrap_or(false);
                                    if !fast_index {
                                        return Err(self.object_dynamic_ref_error(
                                            1056, &key.legacy, id, *offset,
                                        ));
                                    }
                                }
                                let prop_key = match &key.kind {
                                    DynPropKeyKind::Namespaced(q) => q.clone(),
                                    _ => key.legacy.clone(),
                                };
                                if self.object_is_proxy(id) && !self.is_dictionary_obj(id) {
                                    let q = self.qname_value_for_key(&key);
                                    self.proxy_set_property(
                                        abc, id, &prop_key, q, v, *offset,
                                    )?;
                                } else {
                                    self.set_property_xml_aware(
                                        abc, id, &prop_key, v, attribute, *offset,
                                    )?
                                }
                            }
                            _ if matches!(&base, Value::Null | Value::Undefined) => {
                                return Err(self.null_or_undefined_error(&base, *offset));
                            }
                            _ if matches!(&base, Value::Number(_) | Value::String(_) | Value::Bool(_)) => {
                                return Err(self.primitive_write_error(&base, &key.legacy, *offset));
                            }
                            _ => return Err(self.null_reference_error(*offset)),
                        }
                    } else {
                        let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                        let base = pop!(stack, *offset);
                        match base {
                            Value::Object(id) => {
                                if self.object_is_proxy(id) && !self.is_dictionary_obj(id) {
                                    let q = self.qname_value_for_multiname(abc, *index);
                                    self.proxy_set_property(abc, id, &name, q, v, *offset)?;
                                } else {
                                    self.set_property_xml_aware(
                                        abc, id, &name, v, attribute, *offset,
                                    )?
                                }
                            }
                            _ if matches!(&base, Value::Null | Value::Undefined) => {
                                return Err(self.null_or_undefined_error(&base, *offset));
                            }
                            _ if matches!(&base, Value::Number(_) | Value::String(_) | Value::Bool(_)) => {
                                return Err(self.primitive_write_error(&base, &name, *offset));
                            }
                            _ => return Err(self.null_reference_error(*offset)),
                        }
                    }
                }

                // -- calls --
                abc::Op::Call { num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let receiver = pop!(stack, *offset);
                    let callee = pop!(stack, *offset);
                    if std::env::var("RF_TWEEN").is_ok() && body.method == 2777 {
                        let desc = |v: &Value| match v {
                            Value::Object(id) => {
                                let o = self.heap.get(*id);
                                let cn = self.class_idx_for_instance(*id).map(|ci| self.classes[ci].name.to_string());
                                let props: Vec<_> = o.map(|o| o.props.iter().take(8).map(|(k,v)| (k.to_string(), format!("{v:?}"))).collect()).unwrap_or_default();
                                let slots: Vec<_> = o.map(|o| o.slot_names.iter().take(8).zip(o.slots.iter()).map(|(k,v)| (k.to_string(), format!("{v:?}"))).collect()).unwrap_or_default();
                                format!("obj{id:?} class={cn:?} builtin={:?} script_method={:?} slots={slots:?} props={props:?}", o.and_then(|o| o.builtin.clone()), o.and_then(|o| o.script_method.clone()))
                            }
                            other => format!("{other:?}"),
                        };
                        eprintln!("RF_TWEEN call off={offset} callee={} receiver={} args={:?}", desc(&callee), desc(&receiver), args.iter().map(desc).collect::<Vec<_>>());
                    }
                    self.ensure_script_for_value(&callee)?;
                    let result = self.call_value(abc, callee, receiver, args, *offset)?;
                    stack.push(result);
                }
                abc::Op::CallProperty { index, num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let base = pop!(stack, *offset);
                    if matches!(args.first(), Some(Value::Undefined))
                        && call_is_flash_utils_describe(abc, *index, &name)
                    {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1010: A term is undefined and has no properties.",
                            1010,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    let result = if let Value::Object(id) = &base {
                        if self.object_is_proxy(*id) && !self.is_dictionary_obj(*id) {
                            let q = self.qname_value_for_multiname(abc, *index);
                            self.proxy_call_property(abc, *id, &name, q, args, *offset)?
                        } else {
                            let f = self.resolve_callable_property(abc, &base, &name, *offset)?;
                            self.call_value(abc, f, base, args, *offset)?
                        }
                    } else {
                        let f = self.resolve_property(abc, &base, &name, *offset)?;
                        self.call_value(abc, f, base, args, *offset)?
                    };
                    stack.push(result);
                }
                abc::Op::CallPropVoid { index, num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let base = pop!(stack, *offset);
                    if matches!(args.first(), Some(Value::Undefined))
                        && call_is_flash_utils_describe(abc, *index, &name)
                    {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1010: A term is undefined and has no properties.",
                            1010,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    if let Value::Object(id) = &base {
                        if self.object_is_proxy(*id) && !self.is_dictionary_obj(*id) {
                            let q = self.qname_value_for_multiname(abc, *index);
                            self.proxy_call_property(abc, *id, &name, q, args, *offset)?;
                        } else {
                            let f = self.resolve_callable_property(abc, &base, &name, *offset)?;
                            self.call_value(abc, f, base, args, *offset)?;
                        }
                    } else {
                        let f = self.resolve_property(abc, &base, &name, *offset)?;
                        self.call_value(abc, f, base, args, *offset)?;
                    }
                }
                abc::Op::NewFunction { index } => {
                    // `newfunction` requires a freestanding method. A method
                    // already bound to a class cannot be rebound as a closure.
                    if self.method_bound_class(abc, *index).is_some() {
                        return Err(self.method_not_associated_error(abc, *index, *offset));
                    }
                    let captured = if let Some((base, outer)) = self.scope_frames.last().cloned() {
                        let mut v = outer;
                        if base <= self.scopes.len() {
                            v.extend_from_slice(&self.scopes[base..]);
                        }
                        v
                    } else {
                        self.scopes.clone()
                    };
                    let id = self.heap.allocate(ScriptObject {
                        script_method: Some(MethodRef {
                            method: *index,
                            class: self.cur_class.last().copied(),
                            abc_id: self.abc_id_for(abc),
                        }),
                        closure_scopes: Some(captured),
                        ..Default::default()
                    });
                    let len = method_required_params(abc, *index);
                    self.ensure_function_object(id, len);
                    stack.push(Value::Object(id));
                }
                abc::Op::CallPropLex { index, num_args } => {
                    // Like `callproperty`, but the receiver is the lexical
                    // scope object pushed by `findpropstrict`; the method is
                    // invoked with `this = null` (Ruffle `op_call_prop_lex`).
                    // Late multinames still consume their runtime name above
                    // the receiver, just as they do for callproperty.
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let base = pop!(stack, *offset);
                    let f = self.resolve_property(abc, &base, &name, *offset)?;
                    let result = self.call_value(abc, f, Value::Null, args, *offset)?;
                    stack.push(result);
                }
                abc::Op::CallMethod { index, num_args } => {
                    // Like callproperty, but the method is named directly by
                    // the multiname operand.
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let base = pop!(stack, *offset);
                    let result = if let Value::Object(id) = &base {
                        if self.object_is_proxy(*id) && !self.is_dictionary_obj(*id) {
                            let q = self.qname_value_for_multiname(abc, *index);
                            self.proxy_call_property(abc, *id, &name, q, args, *offset)?
                        } else {
                            let f = self.resolve_callable_property(abc, &base, &name, *offset)?;
                            self.call_value(abc, f, base, args, *offset)?
                        }
                    } else {
                        let f = self.resolve_property(abc, &base, &name, *offset)?;
                        self.call_value(abc, f, base, args, *offset)?
                    };
                    stack.push(result);
                }

                // -- control flow --
                abc::Op::Jump { offset: target } => branch!(true, *target, pos_of, *offset, pc),
                abc::Op::ReturnVoid => return Ok(Value::Undefined),
                abc::Op::ReturnValue => {
                    let v = pop!(stack, *offset);
                    return Ok(v);
                }
                abc::Op::Throw => {
                    let v = pop!(stack, *offset);
                    let stack_trace = self.capture_stack_trace();
                    self.last_throw = Some((v.clone(), stack_trace));
                    return Err(Avm2Error::Threw { value: v, offset: *offset });
                }
                abc::Op::IfTrue { offset: target } => {
                    let v = pop!(stack, *offset);
                    branch!(v.as_bool(), *target, pos_of, *offset, pc);
                }
                abc::Op::IfFalse { offset: target } => {
                    let v = pop!(stack, *offset);
                    branch!(!v.as_bool(), *target, pos_of, *offset, pc);
                }
                abc::Op::IfEq { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        self.xml_values_abstract_eq(abc, &a, &b, *offset)?,
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfNe { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        !self.xml_values_abstract_eq(abc, &a, &b, *offset)?,
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfLt { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(Value::compare(&a, &b) == Some(Ordering::Less), *target, pos_of, *offset, pc);
                }
                abc::Op::IfLe { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        matches!(Value::compare(&a, &b), Some(Ordering::Less | Ordering::Equal)),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfGt { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(Value::compare(&a, &b) == Some(Ordering::Greater), *target, pos_of, *offset, pc);
                }
                abc::Op::IfGe { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        matches!(Value::compare(&a, &b), Some(Ordering::Greater | Ordering::Equal)),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfStrictEq { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        self.xml_values_strict_eq(&a, &b),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfStrictNe { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        !self.xml_values_strict_eq(&a, &b),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::LookupSwitch { default_offset, case_offsets } => {
                    let v = pop!(stack, *offset);
                    let n = v.as_int32();
                    let mut target = *default_offset;
                    for (i, case_off) in case_offsets.iter().enumerate() {
                        if i as i32 == n {
                            target = *case_off;
                            break;
                        }
                    }
                    branch!(true, target, pos_of, *offset, pc);
                }

                // -- scope stack --
                abc::Op::PushScope | abc::Op::PushWith => {
                    let v = pop!(stack, *offset);
                    match v {
                        Value::Object(id) => {
                            let narrow = match self.pending_coerce.take() {
                                Some((oid, cls)) if oid == id => Some(cls),
                                _ => None,
                            };
                            self.scopes.push(id);
                            self.scope_static.push(narrow);
                        }
                        Value::Number(number) => {
                            let id = self.heap.allocate(ScriptObject {
                                prototype: self.class_proto_obj("Number"),
                                ..Default::default()
                            });
                            self.heap.set_prop(
                                id,
                                Rc::from("__scope_primitive"),
                                Value::Number(number),
                            );
                            self.scopes.push(id);
                            self.scope_static.push(None);
                        }
                        Value::String(text) => {
                            let id = self.heap.allocate(ScriptObject {
                                prototype: self.class_proto_obj("String"),
                                ..Default::default()
                            });
                            self.heap.set_prop(
                                id,
                                Rc::from("__scope_primitive"),
                                Value::String(text),
                            );
                            self.scopes.push(id);
                            self.scope_static.push(None);
                        }
                        Value::Bool(boolean) => {
                            let id = self.heap.allocate(ScriptObject {
                                prototype: self.class_proto_obj("Boolean"),
                                ..Default::default()
                            });
                            self.heap.set_prop(
                                id,
                                Rc::from("__scope_primitive"),
                                Value::Bool(boolean),
                            );
                            self.scopes.push(id);
                            self.scope_static.push(None);
                        }
                        value @ (Value::Null | Value::Undefined) => {
                            return Err(self.null_or_undefined_error(&value, *offset));
                        }
                    }
                }
                abc::Op::PopScope => {
                    if self.scopes.pop().is_none() {
                        return Err(Avm2Error::StackUnderflow { offset: *offset });
                    }
                    self.scope_static.pop();
                }
                abc::Op::GetScopeObject { index } => {
                    // Index the CURRENT activation's scope frame only
                    // (`scopes[frame_base..]`), never caller frames — Ruffle's
                    // `scope_frame() = scope_stack[scope_depth..]`.
                    let i = frame_base + *index as usize;
                    let s = if i < self.scopes.len() {
                        self.scopes[i]
                    } else if self.scopes.is_empty() {
                        // Top-level safety net: no scopes at all -> global.
                        self.global_scope
                    } else {
                        return Err(Avm2Error::InvalidIndex {
                            what: "scope object",
                            index: u32::from(*index),
                            offset: *offset,
                        });
                    };
                    stack.push(Value::Object(s));
                }
                abc::Op::FindProperty { index } => {
                    // Lazy-name kinds pop the runtime name off the stack
                    // (no receiver); static kinds read it from the pool.
                    let name = self.pop_multiname_scope_key_vm(abc, *index, &mut stack, *offset)?;
                    let s = self.find_scope_object(abc, &name).unwrap_or(self.script_global);
                    stack.push(Value::Object(s));
                }
                abc::Op::FindPropStrict { index } => {
                    let name = self.pop_multiname_scope_key_vm(abc, *index, &mut stack, *offset)?;
                    let s = match self.find_scope_object(abc, &name) {
                        Some(s) => s,
                        None => {
                            let local = name.rsplit("::").next().unwrap_or(&name);
                            let err = self.new_error_obj(
                                "ReferenceError",
                                &format!(
                                    "Error #1065: Variable {local} is not defined."
                                ),
                                1065,
                            );
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                        }
                    };
                    stack.push(Value::Object(s));
                }
                abc::Op::InitProperty { index } => {
                    let attribute = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameA { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                            | Some(abc::Multiname::RTQNameLA { .. })
                            | Some(abc::Multiname::QNameA { .. })
                    );
                    let v = pop!(stack, *offset);
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let base = pop!(stack, *offset);
                    if std::env::var("RF_DEBUG_RENDER").is_ok() && self.frames.last().map(|f| f.method == 59).unwrap_or(false) {
                        eprintln!("RF_INIT idx={index} name={name:?} v={v:?} base={base:?} mn={:?}", abc.multiname(*index));
                    }
                    match base {
                        Value::Object(id) => {
                            if std::env::var("RF_ROWINFO").is_ok() && name == "rowInfo" {
                                eprintln!("RF_ROWINFO Init m={} off={} id={id:?} v={v:?} pre={:?}", body.method, offset, self.heap.get(id).map(|o| o.slot_names.iter().zip(o.slots.iter()).filter(|(n,_)| &***n == "rowInfo").map(|(n,v)| (n.to_string(), format!("{v:?}"))).collect::<Vec<_>>()));
                            }
                            // `initproperty` initializes traits and may write
                            // `const` ones (field initializers, corpus
                            // stage3d_*); only SetProperty enforces #1074.
                            if !self.init_property_const_slot(id, &name, v.clone()) {
                                self.set_property_xml_aware(
                                    abc, id, &name, v, attribute, *offset,
                                )?
                            }
                        }
                        value @ (Value::Null | Value::Undefined) => {
                            return Err(self.null_or_undefined_error(&value, *offset));
                        }
                        _ => return Err(self.null_reference_error(*offset)),
                    }
                }
                abc::Op::DeleteProperty { index } => {
                    let lazy_key = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameL { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameL)
                            | Some(abc::Multiname::RTQNameLA)
                            | Some(abc::Multiname::RTQName { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                    );
                    let valid_dyn_ns = multiname_valid_dynamic_name(abc, *index);
                    let (name, dict_key) = if lazy_key {
                        let preserve_object_key = self.dynamic_key_preserves_object_identity(&stack);
                        let key = self.pop_dynamic_key(abc, *index, &mut stack, *offset, preserve_object_key)?;
                        let legacy = key.legacy.clone();
                        (legacy, Some(key))
                    } else {
                        (pop_multiname_name(abc, *index, &mut stack, *offset)?, None)
                    };
                    let base = pop!(stack, *offset);
                    if let Value::Object(id) = &base {
                        if self.xml_state(*id).is_some() {
                            let attribute = matches!(
                                abc.multiname(*index),
                                Some(abc::Multiname::MultinameA { .. })
                                    | Some(abc::Multiname::MultinameLA { .. })
                                    | Some(abc::Multiname::RTQNameA { .. })
                                    | Some(abc::Multiname::RTQNameLA { .. })
                                    | Some(abc::Multiname::QNameA { .. })
                            );
                            let removed = self.xml_delete_property(*id, &name, attribute);
                            stack.push(Value::Bool(removed));
                            pc += 1;
                            continue;
                        }
                    }
                    match base {
                        Value::Object(id) => {
                            if let Some(key) = dict_key {
                                if self.is_dictionary_obj(id) {
                                    let ok = if valid_dyn_ns
                                        || matches!(key.kind, DynPropKeyKind::Object(_))
                                    {
                                        self.dict_delete_key(id, &key)
                                    } else {
                                        false
                                    };
                                    stack.push(Value::Bool(ok));
                                } else if self.object_is_proxy(id) {
                                    let prop_key = match &key.kind {
                                        DynPropKeyKind::Namespaced(q) => q.clone(),
                                        _ => key.legacy.clone(),
                                    };
                                    let q = self.qname_value_for_key(&key);
                                    let removed = self.proxy_delete_property(
                                        abc, id, &prop_key, q, *offset,
                                    )?;
                                    stack.push(Value::Bool(removed));
                                } else {
                                    let is_vec = self.heap.get(id).map(|o| o.vector.is_some()).unwrap_or(false);
                                    let is_ba_index = self
                                        .heap
                                        .get(id)
                                        .map(|o| o.bytearray.is_some())
                                        .unwrap_or(false);
                                    if is_vec {
                                        stack.push(Value::Bool(true));
                                    } else if is_ba_index {
                                        stack.push(Value::Bool(false));
                                    } else {
                                        let is_array_element = self
                                            .heap
                                            .get(id)
                                            .map(|o| o.is_array && array_index_from_key(&name).is_some())
                                            .unwrap_or(false);
                                        let is_trait = self.object_delete_is_trait(id, &name);
                                        // AVM2 `delete` reports success for any
                                        // dynamic name (even a missing one);
                                        // only fixed traits fail (Ruffle
                                        // `delete_property_local`).
                                        self.heap.delete_prop(id, &name);
                                        stack.push(Value::Bool(!is_trait || is_array_element));
                                    }
                                }
                            } else {
                                let is_vec = self.heap.get(id).map(|o| o.vector.is_some()).unwrap_or(false);
                                if is_vec {
                                    // Flash never deletes vector elements; the
                                    // operation always reports success.
                                    stack.push(Value::Bool(true));
                                } else if self.is_dictionary_obj(id) {
                                    self.heap.delete_prop(id, &name);
                                    stack.push(Value::Bool(true));
                                } else if self.object_is_proxy(id) {
                                    let q = self.qname_value_for_multiname(abc, *index);
                                    let removed = self.proxy_delete_property(
                                        abc, id, &name, q, *offset,
                                    )?;
                                    stack.push(Value::Bool(removed));
                                } else {
                                    let is_array_element = self
                                        .heap
                                        .get(id)
                                        .map(|o| o.is_array && array_index_from_key(&name).is_some())
                                        .unwrap_or(false);
                                    let is_trait = self.object_delete_is_trait(id, &name);
                                    // AVM2 `delete` reports success for any
                                    // dynamic name (even a missing one);
                                    // only fixed traits fail.
                                    self.heap.delete_prop(id, &name);
                                    stack.push(Value::Bool(!is_trait || is_array_element));
                                }
                            }
                        }
                        _ if matches!(&base, Value::Number(_) | Value::String(_) | Value::Bool(_)) => {
                            let class = match &base {
                                Value::Number(_) => "Number",
                                Value::String(_) => "String",
                                Value::Bool(_) => "Boolean",
                                _ => "Object",
                            };
                            let local = name.rsplit(&['.', ':'][..]).next().unwrap_or(&name);
                            let err = self.new_error_obj(
                                "ReferenceError",
                                &format!("Error #1120: Cannot delete property {local} on {class}."),
                                1120,
                            );
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                        }
                        value @ (Value::Null | Value::Undefined) => {
                            return Err(self.null_or_undefined_error(&value, *offset));
                        }
                        _ => return Err(self.null_reference_error(*offset)),
                    }
                }

                // -- for..in / for..each..in enumeration --
                abc::Op::HasNext => {
                    let cur_val = pop!(stack, *offset);
                    let value = pop!(stack, *offset);
                    let cur = cur_val.as_number() as i32;
                    let next = match &value {
                        Value::Object(id) if self.object_is_proxy(*id) => {
                            self.proxy_next_name_index(
                                abc,
                                *id,
                                cur.max(0) as u32,
                                *offset,
                            )?
                        }
                        _ => {
                            if cur < 0 {
                                0
                            } else {
                                self.next_enumerant(&value, cur as u32)
                            }
                        }
                    };
                    stack.push(Value::Number(next as f64));
                }
                abc::Op::NextName => {
                    let cur_val = pop!(stack, *offset);
                    let value = pop!(stack, *offset);
                    let cur = cur_val.as_number() as i32;
                    let name = if cur <= 0 {
                        None
                    } else {
                        match &value {
                            Value::Object(id) if self.object_is_proxy(*id) => Some(
                                self.call_proxy_hook(
                                    abc,
                                    *id,
                                    "nextName",
                                    vec![Value::Number(cur as f64)],
                                    *offset,
                                )?,
                            ),
                            Value::Object(id) => self
                                .enum_entry_at(*id, cur as usize)
                                .map(|(k, _)| k),
                            _ => None,
                        }
                    };
                    match name {
                        Some(k) => stack.push(k),
                        None => stack.push(Value::Null),
                    }
                }
                abc::Op::NextValue => {
                    let cur_val = pop!(stack, *offset);
                    let value = pop!(stack, *offset);
                    let cur = cur_val.as_number() as i32;
                    let out = if cur <= 0 {
                        Value::Undefined
                    } else {
                        match &value {
                            Value::Object(id) if self.object_is_proxy(*id) => {
                                self.call_proxy_hook(
                                    abc,
                                    *id,
                                    "nextValue",
                                    vec![Value::Number(cur as f64)],
                                    *offset,
                                )?
                            }
                            Value::Object(id) => self
                                .enum_entry_at(*id, cur as usize)
                                .map(|(_, v)| v)
                                .unwrap_or(Value::Undefined),
                            _ => Value::Undefined,
                        }
                    };
                    stack.push(out);
                }
                abc::Op::HasNext2 { object_register, index_register } => {
                    let cur = locals
                        .get(*index_register as usize)
                        .map(|v| v.as_number() as i32)
                        .unwrap_or(0);
                    if cur < 0 {
                        stack.push(Value::Bool(false));
                    } else {
                        let object = locals
                            .get(*object_register as usize)
                            .cloned()
                            .unwrap_or(Value::Undefined);
                        let next = match &object {
                            Value::Object(id) if self.object_is_proxy(*id) => {
                                self.proxy_next_name_index(
                                    abc,
                                    *id,
                                    cur as u32,
                                    *offset,
                                )?
                            }
                            _ => self.next_enumerant(&object, cur as u32),
                        };
                        if next == 0 {
                            stack.push(Value::Bool(false));
                            if let Some(l) = locals.get_mut(*index_register as usize) {
                                *l = Value::Number(0.0);
                            }
                            if let Some(l) = locals.get_mut(*object_register as usize) {
                                *l = Value::Null;
                            }
                        } else {
                            stack.push(Value::Bool(true));
                            if let Some(l) = locals.get_mut(*index_register as usize) {
                                *l = Value::Number(next as f64);
                            }
                            if let Some(l) = locals.get_mut(*object_register as usize) {
                                *l = object;
                            }
                        }
                    }
                }

                // -- fixed slots --
                abc::Op::GetSlot { index } => {
                    let base = pop!(stack, *offset);
                    // ABC slot operands are 1-based; the absolute 0-based slot
                    // index is `index - 1` (index 0 is a verify error).
                    let i = index
                        .checked_sub(1)
                        .ok_or(Avm2Error::InvalidIndex { what: "slot", index: *index, offset: *offset })?;
                    match base {
                        Value::Object(id) => {
                            let eff_i = if id == self.script_global {
                                i.saturating_add(script_slot_base)
                            } else {
                                i
                            };
                            let v = self
                                .heap
                                .get(id)
                                .and_then(|o| o.slots.get(eff_i as usize))
                                .cloned()
                                .unwrap_or(Value::Undefined);
                            stack.push(v);
                        }
                        value @ (Value::Null | Value::Undefined) => {
                            return Err(self.null_or_undefined_error(&value, *offset));
                        }
                        _ => return Err(self.null_reference_error(*offset)),
                    }
                }
                abc::Op::SetSlot { index } => {
                    let v = pop!(stack, *offset);
                    let base = pop!(stack, *offset);
                    // ABC slot operands are 1-based; the absolute 0-based slot
                    // index is `index - 1` (index 0 is a verify error).
                    let i = index
                        .checked_sub(1)
                        .ok_or(Avm2Error::InvalidIndex { what: "slot", index: *index, offset: *offset })?;
                    match base {
                        Value::Object(id) => {
                            let eff_i = if id == self.script_global {
                                i.saturating_add(script_slot_base)
                            } else {
                                i
                            };
                            // Typed slots coerce on write (catch variables
                            // included: storing a non-Error into
                            // `catch (e:Error)`'s slot throws #1034).
                            let v = match self
                                .slot_types
                                .get(&(id, eff_i as usize + 1))
                                .cloned()
                            {
                                Some(tname) => {
                                    self.coerce_to_type_value(abc, &v, &tname, *offset)?
                                }
                                None => v,
                            };
                            match self.heap.get_mut(id) {
                                Some(o) if (eff_i as usize) < o.slots.len() => o.slots[eff_i as usize] = v,
                                Some(_) => {
                                    return Err(Avm2Error::InvalidIndex { what: "slot", index: *index, offset: *offset });
                                }
                                None => {
                                    return Err(Avm2Error::InvalidIndex { what: "slot", index: id.0, offset: *offset });
                                }
                            }
                        }
                        value @ (Value::Null | Value::Undefined) => {
                            return Err(self.null_or_undefined_error(&value, *offset));
                        }
                        _ => return Err(self.null_reference_error(*offset)),
                    }
                }

                // -- superclass access --
                abc::Op::GetSuper { index } => {
                    let base = pop!(stack, *offset);
                    // Ruffle coerces the receiver to the bound superclass
                    // before resolving the super member.
                    let base = self.coerce_super_receiver(abc, base, *offset)?;
                    let name = multiname_property_name(abc, *index).ok_or(Avm2Error::InvalidIndex {
                        what: "multiname",
                        index: *index,
                        offset: *offset,
                    })?;
                    let v = match base.clone() {
                        Value::Object(id) => match self.executing_super_proto_of(id) {
                            Some(proto) => {
                                if name == "prototype" {
                                    // `super.prototype` is the bound
                                    // superclass's prototype object (its
                                    // class-side `prototype` — Ruffle
                                    // `ClassObject::get_super`), not the
                                    // receiver's own `prototype` prop
                                    // (corpus `supercalls_weird`).
                                    Value::Object(proto)
                                } else if let Some(getter) = self.lookup_accessor_from(proto, &name, true) {
                                    self.call_value(abc, getter, base, Vec::new(), *offset)?
                                } else if self.lookup_accessor_from(proto, &name, false).is_some() {
                                    // Reading a write-only super setter raises
                                    // #1077 (corpus `class_supercalls_errors`:
                                    // e4 `trace(super.setter)`).
                                    let cls_name = self
                                        .cur_class
                                        .last()
                                        .and_then(|c| self.class_idx_by_obj.get(c).copied())
                                        .and_then(|ci| self.classes[ci].super_idx)
                                        .map(|si| self.classes[si].name.to_string())
                                        .unwrap_or_else(|| "Object".to_string());
                                    let err = self.new_error_obj(
                                        "ReferenceError",
                                        &format!(
                                            "Error #1077: Illegal read of write-only property {name} on {cls_name}."
                                        ),
                                        1077,
                                    );
                                    return Err(Avm2Error::Threw {
                                        value: err,
                                        offset: *offset,
                                    });
                                } else if name == "length"
                                    && self.heap.get(id).map(|o| o.is_array).unwrap_or(false)
                                {
                                    Value::Number(self.array_length_of(id) as f64)
                                } else if let Some(v) = self
                                    .heap
                                    .get(id)
                                    .and_then(|o| {
                                        // Super reads resolve against the
                                        // SUPERCLASS's slot (the stacked
                                        // layout keeps inherited slots
                                        // first) — `super.varSlot2` must
                                        // read SupercallTest's shadowed
                                        // slot, not Test's (corpus
                                        // `class_supercalls_errors`).
                                        if let Some(i) = o.slot_names.iter().position(|n| &**n == name) {
                                            o.slots.get(i).cloned()
                                        } else {
                                            o.props
                                                .iter()
                                                .find(|(k, _)| &**k == name)
                                                .map(|(_, v)| v.clone())
                                        }
                                    })
                                {
                                    // Slots and dynamic instance properties (including
                                    // native display flags like `visible`) live on the
                                    // instance, not just the superclass prototype.
                                    v
                                } else if self.object_is_display(id) {
                                    // Native display properties like DisplayObjectContainer's
                                    // `numChildren` are computed from DisplayObject, not stored
                                    // on the prototype (whose placeholder is stale).
                                    match self.display_get_prop(abc, id, &name, *offset)? {
                                        Some(v) => v,
                                        None => self.heap.lookup(proto, &name).unwrap_or(Value::Undefined),
                                    }
                                } else {
                                    self.heap.lookup(proto, &name).unwrap_or(Value::Undefined)
                                }
                            }
                            None => self.proto_super_lookup(id, &name).unwrap_or(Value::Undefined),
                        },
                        _ => return Err(self.null_reference_error(*offset)),
                    };
                    stack.push(v);
                }
                abc::Op::SetSuper { index } => {
                    let v = pop!(stack, *offset);
                    let base = pop!(stack, *offset);
                    // Ruffle coerces the receiver to the bound superclass
                    // before resolving the super member.
                    let base = self.coerce_super_receiver(abc, base, *offset)?;
                    let name = multiname_property_name(abc, *index).ok_or(Avm2Error::InvalidIndex {
                        what: "multiname",
                        index: *index,
                        offset: *offset,
                    })?;
                    if let Value::Object(id) = base {
                        let mut done = false;
                        if let Some(proto) = self.executing_super_proto_of(id) {
                            if let Some(setter) = self.lookup_accessor_from(proto, &name, false) {
                                self.call_value(abc, setter, Value::Object(id), vec![v.clone()], *offset)?;
                                done = true;
                            }
                        }
                        if !done {
                            if self.heap.get(id).map(|o| o.is_array).unwrap_or(false) {
                                if name == "length" {
                                    self.array_set_len(id, v.as_uint32() as usize);
                                    done = true;
                                }
                            }
                        }
                        if !done
                            && self.object_is_display(id)
                            && !self.object_has_own_slot(id, &name)
                        {
                            if self.display_set_prop(id, &name, &v, *offset)? {
                                done = true;
                            }
                        }
                        if !done {
                            // Super writes target the superclass's slot
                            // (inherited slots are first in the stacked
                            // layout) — `super.varSlot2 = 8` leaves the
                            // derived shadow slot untouched.
                            let slot_i = self
                                .heap
                                .get(id)
                                .and_then(|o| o.slot_names.iter().position(|n| &**n == name));
                            if let Some(i) = slot_i {
                                if let Some(o) = self.heap.get_mut(id) {
                                    if let Some(slot) = o.slots.get_mut(i) {
                                        *slot = v.clone();
                                        done = true;
                                    }
                                }
                            }
                        }
                        if !done {
                            self.set_dynamic_prop(id, &name, v);
                        }
                    } else {
                        return Err(Avm2Error::NotAnObject { offset: *offset });
                    }
                }

                // -- construction / super calls --
                abc::Op::NewClass { index } => {
                    let super_val = pop!(stack, *offset);
                    let base_obj = match &super_val {
                        Value::Null | Value::Undefined => None,
                        Value::Object(id) if self.class_idx_by_obj.contains_key(id) => Some(*id),
                        Value::String(s) => {
                            let err = self.new_error_obj(
                                "TypeError",
                                &format!("Error #1034: Type Coercion failed: cannot convert \"{s}\" to Class."),
                                1034,
                            );
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                        }
                        other => {
                            let desc = self.value_to_string(other);
                            let err = self.new_error_obj(
                                "TypeError",
                                &format!("Error #1034: Type Coercion failed: cannot convert {desc} to Class."),
                                1034,
                            );
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                        }
                    };
                    let declared_super_name = abc
                        .instances
                        .get(*index as usize)
                        .and_then(|inst| multiname_name(abc, inst.super_name))
                        .unwrap_or_default();
                    let declared_super_ci = if declared_super_name.is_empty() {
                        None
                    } else {
                        self.caller_application_domain()
                            .and_then(|domain| {
                                self.domain_definition_ci(domain, &declared_super_name)
                            })
                            .or_else(|| {
                                self.class_by_name.get(declared_super_name.as_str()).copied()
                            })
                    };
                    let base_ci = base_obj.and_then(|o| self.class_idx_by_obj.get(&o).copied());
                    let super_matches = match (base_ci, declared_super_ci) {
                        (None, None) => true,
                        // A null base is how forward-referenced classes are
                        // emitted; create_class resolves the declared super.
                        (None, Some(_)) => true,
                        (Some(b), Some(d)) => {
                            b == d
                                || self.class_qualified_name(b)
                                    == self.class_qualified_name(d)
                        }
                        _ => false,
                    };
                    if !super_matches {
                        let err = self.new_error_obj(
                            "VerifyError",
                            "Error #1108: The OP_newclass opcode was used with the incorrect base class.",
                            1108,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    let class_obj = self.create_class(abc, *index, base_obj)?;
                    // The class-definition scope chain (global + the pushed
                    // superclass objects) is the outer scope of the class's
                    // methods (`getouterscope`).
                    if let Some(&ci) = self.class_idx_by_obj.get(&class_obj) {
                        self.classes[ci].class_scope = self.scopes.clone();
                        // First activation runs the class initializer (once).
                        self.init_class(abc, ci)?;
                    }
                    stack.push(Value::Object(class_obj));
                }
                abc::Op::Construct { num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let callee = pop!(stack, *offset);
                    let class_id = match callee {
                        Value::Object(id) if self.class_idx_by_obj.contains_key(&id) => Some(id),
                        _ => None,
                    };
                    let result = match class_id {
                        Some(id) => self.construct_instance(abc, id, args, *offset)?,
                        None => self.construct_value(abc, callee, args, *offset)?,
                    };
                    stack.push(result);
                }
                abc::Op::ConstructProp { index, num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let base = pop!(stack, *offset);
                    if matches!(base, Value::Null | Value::Undefined) {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1009: Cannot access a property or method of a null object reference.",
                            1009,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    // Dynamic and static names both resolve on boxed
                    // primitives; only a non-constructor result throws.
                    let target = self.resolve_property(abc, &base, &name, *offset)?;
                    let constructible = match &target {
                        Value::Object(id) => {
                            self.class_idx_by_obj.contains_key(id)
                                || self.heap.get(*id).map(|o| o.is_function_obj).unwrap_or(false)
                        }
                        _ => false,
                    };
                    if !constructible {
                        // TypeError #1007: Instantiation attempted on a
                        // non-constructor.
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1007: Instantiation attempted on a non-constructor.",
                            1007,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    let v = self.construct_value(abc, target, args, *offset)?;
                    stack.push(v);
                }
                abc::Op::NewObject { num_args } => {
                    // `newobject N` creates an object; N > 0 pops N
                    // (name, value) pairs (value on top) as initial
                    // properties.
                    let n = *num_args as usize;
                    if n > stack.len() / 2 {
                        return Err(Avm2Error::StackUnderflow { offset: *offset });
                    }
                    let mut props = Vec::with_capacity(n);
                    for _ in 0..n {
                        let value = stack.pop().ok_or(Avm2Error::StackUnderflow { offset: *offset })?;
                        let name = stack.pop().ok_or(Avm2Error::StackUnderflow { offset: *offset })?;
                        props.push((name.as_string(), value));
                    }
                    let obj_proto = self.class_proto_obj("Object");
                    let id = self.heap.allocate(ScriptObject {
                        prototype: obj_proto,
                        ..Default::default()
                    });
                    for (k, v) in props {
                        self.heap.set_prop(id, Rc::from(k.as_str()), v);
                    }
                    stack.push(Value::Object(id));
                }
                abc::Op::NewArray { num_args } => {
                    // `newarray N` creates an array; N > 0 pops N element
                    // values (last pushed = first element).
                    let n = *num_args as usize;
                    if n > stack.len() {
                        return Err(Avm2Error::StackUnderflow { offset: *offset });
                    }
                    let mut elems: Vec<Value> = Vec::with_capacity(n);
                    for _ in 0..n {
                        elems.push(stack.pop().ok_or(Avm2Error::StackUnderflow { offset: *offset })?);
                    }
                    elems.reverse();
                    let inst = self.new_array_with(elems, Some(n));
                    stack.push(inst);
                }
                abc::Op::NewActivation => {
                    // `newactivation` creates this method's activation record:
                    // a fresh object (no prototype) with the method body's
                    // activation-class traits installed as named slots in
                    // order, so `getslot`/`setslot` by index and lookup by
                    // name both resolve. See Ruffle `Class::for_activation`
                    // / `op_new_activation` (body.traits are Slot/Const only).
                    let id = self.heap.allocate(ScriptObject {
                        is_activation: true,
                        ..Default::default()
                    });
                    for tr in body.traits.iter() {
                        self.install_trait(abc, id, tr, None, 0)?;
                    }
                    stack.push(Value::Object(id));
                }
                abc::Op::NewCatch { index } => {
                    // Catch activation object: no prototype, one slot whose
                    // name is the exception's variable multiname (1-based
                    // slot 1). The catch block stores the thrown value into
                    // it with `Swap; SetSlot 1` and reads it via GetSlot.
                    let mut obj = ScriptObject::default();
                    let mut catch_type: Option<String> = None;
                    if let Some(ex) = body.exceptions.get(*index as usize) {
                        if ex.variable_name != 0 {
                            if let Some(name) = multiname_name(abc, ex.variable_name) {
                                if !name.is_empty() {
                                    // Catch objects are sealed with no
                                    // prototype: missing-property lookups
                                    // throw #1069 naming the variable.
                                    obj.sealed_name = Some(Rc::from(name.as_str()));
                                    obj.slot_names.push(Rc::from(name.as_str()));
                                    // Typed catch variables default to their
                                    // type's default (class types -> null).
                                    obj.slots
                                        .push(default_slot_value(abc, ex.type_name));
                                    catch_type = multiname_name(abc, ex.type_name)
                                        .filter(|n| !n.is_empty() && n != "*");
                                }
                            }
                        }
                    }
                    let id = self.heap.allocate(obj);
                    // The catch variable is a *typed* slot: assignments to it
                    // coerce to the declared type (`catch (e:Error)` storing a
                    // String throws TypeError #1034).
                    if let Some(tname) = catch_type {
                        self.slot_types.insert((id, 1), tname);
                    }
                    stack.push(Value::Object(id));
                }
                abc::Op::ConstructSuper { num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let this_local = locals.get(0).cloned().unwrap_or(Value::Undefined);
                    // (the null-receiver check runs after super-class
                    // resolution below, matching the corpus's error order)
                    // Script/class initializers are associated with a synthetic
                    // global class whose superclass is Object. Some tests place
                    // constructor-like bytecode in the script initializer; its
                    // `constructsuper` initializes Object and is otherwise a
                    // no-op in this VM.
                    let si_opt = if let Some(&cur) = self.cur_class.last() {
                        let ci = *self.class_idx_by_obj.get(&cur).ok_or(Avm2Error::InvalidIndex {
                            what: "super class",
                            index: cur.0,
                            offset: *offset,
                        })?;
                        Some(self.classes[ci].super_idx.ok_or(Avm2Error::InvalidIndex {
                            what: "super class",
                            index: 0,
                            offset: *offset,
                        })?)
                    } else if matches!(&this_local, Value::Object(id) if *id == self.script_global || self.current_domain_global() == Some(*id)) {
                        // Script initializers have no ABC class object, but
                        // their implicit superclass is Object. Direct calls
                        // without a class/receiver still take the error path.
                        self.class_by_name.get("Object").copied()
                    } else {
                        return Err(Avm2Error::InvalidIndex {
                            what: "super class",
                            index: 0,
                            offset: *offset,
                        });
                    };
                    if let Some(si) = si_opt {
                    // Compiled code pushes the receiver explicitly before
                    // `constructsuper` (`GetLocal 0` for `super()`);
                    // hand-written bodies may omit the push and mean `this`.
                    let this = match stack.pop() {
                        Some(v) => v,
                        None => this_local,
                    };
                    let deferred_this = match &this {
                        Value::Object(id) => Some(*id),
                        _ => None,
                    };
                    if matches!(this, Value::Null | Value::Undefined) {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1009: Cannot access a property or method of a null object reference.",
                            1009,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    let super_class = self.classes[si].class_obj;
                    let ctor = self.classes[si].ctor;
                    let super_abc = self
                        .abcs
                        .get(self.classes[si].abc_id as usize)
                        .cloned()
                        .unwrap_or_else(|| Rc::new(abc.clone()));
                    let has_body = super_abc.method_bodies.iter().any(|b| b.method == ctor);
                    if has_body {
                        self.cur_class.push(super_class);
                        let r = self.call_method(&super_abc, ctor, this, args);
                        self.cur_class.pop();
                        r?;
                    } else if &*self.classes[si].name == "Array" {
                        if let Value::Object(id) = this {
                            self.frames.push(FrameInfo {
                                abc_id: 0,
                                method: 0,
                                class: None,
                                builtin: Some("Array()"),
                            });
                            let r = self.init_array_instance(&super_abc, id, &args, *offset);
                            self.frames.pop();
                            r?;
                        }
                    } else if self.class_is_error(si) {
                        if let Value::Object(id) = this {
                            let msg = match args.first() {
                                None | Some(Value::Undefined) => String::new(),
                                Some(v) => self.value_to_string(v),
                            };
                            let id_num = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                            let proto = self.classes[si].proto_obj;
                            let name = self
                                .heap
                                .lookup(proto, "name")
                                .map(|v| self.value_to_string(&v))
                                .unwrap_or_else(|| self.classes[si].name.to_string());
                            self.heap.set_prop(id, Rc::from("message"), Value::String(Rc::from(msg)));
                            self.heap.set_prop(id, Rc::from("name"), Value::String(Rc::from(name)));
                            self.heap.set_prop(id, Rc::from("errorID"), Value::Number(id_num as f64));
                        }
                    } else if self.class_is_event(si) {
                        if let Value::Object(id) = this {
                            self.init_event_props(id, &args);
                        }
                    } else if &*self.classes[si].name == "BitmapData" {
                        if let Value::Object(id) = this {
                            let has_asset = self
                                .heap
                                .get(id)
                                .map(|o| o.bitmap_data.is_some())
                                .unwrap_or(false);
                            if self.bitmapdata_early_invalid.contains(&id) || !has_asset {
                                self.init_bitmapdata_instance(id, &args, *offset)?;
                            }
                        }
                    } else if &*self.classes[si].name == "Bitmap" {
                        if let Value::Object(id) = this {
                            let has_data = self
                                .heap
                                .get(id)
                                .and_then(|o| o.bitmap.as_ref())
                                .map(|b| b.bitmap_data.is_some())
                                .unwrap_or(false);
                            if !has_data {
                                self.init_bitmap_instance(id, &args, *offset)?;
                            }
                        }
                    } else if &*self.classes[si].name == "Sound" {
                        if let Value::Object(id) = this {
                            self.init_sound_instance(id, &args);
                        }
                    } else if self.class_is_kind(si, "TextJustifier") {
                        if let Value::Object(id) = this {
                            self.init_text_justifier_instance(&super_abc, id, &args, *offset)?;
                        }
                    }
                    if let Some(id) = deferred_this {
                        if let Some(display) = self.heap.display_object_mut(id) {
                            display.avm2_constructed = true;
                        }
                        self.construct_deferred_timeline_children(id)?;
                    }
                    }
                }
                abc::Op::CallSuper { index, num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let this = pop!(stack, *offset);
                    // Ruffle coerces the receiver to the bound superclass
                    // before resolving the super member.
                    let this = self.coerce_super_receiver(abc, this, *offset)?;
                    if matches!(this, Value::Null | Value::Undefined) {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1009: Cannot access a property or method of a null object reference.",
                            1009,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    let name = multiname_property_name(abc, *index).ok_or(Avm2Error::InvalidIndex {
                        what: "multiname",
                        index: *index,
                        offset: *offset,
                    })?;
                    // Stub superclasses from playerglobal may not implement
                    // every method; treat a missing super method as a no-op
                    // instead of aborting the whole load.
                    let f = self.super_call_callee(abc, &this, &name, *offset)?;
                    let r = self.call_value(abc, f, this, args, *offset)?;
                    stack.push(r);
                }
                abc::Op::CallSuperVoid { index, num_args } => {
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let this = pop!(stack, *offset);
                    // Ruffle coerces the receiver to the bound superclass
                    // before resolving the super member.
                    let this = self.coerce_super_receiver(abc, this, *offset)?;
                    if matches!(this, Value::Null | Value::Undefined) {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1009: Cannot access a property or method of a null object reference.",
                            1009,
                        );
                        return Err(Avm2Error::Threw { value: err, offset: *offset });
                    }
                    let name = multiname_property_name(abc, *index).ok_or(Avm2Error::InvalidIndex {
                        what: "multiname",
                        index: *index,
                        offset: *offset,
                    })?;
                    let f = self.super_call_callee(abc, &this, &name, *offset)?;
                    self.call_value(abc, f, this, args, *offset)?;
                }

                // -- negated comparison branches (logical negation of the
                // positive IfGe/IfGt/IfLe/IfLt; NaN takes the negated branch) --
                abc::Op::IfNge { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        !matches!(Value::compare(&a, &b), Some(Ordering::Greater | Ordering::Equal)),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfNgt { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        !matches!(Value::compare(&a, &b), Some(Ordering::Greater)),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfNle { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        !matches!(Value::compare(&a, &b), Some(Ordering::Less | Ordering::Equal)),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }
                abc::Op::IfNlt { offset: target } => {
                    let b = pop!(stack, *offset);
                    let a = pop!(stack, *offset);
                    branch!(
                        !matches!(Value::compare(&a, &b), Some(Ordering::Less)),
                        *target,
                        pos_of,
                        *offset,
                        pc
                    );
                }

                // -- global-slot access (1-based operands, like GetSlot/SetSlot) --
                abc::Op::GetGlobalSlot { index } => {
                    let i = index.checked_sub(1).ok_or(Avm2Error::InvalidIndex {
                        what: "slot",
                        index: *index,
                        offset: *offset,
                    })?;
                    let eff_i = i.saturating_add(script_slot_base);
                    let v = self
                        .heap
                        .get(self.script_global)
                        .and_then(|o| o.slots.get(eff_i as usize))
                        .cloned()
                        .unwrap_or(Value::Undefined);
                    stack.push(v);
                }
                abc::Op::SetGlobalSlot { index } => {
                    let v = pop!(stack, *offset);
                    let i = index.checked_sub(1).ok_or(Avm2Error::InvalidIndex {
                        what: "slot",
                        index: *index,
                        offset: *offset,
                    })?;
                    let eff_i = i.saturating_add(script_slot_base);
                    if let Some(o) = self.heap.get_mut(self.script_global) {
                        while o.slots.len() <= eff_i as usize {
                            o.slots.push(Value::Undefined);
                            o.slot_names.push(Rc::from(""));
                        }
                        o.slots[eff_i as usize] = v;
                    }
                }

                // -- namespace directives --
                abc::Op::Dxns { index } => {
                    self.default_xml_namespace = abc
                        .namespace_name(*index)
                        .unwrap_or("")
                        .to_string();
                }
                abc::Op::DxnsLate => {
                    let value = pop!(stack, *offset);
                    self.default_xml_namespace = match &value {
                        Value::Object(id) => self
                            .heap
                            .get(*id)
                            .and_then(|obj| obj.namespace_uri.clone())
                            .map(|uri| uri.to_string())
                            .unwrap_or_default(),
                        _ => self.coerce_to_string_vm(abc, &value, *offset, 0)?,
                    };
                }
                abc::Op::PushNamespace { value } => {
                    let uri = abc
                        .namespace_name(*value)
                        .unwrap_or("")
                        .to_string();
                    let prefix = if uri.is_empty() {
                        Some(Rc::from(""))
                    } else {
                        None
                    };
                    let proto = self.class_proto_obj("Namespace");
                    let id = self.heap.allocate(ScriptObject {
                        prototype: proto,
                        namespace_uri: Some(Rc::from(uri.as_str())),
                        namespace_prefix: prefix,
                        ..Default::default()
                    });
                    stack.push(Value::Object(id));
                }

                // -- static call: resolve the name against the scope chain /
                // global and invoke it with `this` = global --
                abc::Op::CallStatic { index, num_args } => {
                    // ABC `callstatic` invokes the method-info at `index` with
                    // the receiver taken from the stack (corpus
                    // `getouterscope_two_classobjects` calls both static and
                    // instance methods this way — the operand is a method
                    // index, not a multiname).
                    let args = take_args(&mut stack, *num_args, *offset)?;
                    let recv = pop!(stack, *offset);
                    let Some(owner) = self.method_bound_class(abc, *index) else {
                        return Err(self.method_not_associated_error(abc, *index, *offset));
                    };
                    if !matches!(recv, Value::Null | Value::Undefined) {
                        if let Some(target_ci) = self
                            .classes
                            .iter()
                            .position(|class| class.class_obj == owner)
                        {
                            let matches = if self.method_is_class_trait(abc, *index) {
                                match &recv {
                                    Value::Object(rid) => self
                                        .class_idx_by_obj
                                        .get(rid)
                                        .map(|&rci| self.class_is_or_implements(rci, target_ci, 0))
                                        .unwrap_or(false),
                                    _ => false,
                                }
                            } else {
                                self.value_matches_class_obj(&recv, target_ci)
                            };
                            if !matches {
                                let target = self.class_qualified_name(target_ci);
                                return Err(self.type_coercion_error(&recv, &target, *offset));
                            }
                        }
                    }
                    let fn_id = self.heap.allocate(ScriptObject {
                        script_method: Some(MethodRef {
                            method: *index,
                            class: Some(owner),
                            abc_id: self.abc_id_for(abc),
                        }),
                        ..Default::default()
                    });
                    self.ensure_function_object(fn_id, 0);
                    let result = self.call_value(
                        abc,
                        Value::Object(fn_id),
                        recv,
                        args,
                        *offset,
                    )?;
                    stack.push(result);
                }

                // -- GetOuterScope: a scope-stack slot, falling back to global --
                abc::Op::GetOuterScope { index } => {
                    // The OUTER scope is the chain captured with the callable
                    // (Ruffle `Activation.outer`), not the live scope stack
                    // (`GetScopeObject` indexes that). Plain methods see
                    // their class's definition-time chain (global + pushed
                    // superclass objects); closures carry their captured
                    // chain in `scope_frames`. Out-of-range reads are null.
                    let mut outer: Vec<ObjId> = self
                        .scope_frames
                        .last()
                        .map(|(_, o)| o.clone())
                        .unwrap_or_default();
                    if outer.is_empty() {
                        if let Some(c) = self.method_owner_class(abc, body.method) {
                            if let Some(&ci) = self.class_idx_by_obj.get(&c) {
                                outer = self.classes[ci].class_scope.clone();
                            }
                        }
                    }
                    if outer.is_empty() {
                        outer = vec![self.global_scope];
                    }
                    let v = match outer.get(*index as usize) {
                        Some(&s) => Value::Object(s),
                        None => Value::Null,
                    };
                    stack.push(v);
                }

                // -- FindDef: resolve the multiname against scope/global --
                abc::Op::FindDef { index } => {
                    let name = self.pop_multiname_key_vm(abc, *index, &mut stack, *offset)?;
                    let found = self.lookup_scoped_vm(
                        abc,
                        &name,
                        *offset,
                        !multiname_is_private_qname(abc, *index),
                    )?;
                    if found.is_none() {
                        let local = name.rsplit(&['.', ':'][..]).next().unwrap_or(&name);
                        let err = self.new_error_obj(
                            "ReferenceError",
                            &format!("Error #1065: Variable {local} is not defined."),
                            1065,
                        );
                        return Err(Avm2Error::Threw {
                            value: err,
                            offset: *offset,
                        });
                    }
                    // FindDef returns the defining script's global object,
                    // not the definition's value (which may be a string or a
                    // class object).
                    let global = self
                        .caller_domain_global()
                        .unwrap_or(self.script_global);
                    stack.push(Value::Object(global));
                }

                // -- ApplyType N: consume N type operands, pass the base
                // through untouched --
                abc::Op::ApplyType { num_types } => {
                    let types = take_args(&mut stack, *num_types, *offset)?;
                    let base = pop!(stack, *offset);
                    let is_generic_vector = match &base {
                        Value::Object(id) => self
                            .class_idx_by_obj
                            .get(id)
                            .map(|&ci| &*self.classes[ci].name == "Vector")
                            .unwrap_or(false),
                        _ => false,
                    };
                    if is_generic_vector && types.len() == 1 {
                        let elem = self.vector_elem_from_type_value(&types[0]);
                        let class_obj = self.ensure_vector_class(elem);
                        stack.push(Value::Object(class_obj));
                    } else {
                        stack.push(base);
                    }
                }

                // -- GetDescendants (E4X `..name` / `..@name`) --
                abc::Op::GetDescendants { index } => {
                    let lazy_key = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameL { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameL)
                            | Some(abc::Multiname::RTQNameLA)
                            | Some(abc::Multiname::RTQName { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                    );
                    let name = if lazy_key {
                        let preserve_object_key = self.dynamic_key_preserves_object_identity(&stack);
                        let key = self.pop_dynamic_key(abc, *index, &mut stack, *offset, preserve_object_key)?;
                        match key.kind {
                            DynPropKeyKind::Namespaced(name) | DynPropKeyKind::Str(name) => name,
                            DynPropKeyKind::Object(_) => key.legacy,
                        }
                    } else {
                        multiname_property_name(abc, *index).unwrap_or_default()
                    };
                    let obj = pop!(stack, *offset);
                    let attribute = matches!(
                        abc.multiname(*index),
                        Some(abc::Multiname::MultinameA { .. })
                            | Some(abc::Multiname::MultinameLA { .. })
                            | Some(abc::Multiname::RTQNameA { .. })
                            | Some(abc::Multiname::RTQNameLA { .. })
                            | Some(abc::Multiname::QNameA { .. })
                    );
                    let include_text = match abc.multiname(*index) {
                        Some(abc::Multiname::Multiname { name, .. })
                        | Some(abc::Multiname::MultinameA { name, .. }) => abc
                            .string(*name)
                            .map(|name| name.is_empty() || name == "*")
                            .unwrap_or(false),
                        _ => false,
                    };
                    let value = match obj {
                        Value::Object(id) if self.xml_state(id).is_some() => {
                            let state = self.xml_state(id).unwrap();
                            let nodes = match state.value {
                                avm2_e4x::XmlValue::Node(node) => vec![node],
                                avm2_e4x::XmlValue::List(list) => list.0,
                                _ => Vec::new(),
                            };
                            let result = self.xml_descendant_nodes(
                                &nodes,
                                &name,
                                attribute,
                                include_text,
                            );
                            self.xml_list_wrapper(result, state.settings)
                        }
                        _ => {
                            match self.class_by_name.get(&Rc::from("Array")).copied() {
                                Some(ci) => {
                                    let class_obj = self.classes[ci].class_obj;
                                    self.construct_instance(abc, class_obj, vec![], *offset)?
                                }
                                None => Value::Object(self.heap.allocate(ScriptObject::default())),
                            }
                        }
                    };
                    stack.push(value);
                }

                // -- CheckFilter: the E4X filter operator (`x.(expr)`) type
                // guard. XML/XMLList pass through; anything else throws
                // TypeError #1123 naming the runtime type (null -> #1009).
                abc::Op::CheckFilter => {
                    let v = pop!(stack, *offset);
                    let type_err_name = |name: &str| -> String {
                        format!("Error #1123: Filter operator not supported on type {name}.")
                    };
                    match v {
                        Value::Null => return Err(self.null_reference_error(*offset)),
                        Value::Undefined => return Err(self.undefined_reference_error(*offset)),
                        Value::Object(id) => {
                            let is_xml = self
                                .class_idx_for_instance(id)
                                .map(|ci| {
                                    self.class_is_kind(ci, "XML")
                                        || self.class_is_kind(ci, "XMLList")
                                })
                                .unwrap_or(false);
                            if is_xml {
                                stack.push(Value::Object(id));
                            } else {
                                let name = self
                                    .class_idx_for_instance(id)
                                    .map(|ci| self.classes[ci].name.to_string())
                                    .unwrap_or_else(|| "Object".to_string());
                                let msg = type_err_name(&name);
                                let err = self.new_error_obj("TypeError", &msg, 1123);
                                return Err(Avm2Error::Threw { value: err, offset: *offset });
                            }
                        }
                        other => {
                            let name = match other {
                                Value::Number(_) => "Number",
                                Value::String(_) => "String",
                                Value::Bool(_) => "Boolean",
                                _ => "Object",
                            };
                            let msg = type_err_name(name);
                            let err = self.new_error_obj("TypeError", &msg, 1123);
                            return Err(Avm2Error::Threw { value: err, offset: *offset });
                        }
                    }
                }

                // -- E4X EscapeAttributeValue / EscapeElementValue --
                abc::Op::EscXAttr => {
                    let v = pop!(stack, *offset);
                    let s = self.coerce_to_string_vm(abc, &v, *offset, 0)?;
                    stack.push(Value::String(Rc::from(
                        crate::avm2_xml::escape_attribute_value(&s),
                    )));
                }
                abc::Op::EscXElem => {
                    let v = pop!(stack, *offset);
                    let s = self.coerce_to_string_vm(abc, &v, *offset, 0)?;
                    stack.push(Value::String(Rc::from(
                        crate::avm2_xml::escape_element_value(&s),
                    )));
                }

                // -- AVM2 domain-memory loads (little-endian) --
                abc::Op::Li8 => {
                    let address = pop!(stack, *offset).as_int32();
                    let b = self.domain_memory_read_array::<1>(address, *offset)?;
                    stack.push(Value::Number(f64::from(b[0])));
                }
                abc::Op::Li16 => {
                    let address = pop!(stack, *offset).as_int32();
                    let b = self.domain_memory_read_array::<2>(address, *offset)?;
                    stack.push(Value::Number(f64::from(u16::from_le_bytes(b))));
                }
                abc::Op::Li32 => {
                    let address = pop!(stack, *offset).as_int32();
                    let b = self.domain_memory_read_array::<4>(address, *offset)?;
                    stack.push(Value::Number(f64::from(i32::from_le_bytes(b))));
                }
                abc::Op::Lf32 => {
                    let address = pop!(stack, *offset).as_int32();
                    let b = self.domain_memory_read_array::<4>(address, *offset)?;
                    stack.push(Value::Number(f64::from(f32::from_le_bytes(b))));
                }
                abc::Op::Lf64 => {
                    let address = pop!(stack, *offset).as_int32();
                    let b = self.domain_memory_read_array::<8>(address, *offset)?;
                    stack.push(Value::Number(f64::from_le_bytes(b)));
                }

                // -- AVM2 domain-memory stores: address is popped first. --
                abc::Op::Si8 => {
                    let address = pop!(stack, *offset).as_int32();
                    let value = pop!(stack, *offset).as_int32() as i8;
                    self.domain_memory_write_array(address, [value as u8], *offset)?;
                }
                abc::Op::Si16 => {
                    let address = pop!(stack, *offset).as_int32();
                    let value = pop!(stack, *offset).as_int32() as i16;
                    self.domain_memory_write_array(address, value.to_le_bytes(), *offset)?;
                }
                abc::Op::Si32 => {
                    let address = pop!(stack, *offset).as_int32();
                    let value = pop!(stack, *offset).as_int32();
                    self.domain_memory_write_array(address, value.to_le_bytes(), *offset)?;
                }
                abc::Op::Sf32 => {
                    let address = pop!(stack, *offset).as_int32();
                    let value = pop!(stack, *offset).as_number() as f32;
                    self.domain_memory_write_array(address, value.to_le_bytes(), *offset)?;
                }
                abc::Op::Sf64 => {
                    let address = pop!(stack, *offset).as_int32();
                    let value = pop!(stack, *offset).as_number();
                    self.domain_memory_write_array(address, value.to_le_bytes(), *offset)?;
                }

                // -- sign-extend an int32 from 1/8/16 bits --
                abc::Op::Sxi1 => {
                    let v = pop!(stack, *offset);
                    let n = v.as_number() as i32;
                    let r = if (n & 1) != 0 { -1 } else { 0 };
                    stack.push(Value::Number(r as f64));
                }
                abc::Op::Sxi8 => {
                    let v = pop!(stack, *offset);
                    let n = v.as_number() as i32;
                    stack.push(Value::Number(((n as i8) as i32) as f64));
                }
                abc::Op::Sxi16 => {
                    let v = pop!(stack, *offset);
                    let n = v.as_number() as i32;
                    stack.push(Value::Number(((n as i16) as i32) as f64));
                }

                other => {
                    if std::env::var("RUSTFLASH_DEBUG_AVM2").is_ok() {
                        eprintln!("TEMP unsupported method={} offset={} op={other:?}", body.method, *offset);
                    }
                    return Err(Avm2Error::UnsupportedOpcode { offset: *offset });
                }
            }
            pc += 1;
        }
        Ok(Value::Undefined)
    }
}
