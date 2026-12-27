impl Avm2 {
    fn index_search_eq(&self, value: &Value, search: &Value) -> bool {
        if let (Value::Object(left), Value::Object(right)) = (value, search) {
            if let (Some(left_state), Some(right_state)) =
                (self.xml_state(*left), self.xml_state(*right))
            {
                if let (
                    avm2_e4x::XmlValue::Node(left_node),
                    avm2_e4x::XmlValue::Node(right_node),
                ) = (left_state.value, right_state.value)
                {
                    return Self::xml_node_abstract_eq(
                        &left_node,
                        &avm2_e4x::XmlValue::Node(right_node),
                    );
                }
            }
        }
        Value::strict_eq(value, search)
    }

    fn call_builtin_inner_group1(&mut self, abc: &abc::AbcFile, kind: BuiltinFn, receiver: &Value, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        let arg_str = |i: usize| args.get(i).map(Value::as_string).unwrap_or_default();
        let out = match kind {
            BuiltinFn::Trace => {
                let mut parts = Vec::with_capacity(args.len());
                for v in args {
                    parts.push(self.coerce_to_string_vm(abc, v, offset, 0)?);
                }
                let joined = parts.join(" ").replace('\r', "\n");
                self.trace_buf.borrow_mut().push(joined);
                Value::Undefined
            }
            BuiltinFn::ContextMenuHideBuiltInItems => {
                if let Value::Object(id) = receiver {
                    if let Some(Value::Object(builtins)) =
                        self.heap.lookup(*id, "builtInItems")
                    {
                        for field in [
                            "forwardAndBack", "loop", "play", "print", "quality",
                            "rewind", "save", "zoom",
                        ] {
                            self.heap
                                .set_prop(builtins, Rc::from(field), Value::Bool(false));
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ContextMenuItemClone => {
                if let Value::Object(id) = receiver {
                    let proto = self.heap.get(*id).and_then(|o| o.prototype);
                    let clone = self.heap.allocate(ScriptObject {
                        prototype: proto,
                        ..Default::default()
                    });
                    for field in [
                        "caption", "separatorBefore", "enabled", "visible", "data",
                    ] {
                        if let Some(v) = self.heap.lookup(*id, field) {
                            self.heap.set_prop(clone, Rc::from(field), v);
                        }
                    }
                    Value::Object(clone)
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::FontEnumerateFonts => self.font_enumerate_fonts_value(),
            BuiltinFn::FontHasGlyphs => self.font_has_glyphs_value(receiver, args),
            BuiltinFn::FontRegisterFont => self.font_register_font_value(args, offset)?,
            BuiltinFn::ContextMenuClone => {
                if let Value::Object(id) = receiver {
                    let proto = self.heap.get(*id).and_then(|o| o.prototype);
                    let clone = self.heap.allocate(ScriptObject {
                        prototype: proto,
                        ..Default::default()
                    });
                    for field in [
                        "builtInItems", "customItems", "clipboardItems", "clipboardMenu",
                    ] {
                        if let Some(v) = self.heap.lookup(*id, field) {
                            self.heap.set_prop(clone, Rc::from(field), v);
                        }
                    }
                    Value::Object(clone)
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::ArrayPush => {
                if let Value::Object(id) = receiver {
                    let mut len = self.array_length_of(*id);
                    for a in args {
                        self.array_set(*id, len, a.clone());
                        len += 1;
                    }
                    Value::Number(len as f64)
                } else {
                    Value::Number(0.0)
                }
            }
            BuiltinFn::ArrayPop => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    if len == 0 {
                        Value::Undefined
                    } else {
                        // Flash's Array.pop returns the highest own element
                        // (skipping trailing holes/prototype values) while
                        // shrinking length by one, matching Ruffle's
                        // ArrayStorage::pop.
                        let best = self.heap.get(*id).and_then(|o| {
                            o.props
                                .iter()
                                .filter_map(|(k, v)| {
                                    let i = array_index_from_key(k)?;
                                    if i < len { Some((i, Rc::clone(k), v.clone())) } else { None }
                                })
                                .max_by_key(|(i, _, _)| *i)
                        });
                        let out_val = if let Some((_, key, v)) = best {
                            if let Some(o) = self.heap.get_mut(*id) {
                                o.props.retain(|(k, _)| k.as_ref() != key.as_ref());
                            }
                            v
                        } else {
                            Value::Undefined
                        };
                        self.array_set_len(*id, len - 1);
                        out_val
                    }
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::ArrayShift => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    if len == 0 {
                        Value::Undefined
                    } else {
                        let own: Vec<(usize, Value)> = self
                            .array_own_entries(*id)
                            .into_iter()
                            .filter(|(i, _)| *i < len)
                            .collect();
                        let first = own
                            .iter()
                            .find(|(i, _)| *i == 0)
                            .map(|(_, v)| v.clone())
                            .unwrap_or(Value::Undefined);
                        let shifted: Vec<(usize, Value)> = own
                            .into_iter()
                            .filter(|(i, _)| *i > 0)
                            .map(|(i, v)| (i - 1, v))
                            .collect();
                        self.array_write_sparse(*id, shifted, len - 1);
                        first
                    }
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::ArrayUnshift => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    let n = args.len();
                    let own: Vec<(usize, Value)> = self
                        .array_own_entries(*id)
                        .into_iter()
                        .filter(|(i, _)| *i < len)
                        .collect();
                    let mut entries: Vec<(usize, Value)> = own
                        .into_iter()
                        .map(|(i, v)| (i + n, v))
                        .collect();
                    for (i, a) in args.iter().enumerate() {
                        entries.push((i, a.clone()));
                    }
                    self.array_write_sparse(*id, entries, len + n);
                    Value::Number((len + n) as f64)
                } else {
                    Value::Number(0.0)
                }
            }
            BuiltinFn::ArrayConcat => {
                let mut entries: Vec<(usize, Value)> = Vec::new();
                let mut out_len = 0usize;
                if let Value::Object(id) = receiver {
                    let l = self.array_length_of(*id);
                    for (i, v) in self.array_prop_map(*id, true) {
                        if i < l {
                            entries.push((i, v));
                        }
                    }
                    out_len = l;
                } else {
                    entries.push((0, receiver.clone()));
                    out_len = 1;
                }
                for a in args {
                    if let Value::Object(id) = a {
                        if self.heap.get(*id).map(|o| o.is_array).unwrap_or(false) {
                            let l = self.array_length_of(*id);
                            for (i, v) in self.array_prop_map(*id, true) {
                                if i < l {
                                    entries.push((out_len + i, v));
                                }
                            }
                            out_len += l;
                            continue;
                        }
                    }
                    entries.push((out_len, a.clone()));
                    out_len += 1;
                }
                self.new_array_sparse(entries, out_len)
            }
            BuiltinFn::ArrayToLocaleString => {
                let mut parts: Vec<String> = Vec::new();
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    for i in 0..len {
                        let v = self.array_get(*id, i);
                        if !matches!(v, Value::Undefined | Value::Null) {
                            let m = self.resolve_property(abc, &v, "toLocaleString", offset)?;
                            let r = self.call_value(abc, m, v.clone(), Vec::new(), offset)?;
                            parts.push(self.coerce_to_string_vm(abc, &r, offset, 0)?);
                        } else {
                            parts.push(String::new());
                        }
                    }
                }
                Value::String(Rc::from(parts.join(",")))
            }
            BuiltinFn::ArrayJoin => {
                if let Value::Object(id) = receiver {
                    let sep = match args.first() {
                        None | Some(Value::Undefined) => ",".to_string(),
                        Some(v) => {
                            let v = v.clone();
                            self.coerce_to_string_vm(abc, &v, offset, 0)?
                        }
                    };
                    let len = self.array_length_of(*id);
                    let mut parts = Vec::with_capacity(len);
                    for i in 0..len {
                        let item = self.array_get(*id, i);
                        match item {
                            Value::Undefined | Value::Null => parts.push(String::new()),
                            other => parts.push(self.coerce_to_string_vm(abc, &other, offset, 0)?),
                        }
                    }
                    Value::String(Rc::from(parts.join(&sep)))
                } else {
                    Value::String(Rc::from(""))
                }
            }
            BuiltinFn::ArrayIndexOf | BuiltinFn::ArrayLastIndexOf => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    let search = args.first().cloned().unwrap_or(Value::Undefined);
                    let forward = matches!(kind, BuiltinFn::ArrayIndexOf);
                    let mut found = -1i64;
                    if forward {
                        let mut start = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                        if start < 0 { start += len as i32; }
                        let start = start.max(0) as usize;
                        for i in start..len {
                            let v = self.array_get(*id, i);
                            if self.index_search_eq(&v, &search) {
                                found = i as i64;
                                break;
                            }
                        }
                    } else {
                        let mut start = match args.get(1) {
                            None | Some(Value::Undefined) => len as i32 - 1,
                            Some(v) => {
                                let n = v.as_int32();
                                if n < 0 { (n + len as i32).max(0) } else { n.min(len as i32 - 1) }
                            }
                        };
                        if start >= 0 && len > 0 {
                            for i in (0..=(start as usize).min(len.saturating_sub(1))).rev() {
                                let v = self.array_get(*id, i);
                                if self.index_search_eq(&v, &search) {
                                    found = i as i64;
                                    break;
                                }
                            }
                        }
                        let _ = &mut start;
                    }
                    Value::Number(found as f64)
                } else {
                    Value::Number(-1.0)
                }
            }
            BuiltinFn::ArrayRemoveAt => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id) as i32;
                    let raw = args.first().map(|v| v.as_int32()).unwrap_or(0);
                    let mut idx = if raw < 0 { len + raw } else { raw };
                    if idx < 0 { idx = 0; }
                    if len == 0 || idx >= len {
                        Value::Undefined
                    } else {
                        let old = self.array_get(*id, idx as usize);
                        for i in idx as usize..(len as usize - 1) {
                            let v = self.array_get(*id, i + 1);
                            self.array_set(*id, i, v);
                        }
                        self.array_set_len(*id, len as usize - 1);
                        old
                    }
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::ArraySlice => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id) as i32;
                    let norm = |v: i32| -> i32 {
                        if v < 0 { (len + v).max(0) } else { v.min(len) }
                    };
                    let start = norm(args.first().map(|v| v.as_int32()).unwrap_or(0));
                    let end = match args.get(1) {
                        None | Some(Value::Undefined) => len,
                        Some(v) => norm(v.as_int32()),
                    };
                    let mut entries = Vec::new();
                    if end > start {
                        for (i, v) in self.array_prop_map(*id, true) {
                            if i >= start as usize && i < end as usize {
                                entries.push((i - start as usize, v));
                            }
                        }
                    }
                    self.new_array_sparse(entries, (end - start).max(0) as usize)
                } else {
                    self.new_array_with(Vec::new(), None)
                }
            }
            BuiltinFn::ArrayReverse => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    let own: Vec<(usize, Value)> = self
                        .array_own_entries(*id)
                        .into_iter()
                        .filter(|(i, _)| *i < len)
                        .collect();
                    let last = own
                        .iter()
                        .map(|(i, _)| i + 1)
                        .max()
                        .unwrap_or_else(|| len.saturating_sub(1));
                    let entries: Vec<(usize, Value)> = own
                        .into_iter()
                        .filter(|(i, _)| *i < last)
                        .map(|(i, v)| (last - 1 - i, v))
                        .collect();
                    self.array_write_sparse(*id, entries, len);
                    self.sync_legacy_child_array(*id);
                    receiver.clone()
                } else {
                    receiver.clone()
                }
            }
            BuiltinFn::ArraySplice => {
                if let Value::Object(id) = receiver {
                    let Some(first) = args.first() else {
                        return Ok(Value::Undefined);
                    };
                    if matches!(first, Value::Undefined) {
                        return Ok(Value::Undefined);
                    }
                    let len_i = self.array_length_of(*id) as i64;
                    let f = self.coerce_to_number_vm(abc, first, offset)?;
                    let raw_start = if f.is_nan() { 0i64 as i32 } else { f.trunc() as i32 };
                    let mut start = if raw_start < 0 { len_i as i32 + raw_start } else { raw_start };
                    start = start.clamp(0, len_i as i32);
                    let delete_count = match args.get(1) {
                        None | Some(Value::Undefined) => len_i - start as i64,
                        Some(v) => {
                            let n = self.coerce_to_number_vm(abc, v, offset)?;
                            if n.is_nan() { 0 } else { (n.trunc() as i64).max(0) }
                        }
                    };
                    let start_u = start as usize;
                    let delete_count_u = delete_count.clamp(0, len_i - start as i64) as usize;
                    // Ruffle resolves holes from the start index onward before
                    // splicing, making them present own values.
                    let mut entries: Vec<(usize, Value)> = self
                        .array_own_entries(*id)
                        .into_iter()
                        .filter(|(i, _)| *i < start_u)
                        .collect();
                    let mut removed_entries: Vec<(usize, Value)> = Vec::new();
                    for i in start_u..(len_i as usize) {
                        let v = self.array_get(*id, i);
                        if i < start_u + delete_count_u {
                            removed_entries.push((i - start_u, v));
                        } else {
                            let new_i = i - delete_count_u + args.len().saturating_sub(2);
                            entries.push((new_i, v));
                        }
                    }
                    let insert: Vec<Value> = if args.len() > 2 { args[2..].to_vec() } else { Vec::new() };
                    let insert_count = insert.len();
                    for (k, v) in insert.into_iter().enumerate() {
                        entries.push((start_u + k, v));
                    }
                    let new_len = (len_i as usize - delete_count_u + insert_count).max(0);
                    let removed = self.new_array_sparse(removed_entries, delete_count_u);
                    self.array_write_sparse(*id, entries, new_len);
                    removed
                } else {
                    self.new_array_with(Vec::new(), None)
                }
            }
            BuiltinFn::ArraySort => {
                let Value::Object(rid) = receiver else {
                    return Ok(Value::Number(0.0));
                };
                let id = *rid;
                // Flash's Array.sort wrapper enters an inner AS3 `_sort()`
                // frame where argument validation and the sort itself run.
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("Array$/_sort()"),
                });
                let result = (|| -> Result<Value, Avm2Error> {
                    let first = args.first().cloned().unwrap_or(Value::Undefined);
                    let mut compare_fn: Option<Value> = None;
                    let mut options: u8 = 0;
                    if args.is_empty() {
                        // No arguments: default string sort.
                    } else if matches!(first, Value::Number(_)) {
                        options = (first.as_int32() as u8) & 0x1f;
                    } else if self.is_sort_function(&first) {
                        compare_fn = Some(first);
                        if let Some(opt) = args.get(1) {
                            if matches!(opt, Value::Number(_)) {
                                options = (opt.as_int32() as u8) & 0x1f;
                            } else {
                                return Err(self.sort_type_error(opt, "Number", offset));
                            }
                        }
                    } else {
                        return Err(self.sort_type_error(&first, "Function", offset));
                    }
                    if !self.heap.get(id).map_or(false, |o| o.is_array) {
                        return Ok(Value::Number(0.0));
                    }
                    let len = self.array_length_of(id);
                    let mut values: Vec<(usize, Value)> =
                        (0..len).map(|i| (i, self.array_get(id, i))).collect();
                    let numeric = options & 16 != 0;
                    let case_insensitive = options & 1 != 0;
                    // Flash's numeric sort rejects non-numeric strings up front;
                    // validating from the end picks the element Flash reports.
                    if numeric && compare_fn.is_none() && values.len() >= 2 {
                        for (_, v) in values.iter().rev() {
                            if !matches!(v, Value::Object(_)) {
                                self.array_sort_number(abc, v, offset)?;
                            }
                        }
                    }
                    let this_val = receiver.clone();
                    let swf_low = self.swf_version < 13;
                    let unique_satisfied = if compare_fn.is_some() {
                        self.array_sort_inner(&mut values, options, |vm, a, b| {
                            let f = compare_fn.as_ref().unwrap();
                            let r = vm.call_value(
                                abc,
                                f.clone(),
                                this_val.clone(),
                                vec![a.clone(), b.clone()],
                                offset,
                            )?;
                            let n = vm.coerce_to_number_vm(abc, &r, offset)?;
                            if swf_low {
                                Ok(to_int32(n).cmp(&0))
                            } else if n > 0.0 {
                                Ok(Ordering::Greater)
                            } else if n < 0.0 {
                                Ok(Ordering::Less)
                            } else {
                                Ok(Ordering::Equal)
                            }
                        })?
                    } else if numeric {
                        self.array_sort_inner(&mut values, options, |vm, a, b| {
                            vm.array_sort_numeric_compare(abc, a, b, offset)
                        })?
                    } else if case_insensitive {
                        self.array_sort_inner(&mut values, options, |vm, a, b| {
                            let sa = vm.coerce_to_string_vm(abc, a, offset, 0)?;
                            let sb = vm.coerce_to_string_vm(abc, b, offset, 0)?;
                            Ok(sort_cmp_ignore_case(&sa, &sb))
                        })?
                    } else {
                        self.array_sort_inner(&mut values, options, |vm, a, b| {
                            let sa = vm.coerce_to_string_vm(abc, a, offset, 0)?;
                            let sb = vm.coerce_to_string_vm(abc, b, offset, 0)?;
                            Ok(compare_utf16(&sa, &sb))
                        })?
                    };
                    self.array_sort_finish(id, receiver, options, unique_satisfied, values)
                })();
                self.frames.pop();
                return result;
            }
            BuiltinFn::ArraySortOn => {
                let Value::Object(rid) = receiver else {
                    return Ok(Value::Number(0.0));
                };
                let id = *rid;
                // Field name(s): an Array of names, or a single String.
                let field_value = args.first().cloned().unwrap_or(Value::Undefined);
                let mut field_names: Vec<String> = Vec::new();
                match &field_value {
                    Value::Object(o)
                        if self.heap.get(*o).map_or(false, |x| x.is_array) =>
                    {
                        let olen = self.array_length_of(*o);
                        for i in 0..olen {
                            let v = self.array_get(*o, i);
                            field_names.push(self.coerce_to_string_vm(abc, &v, offset, 0)?);
                        }
                    }
                    Value::String(s) => field_names.push(s.to_string()),
                    _ => {}
                }
                // Options: numeric value or Array of numeric values.
                let opt_value = args.get(1).cloned().unwrap_or(Value::Undefined);
                let mut raw_options: Vec<Value> = if let Value::Object(o) = &opt_value {
                    if self.heap.get(*o).map_or(false, |x| x.is_array) {
                        let olen = self.array_length_of(*o);
                        (0..olen).map(|i| self.array_get(*o, i)).collect()
                    } else {
                        vec![opt_value.clone()]
                    }
                } else {
                    vec![opt_value.clone()]
                };
                let mut options: Vec<u8> = Vec::with_capacity(raw_options.len());
                for v in raw_options.drain(..) {
                    let n = self.coerce_to_number_vm(abc, &v, offset)?;
                    options.push((to_uint32(n) as u8) & 0x1f);
                }
                let first_option = options.first().copied().unwrap_or(0) & (4 | 8);
                if !self.heap.get(id).map_or(false, |o| o.is_array) {
                    return Ok(Value::Number(0.0));
                }
                let len = self.array_length_of(id);
                let mut values: Vec<(usize, Value)> =
                    (0..len).map(|i| (i, self.array_get(id, i))).collect();
                if options.len() < field_names.len() {
                    let fill = options.last().copied().unwrap_or(0);
                    options.resize(field_names.len(), fill);
                }
                let unique_satisfied = self.array_sort_inner(&mut values, first_option, |vm, a, b| {
                    for (field, opts) in field_names.iter().zip(options.iter()) {
                        let af = vm.sort_on_field(abc, a, field, offset)?;
                        let bf = vm.sort_on_field(abc, b, field, offset)?;
                        let ord = if opts & 16 != 0 {
                            vm.array_sorton_numeric_compare(abc, &af, &bf, offset)?
                        } else if opts & 1 != 0 {
                            let sa = vm.coerce_to_string_vm(abc, &af, offset, 0)?;
                            let sb = vm.coerce_to_string_vm(abc, &bf, offset, 0)?;
                            sort_cmp_ignore_case(&sa, &sb)
                        } else {
                            let sa = vm.coerce_to_string_vm(abc, &af, offset, 0)?;
                            let sb = vm.coerce_to_string_vm(abc, &bf, offset, 0)?;
                            compare_utf16(&sa, &sb)
                        };
                        if ord == Ordering::Equal {
                            continue;
                        }
                        return Ok(if opts & 2 != 0 { ord.reverse() } else { ord });
                    }
                    Ok(Ordering::Equal)
                })?;
                return self.array_sort_finish(id, receiver, first_option, unique_satisfied, values);
            }
            BuiltinFn::ArrayMap | BuiltinFn::ArrayFilter | BuiltinFn::ArrayEvery
            | BuiltinFn::ArraySome | BuiltinFn::ArrayForEach => {
                if let Value::Object(id) = receiver {
                    let len = self.array_length_of(*id);
                    let cb = args.first().cloned().unwrap_or(Value::Undefined);
                    let this_arg = args.get(1).cloned().unwrap_or(Value::Undefined);
                    if !self.is_callable_value(&cb) {
                        // Non-function callback: Ruffle/Flash skip all
                        // iterations and return the neutral result.
                        return Ok(match kind {
                            BuiltinFn::ArrayMap => self.new_array_sparse(Vec::new(), len),
                            BuiltinFn::ArrayFilter => self.new_array_with(Vec::new(), None),
                            BuiltinFn::ArrayEvery => Value::Bool(true),
                            BuiltinFn::ArraySome => Value::Bool(false),
                            _ => Value::Undefined,
                        });
                    }
                    let mut mapped: Vec<(usize, Value)> = Vec::new();
                    let mut out: Vec<Value> = Vec::new();
                    let mut every = true;
                    let mut some = false;
                    let abc_rc = self.abcs.first().cloned();
                    let Some(abc_rc) = abc_rc else {
                        return Err(Avm2Error::InvalidIndex { what: "call target", index: 0, offset });
                    };
                    let items: Vec<(usize, Value)> =
                        (0..len).map(|i| (i, self.array_get(*id, i))).collect();
                    for (i, v) in items {
                        if matches!(kind, BuiltinFn::ArrayForEach) {
                            self.call_value(&abc_rc, cb.clone(), this_arg.clone(), vec![v, Value::Number(i as f64), receiver.clone()], offset)?;
                            continue;
                        }
                        let r = self.call_value(&abc_rc, cb.clone(), this_arg.clone(), vec![v.clone(), Value::Number(i as f64), receiver.clone()], offset)?;
                        match kind {
                            BuiltinFn::ArrayMap => mapped.push((i, r)),
                            BuiltinFn::ArrayFilter => {
                                if r.as_bool() { out.push(v); }
                            }
                            BuiltinFn::ArrayEvery => { if !r.as_bool() { every = false; break; } }
                            BuiltinFn::ArraySome => { if r.as_bool() { some = true; break; } }
                            _ => {}
                        }
                    }
                    match kind {
                        BuiltinFn::ArrayMap => self.new_array_sparse(mapped, len),
                        BuiltinFn::ArrayFilter => self.new_array_with(out, None),
                        BuiltinFn::ArrayEvery => Value::Bool(every),
                        BuiltinFn::ArraySome => Value::Bool(some),
                        _ => Value::Undefined,
                    }
                } else {
                    Value::Undefined
                }
            }
            BuiltinFn::ObjectToString => {
                let class = match receiver {
                    Value::Object(id) => {
                        if *id == self.global_scope || *id == self.script_global {
                            "global".to_string()
                        } else if let Some(&ci) = self.class_idx_by_obj.get(id) {
                            return Ok(Value::String(Rc::from(format!(
                                "[class {}]",
                                self.classes[ci].name
                            ))));
                        } else if let Some(&ci) = self.class_idx_by_proto.get(id) {
                            // Prototype objects are plain Object instances in
                            // avmplus — `X.prototype.toString()` is
                            // "[object Object]" (corpus `supercalls_weird`),
                            // except Error.prototype which tags as Error.
                            if &*self.classes[ci].name == "Error" {
                                "Error".to_string()
                            } else {
                                "Object".to_string()
                            }
                        } else {
                            let mut cur = self.heap.get(*id).and_then(|o| o.prototype);
                            let mut found = String::from("Object");
                            for _ in 0..MAX_PROTO_DEPTH {
                                let Some(p) = cur else { break };
                                if let Some(&ci) = self.class_idx_by_proto.get(&p) {
                                    found = self.classes[ci].name.to_string();
                                    break;
                                }
                                cur = self.heap.get(p).and_then(|o| o.prototype);
                            }
                            found
                        }
                    }
                    Value::String(_) => "String".to_string(),
                    Value::Number(_) => "Number".to_string(),
                    Value::Bool(_) => "Boolean".to_string(),
                    // AS3 closures coerce a null/undefined `this` to the
                    // global object (Object.as `toString`), so
                    // `Object.prototype.toString.call(null)` prints
                    // "[object global]".
                    Value::Null | Value::Undefined => "global".to_string(),
                };
                Value::String(Rc::from(format!("[object {class}]")))
            }
            BuiltinFn::ObjectValueOf => match receiver {
                // AS3 closures coerce a null/undefined `this` to the global
                // object at entry (Object.as `valueOf = function() { return
                // this; }` -> `Object.prototype.valueOf.call(null)` traces
                // "[object global]").
                Value::Null | Value::Undefined => Value::Object(self.script_global),
                v => v.clone(),
            },
            BuiltinFn::QNameToString => {
                if let Value::Object(id) = receiver {
                    if let Some((uri, local)) =
                        self.heap.get(*id).and_then(|o| o.qname.clone())
                    {
                        let prefix = self
                            .heap
                            .get(*id)
                            .and_then(|o| o.namespace_prefix.clone());
                        let text = match prefix {
                            Some(prefix) if !prefix.is_empty() => {
                                format!("{}:{}", prefix, local)
                            }
                            _ => Self::qname_as_uri(uri.as_deref(), &local),
                        };
                        return Ok(Value::String(Rc::from(text.as_str())));
                    }
                }
                Value::Undefined
            }
            BuiltinFn::NamespaceToString | BuiltinFn::NamespaceValueOf => {
                if let Value::Object(id) = receiver {
                    if let Some(uri) = self.heap.get(*id).and_then(|o| o.namespace_uri.clone()) {
                        return Ok(Value::String(uri));
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ObjectHasOwnProperty => {
                let name = match args.first() {
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                    None => "undefined".to_string(),
                };
                let has = match receiver {
                    Value::Object(id) => {
                        if let Some(has) = self.xml_has_own_property(*id, &name) {
                            has
                        } else if self.object_is_proxy(*id) {
                            // Proxy subclasses do not expose their properties as
                            // own properties to Object.prototype.hasOwnProperty;
                            // flash.utils.Proxy::hasOwnProperty is the JS-style
                            // helper that dispatches to the hasProperty hook.
                            false
                        } else if self.is_dictionary_obj(*id) {
                            self.heap
                                .get(*id)
                                .map(|o| o.props.iter().any(|(k, _)| &**k == name))
                                .unwrap_or(false)
                        } else if let Some(o) = self.heap.get(*id) {
                            if o.is_array && name == "length" {
                                true
                            } else {
                                self.object_has_own_property(*id, &name)
                            }
                        } else {
                            false
                        }
                    }
                    _ => false,
                };
                Value::Bool(has)
            }
            BuiltinFn::ProxyHasOwnProperty => {
                if let Value::Object(id) = receiver {
                    if self.object_is_proxy(*id) {
                        let name = match args.first() {
                            Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                            None => "undefined".to_string(),
                        };
                        let r = self.call_proxy_hook(
                            abc,
                            *id,
                            "hasProperty",
                            vec![Value::String(Rc::from(name.as_str()))],
                            offset,
                        )?;
                        return Ok(Value::Bool(r.as_bool()));
                    }
                }
                Value::Bool(false)
            }
            BuiltinFn::ObjectIsPrototypeOf => {
                let target = args.first().and_then(|v| match v {
                    Value::Object(id) => Some(*id),
                    _ => None,
                });
                let proto = match receiver {
                    Value::Object(id) => Some(*id),
                    _ => None,
                };
                let mut out = false;
                if let (Some(mut cur), Some(proto)) = (target, proto) {
                    for _ in 0..MAX_PROTO_DEPTH {
                        let Some(p) = self.heap.get(cur).and_then(|o| o.prototype) else { break };
                        if p == proto {
                            out = true;
                            break;
                        }
                        cur = p;
                    }
                }
                Value::Bool(out)
            }
            BuiltinFn::ObjectPropertyIsEnumerable => {
                let name = match args.first() {
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                    None => "undefined".to_string(),
                };
                let has = match receiver {
                    Value::Object(id) => {
                        if self.is_dictionary_obj(*id) {
                            self.heap
                                .get(*id)
                                .map(|o| o.props.iter().any(|(k, _)| &**k == name))
                                .unwrap_or(false)
                        } else {
                            self.heap
                                .get(*id)
                                .map(|o| {
                                    // Traits (slots) are never enumerable;
                                    // only own dynamic properties (and an
                                    // Array's `length`) report true.
                                    let present = (o.is_array && name == "length")
                                        || o.props.iter().any(|(k, _)| &**k == name);
                                    present
                                        && !o.non_enumerable.iter().any(|k| &**k == name)
                                        && !o.trait_names.iter().any(|k| &**k == name)
                                })
                                .unwrap_or(false)
                        }
                    }
                    _ => false,
                };
                Value::Bool(has)
            }
            BuiltinFn::ObjectSetPropertyIsEnumerable => {
                if matches!(receiver, Value::Object(id) if self.is_dictionary_obj(*id)) {
                    return Ok(Value::Undefined);
                }
                let name = arg_str(0);
                let enumerable = args.get(1).map(|v| v.as_bool()).unwrap_or(false);
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let is_trait = self
                        .heap
                        .get(id)
                        .map(|o| {
                            o.slot_names.iter().any(|k| &**k == name.as_str())
                                || o.trait_names.iter().any(|k| &**k == name.as_str())
                        })
                        .unwrap_or(false);
                    if is_trait {
                        // Trait slots/methods are never enumerable regardless
                        // of setPropertyIsEnumerable.
                        return Ok(Value::Undefined);
                    }
                    if let Some(o) = self.heap.get_mut(id) {
                        o.non_enumerable.retain(|k| &**k != name);
                        if !enumerable {
                            o.non_enumerable.push(Rc::from(name.as_str()));
                        }
                    }
                }
                Value::Undefined
            }
            BuiltinFn::FunctionCall => {
                let this_arg = args.first().cloned().unwrap_or(Value::Undefined);
                let call_args = args.iter().skip(1).cloned().collect::<Vec<_>>();
                if matches!(receiver, Value::Undefined | Value::Null) {
                    Value::Undefined
                } else {
                    let abc_rc = self.abcs.first().cloned();
                    match abc_rc {
                        Some(abc_rc) => self.call_value(&abc_rc, receiver.clone(), this_arg, call_args, offset)?,
                        None => Value::Undefined,
                    }
                }
            }
            BuiltinFn::FunctionApply => {
                let this_arg = args.first().cloned().unwrap_or(Value::Undefined);
                let call_args = match args.get(1) {
                    Some(Value::Object(id)) => self.array_values(*id),
                    Some(Value::Undefined) | Some(Value::Null) | None => Vec::new(),
                    Some(v) => vec![v.clone()],
                };
                let abc_rc = self.abcs.first().cloned();
                match abc_rc {
                    Some(abc_rc) => self.call_value(&abc_rc, receiver.clone(), this_arg, call_args, offset)?,
                    None => Value::Undefined,
                }
            }
            BuiltinFn::FunctionToString => Value::String(Rc::from("function Function() {}")),
            BuiltinFn::StringCharAt | BuiltinFn::StringCharCodeAt => {
                let s: Vec<u16> = match receiver {
                    Value::String(s) => s.encode_utf16().collect(),
                    _ => self.value_to_string(receiver).encode_utf16().collect(),
                };
                let n = args.first().map(|v| v.as_number()).unwrap_or(0.0);
                let out_of_range = n < 0.0;
                let index = if n.is_nan() { 0usize } else { n as usize };
                if matches!(kind, BuiltinFn::StringCharAt) {
                    // `charAt` addresses UTF-16 code units. A lone surrogate
                    // unit is converted to U+FFFD when stored in a Rust
                    // string, matching Ruffle's WTF-8 output.
                    let out = if !out_of_range && index < s.len() {
                        String::from_utf16_lossy(&[s[index]])
                    } else {
                        String::new()
                    };
                    Value::String(Rc::from(out))
                } else if !out_of_range && index < s.len() {
                    Value::Number(f64::from(s[index]))
                } else {
                    Value::Number(f64::NAN)
                }
            }
            BuiltinFn::StringConcat => {
                let mut out = self.coerce_to_string_vm(abc, receiver, offset, 0)?;
                for a in args {
                    out.push_str(&self.coerce_to_string_vm(abc, a, offset, 0)?);
                }
                Value::String(Rc::from(out))
            }
            BuiltinFn::StringIndexOf | BuiltinFn::StringLastIndexOf => {
                let hay: Vec<u16> = match receiver {
                    Value::String(s) => s.encode_utf16().collect(),
                    _ => self.value_to_string(receiver).encode_utf16().collect(),
                };
                let needle_s = match args.first() {
                    None | Some(Value::Undefined) | Some(Value::Null) => None,
                    Some(v) => Some(self.value_to_string(v)),
                };
                let Some(needle_s) = needle_s else {
                    return Ok(Value::Number(-1.0));
                };
                let needle: Vec<u16> = needle_s.encode_utf16().collect();
                let mut found: i64 = -1;
                if matches!(kind, BuiltinFn::StringIndexOf) {
                    let start = string_index(
                        args.get(1).map(|v| v.as_number()).unwrap_or(0.0),
                        hay.len(),
                    );
                    if needle.is_empty() {
                        found = start as i64;
                    } else if needle.len() <= hay.len() {
                        for i in start..=hay.len() - needle.len() {
                            if hay[i..i + needle.len()] == needle[..] {
                                found = i as i64;
                                break;
                            }
                        }
                    }
                } else {
                    let start_opt: Option<usize> = match args.get(1) {
                        None | Some(Value::Undefined) => Some(hay.len()),
                        Some(v) => {
                            let f = v.as_number();
                            if f.is_nan() || f == f64::INFINITY {
                                Some(hay.len())
                            } else if f == f64::NEG_INFINITY {
                                None
                            } else {
                                let n = f as i32;
                                if n < 0 {
                                    None
                                } else {
                                    let total = (n as i64).saturating_add(needle.len() as i64);
                                    Some(total.min(hay.len() as i64) as usize)
                                }
                            }
                        }
                    };
                    if let Some(limit) = start_opt {
                        if needle.is_empty() {
                            found = limit as i64;
                        } else if needle.len() <= limit {
                            for i in (0..=limit - needle.len()).rev() {
                                if hay[i..i + needle.len()] == needle[..] {
                                    found = i as i64;
                                    break;
                                }
                            }
                        }
                    }
                }
                Value::Number(found as f64)
            }
            BuiltinFn::StringSlice | BuiltinFn::StringSubstr | BuiltinFn::StringSubstring => {
                let units: Vec<u16> = match receiver {
                    Value::String(s) => s.encode_utf16().collect(),
                    _ => self.value_to_string(receiver).encode_utf16().collect(),
                };
                let len = units.len();
                let (start, end) = if matches!(kind, BuiltinFn::StringSubstr) {
                    let start_index = string_wrapping_index(
                        args.first().map(|v| v.as_number()).unwrap_or(0.0),
                        len,
                    );
                    // Flash's optional `len` defaults to int.MAX_VALUE when omitted;
                    // an explicit undefined/NaN becomes "length 0".
                    let mut l = match args.get(1) {
                        None => 2147483647.0,
                        Some(v) => v.as_number(),
                    };
                    if l.is_nan() {
                        l = 0.0;
                    } else {
                        l = l.min(2147483647.0);
                    }
                    if l < 0.0 {
                        if l.is_infinite() {
                            (start_index, start_index)
                        } else if l <= -1.0 {
                            let wrapped = len as f64 + l;
                            if (wrapped as usize).saturating_add(start_index) >= len {
                                (start_index, start_index)
                            } else {
                                (start_index, len.min(start_index.saturating_add(wrapped.max(0.0) as usize)))
                            }
                        } else {
                            // (-1, 0): Flash casts toward zero to 0.
                            (start_index, start_index)
                        }
                    } else {
                        let end = len.min(start_index.saturating_add(l as usize));
                        (start_index, end)
                    }
                } else if matches!(kind, BuiltinFn::StringSlice) {
                    let s = match args.first() {
                        None => 0,
                        Some(v) => string_wrapping_index(v.as_number(), len),
                    };
                    let e = match args.get(1) {
                        None => len,
                        Some(v) => string_wrapping_index(v.as_number(), len),
                    };
                    (s, e)
                } else {
                    let mut s = match args.first() {
                        None => 0,
                        Some(v) => string_index(v.as_number(), len),
                    };
                    let mut e = match args.get(1) {
                        None => len,
                        Some(v) => string_index(v.as_number(), len),
                    };
                    if s > e {
                        std::mem::swap(&mut s, &mut e);
                    }
                    (s, e)
                };
                let out = if end > start {
                    String::from_utf16_lossy(&units[start..end])
                } else {
                    String::new()
                };
                Value::String(Rc::from(out))
            }
            BuiltinFn::StringToLowerCase => {
                let s = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let units: Vec<u16> = s
                    .encode_utf16()
                    .map(crate::string_case_tables::swf_to_lowercase)
                    .collect();
                let out = String::from_utf16_lossy(&units);
                Value::String(Rc::from(out))
            }
            BuiltinFn::StringToUpperCase => {
                let s = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let units: Vec<u16> = s
                    .encode_utf16()
                    .map(crate::string_case_tables::swf_to_uppercase)
                    .collect();
                let out = String::from_utf16_lossy(&units);
                Value::String(Rc::from(out))
            }
            BuiltinFn::StringSplit => {
                let s = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let limit = match args.get(1) {
                    None | Some(Value::Undefined) => usize::MAX,
                    Some(v) => v.as_uint32() as usize,
                };
                if limit == 0 {
                    self.new_array_with(Vec::new(), None)
                } else {
                    let delim = args.first().cloned().unwrap_or(Value::Undefined);
                    if let Value::Object(did) = &delim {
                        if let Some(info) = self.heap.get(*did).and_then(|o| o.regexp.clone()) {
                            if info.source.is_empty() {
                                let parts: Vec<String> = if s.is_empty() {
                                    vec![String::new()]
                                } else {
                                    s.chars().map(|c| c.to_string()).take(limit).collect()
                                };
                                let vals: Vec<Value> = parts
                                    .into_iter()
                                    .map(|p| Value::String(Rc::from(p)))
                                    .collect();
                                return Ok(self.new_array_with(vals, None));
                            }
                            if let Some(regex) = info.regex.clone() {
                                let mut storage: Vec<String> = Vec::new();
                                let mut start = 0usize;
                                while let Some(m) = regex.find_at(&s, start) {
                                    if m.end == start {
                                        break;
                                    }
                                    storage.push(Self::u16_slice(&s, start, m.start));
                                    if storage.len() >= limit {
                                        break;
                                    }
                                    for cap in m.captures.iter().skip(1).flatten() {
                                        storage.push(Self::u16_slice(&s, cap.0, cap.1));
                                        if storage.len() >= limit {
                                            break;
                                        }
                                    }
                                    start = m.end;
                                }
                                if storage.len() < limit {
                                    storage.push(Self::u16_slice(&s, start, Self::u16_len(&s)));
                                }
                                let vals: Vec<Value> = storage
                                    .into_iter()
                                    .map(|p| Value::String(Rc::from(p)))
                                    .collect();
                                return Ok(self.new_array_with(vals, None));
                            }
                            return Ok(self.new_array_with(
                                vec![Value::String(Rc::from(s))],
                                None,
                            ));
                        }
                    }
                    let parts: Vec<String> = match delim {
                        Value::Undefined | Value::Null => vec![s.clone()],
                        Value::String(sep) => {
                            if sep.is_empty() {
                                if s.is_empty() {
                                    vec![String::new()]
                                } else {
                                    s.chars().map(|c| c.to_string()).collect()
                                }
                            } else {
                                s.split(&*sep).map(|p| p.to_string()).collect()
                            }
                        }
                        Value::Object(_) => vec![s.clone()],
                        v => {
                            let sep_s = v.as_string();
                            if sep_s.is_empty() {
                                if s.is_empty() {
                                    vec![String::new()]
                                } else {
                                    s.chars().map(|c| c.to_string()).collect()
                                }
                            } else {
                                s.split(&sep_s).map(|p| p.to_string()).collect()
                            }
                        }
                    };
                    let vals: Vec<Value> = parts
                        .into_iter()
                        .take(limit)
                        .map(|p| Value::String(Rc::from(p)))
                        .collect();
                    self.new_array_with(vals, None)
                }
            }
            BuiltinFn::RegExpExec => {
                let text = match args.first() {
                    None | Some(Value::Undefined) => String::new(),
                    Some(v) => self.value_to_string(v),
                };
                let rid = match receiver {
                    Value::Object(id) if self.heap.get(*id).map(|o| o.regexp.is_some()).unwrap_or(false) => *id,
                    _ => return Ok(Value::Undefined),
                };
                match self.regex_exec_on(rid, &text) {
                    Some(m) => {
                        let names = self
                            .heap
                            .get(rid)
                            .and_then(|o| o.regexp.as_ref())
                            .and_then(|r| r.regex.as_ref())
                            .map(|r| r.capture_names())
                            .unwrap_or_default();
                        let mut vals: Vec<Value> = Vec::with_capacity(1 + m.captures.len());
                        vals.push(Value::String(Rc::from(Self::u16_slice(&text, m.start, m.end))));
                        for cap in m.captures.iter().skip(1) {
                            vals.push(match cap {
                                Some((a, b)) => {
                                    Value::String(Rc::from(Self::u16_slice(&text, *a, *b)))
                                }
                                None => Value::Undefined,
                            });
                        }
                        let arr = self.new_array_with(vals, None);
                        if let Value::Object(aid) = arr {
                            self.heap.set_prop(aid, Rc::from("index"), Value::Number(m.start as f64));
                            self.heap.set_prop(aid, Rc::from("input"), Value::String(Rc::from(text.as_str())));
                            for (name, idx) in &names {
                                let s = match m.captures.get(*idx) {
                                    Some(Some((a, b))) => Self::u16_slice(&text, *a, *b),
                                    _ => String::new(),
                                };
                                self.heap.set_prop(
                                    aid,
                                    Rc::from(name.as_str()),
                                    Value::String(Rc::from(s)),
                                );
                            }
                            return Ok(Value::Object(aid));
                        }
                        return Ok(arr);
                    }
                    None => return Ok(Value::Null),
                }
            }
            BuiltinFn::RegExpTest => {
                let text = match args.first() {
                    None | Some(Value::Undefined) => String::new(),
                    Some(v) => self.value_to_string(v),
                };
                let rid = match receiver {
                    Value::Object(id) if self.heap.get(*id).map(|o| o.regexp.is_some()).unwrap_or(false) => *id,
                    _ => return Ok(Value::Undefined),
                };
                return Ok(Value::Bool(self.regex_exec_on(rid, &text).is_some()));
            }
            BuiltinFn::RegExpToString => {
                if let Value::Object(id) = receiver {
                    if let Some(info) = self.heap.get(*id).and_then(|o| o.regexp.clone()) {
                        return Ok(Value::String(Rc::from(Self::regexp_string_value(&info))));
                    }
                    let class_name = self
                        .class_idx_by_proto
                        .get(id)
                        .or_else(|| self.class_idx_by_obj.get(id))
                        .map(|&ci| self.classes[ci].name.to_string())
                        .unwrap_or_else(|| "Object".to_string());
                    let msg = format!(
                        "Error #1034: Type Coercion failed: cannot convert {}@00000000000 to RegExp.",
                        class_name
                    );
                    let err = self.new_error_obj("TypeError", &msg, 1034);
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                let msg = "Error #1034: Type Coercion failed: cannot convert Object@00000000000 to RegExp.";
                let err = self.new_error_obj("TypeError", msg, 1034);
                return Err(Avm2Error::Threw { value: err, offset });
            }
            BuiltinFn::StringMatch => {
                let s = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let pat = args.first().cloned().unwrap_or(Value::Undefined);
                let rid = self.regexp_obj_for_pattern(abc, &pat, offset)?;
                let info = self.heap.get(rid).and_then(|o| o.regexp.clone());
                let Some(info) = info else { return Ok(Value::Null) };
                let Some(regex) = info.regex.clone() else { return Ok(Value::Null) };
                if info.flags.contains('g') {
                    let mut vals: Vec<Value> = Vec::new();
                    let mut last = 0usize;
                    let old = info.last_index;
                    if let Some(o) = self.heap.get_mut(rid) {
                        if let Some(r) = o.regexp.as_mut() {
                            r.last_index = 0;
                        }
                    }
                    while let Some(m) = self.regex_exec_on(rid, &s) {
                        let cur = self
                            .heap
                            .get(rid)
                            .and_then(|o| o.regexp.as_ref().map(|r| r.last_index))
                            .unwrap_or(0);
                        if cur == last {
                            break;
                        }
                        vals.push(Value::String(Rc::from(Self::u16_slice(&s, m.start, m.end))));
                        last = cur;
                    }
                    if let Some(o) = self.heap.get_mut(rid) {
                        if let Some(r) = o.regexp.as_mut() {
                            r.last_index = 0;
                        }
                    }
                    if old == 0 {
                        if let Some(o) = self.heap.get_mut(rid) {
                            if let Some(r) = o.regexp.as_mut() {
                                r.last_index = 1;
                            }
                        }
                    }
                    return Ok(self.new_array_with(vals, None));
                }
                let old = info.last_index;
                if let Some(o) = self.heap.get_mut(rid) {
                    if let Some(r) = o.regexp.as_mut() {
                        r.last_index = 0;
                    }
                }
                let found = self.regex_exec_on(rid, &s);
                if let Some(o) = self.heap.get_mut(rid) {
                    if let Some(r) = o.regexp.as_mut() {
                        r.last_index = old;
                    }
                }
                match found {
                    Some(m) => {
                        let mut vals: Vec<Value> = Vec::with_capacity(1 + m.captures.len());
                        vals.push(Value::String(Rc::from(Self::u16_slice(&s, m.start, m.end))));
                        for cap in m.captures.iter().skip(1) {
                            vals.push(match cap {
                                Some((a, b)) => Value::String(Rc::from(Self::u16_slice(&s, *a, *b))),
                                None => Value::Undefined,
                            });
                        }
                        let arr = self.new_array_with(vals, None);
                        if let Value::Object(aid) = arr {
                            self.heap.set_prop(aid, Rc::from("index"), Value::Number(m.start as f64));
                            self.heap.set_prop(aid, Rc::from("input"), Value::String(Rc::from(s.as_str())));
                            return Ok(Value::Object(aid));
                        }
                        return Ok(arr);
                    }
                    None => return Ok(Value::Null),
                }
            }
            BuiltinFn::StringReplace => {
                let s = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let pat = args.first().cloned().unwrap_or(Value::Undefined);
                let repl = args.get(1).cloned().unwrap_or(Value::Undefined);
                self.string_replace_impl(abc, &s, pat, repl, offset)?
            }
            BuiltinFn::StringSearch => {
                let s = match receiver { Value::String(s) => s.to_string(), _ => self.value_to_string(receiver) };
                let pat = args.first().cloned().unwrap_or(Value::Undefined);
                let rid = self.regexp_obj_for_pattern(abc, &pat, offset)?;
                let old = self
                    .heap
                    .get(rid)
                    .and_then(|o| o.regexp.as_ref().map(|r| r.last_index))
                    .unwrap_or(0);
                if let Some(o) = self.heap.get_mut(rid) {
                    if let Some(r) = o.regexp.as_mut() {
                        r.last_index = 0;
                    }
                }
                let found = self.regex_exec_on(rid, &s);
                if let Some(o) = self.heap.get_mut(rid) {
                    if let Some(r) = o.regexp.as_mut() {
                        r.last_index = old;
                    }
                }
                match found {
                    Some(m) => Value::Number(m.start as f64),
                    None => Value::Number(-1.0),
                }
            }
            BuiltinFn::ByteArrayClear => {
                if let Value::Object(id) = receiver {
                    if let Some(ba) = self.ba_mut(*id) {
                        ba.clear();
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayToString => {
                let mut out = String::new();
                if let Value::Object(id) = receiver {
                    if let Some(ba) = self.heap.get(*id).and_then(|o| o.bytearray.as_ref()) {
                        out = Self::bytearray_text(ba.as_slice());
                    }
                }
                Value::String(Rc::from(out))
            }
            BuiltinFn::ByteArrayReadBoolean | BuiltinFn::ByteArrayReadByte
            | BuiltinFn::ByteArrayReadUnsignedByte | BuiltinFn::ByteArrayReadShort
            | BuiltinFn::ByteArrayReadUnsignedShort | BuiltinFn::ByteArrayReadInt
            | BuiltinFn::ByteArrayReadUnsignedInt | BuiltinFn::ByteArrayReadFloat
            | BuiltinFn::ByteArrayReadDouble => {
                let Value::Object(id) = receiver else { return Ok(Value::Undefined) };
                let id = *id;
                enum ReadOut {
                    Num(f64),
                    Bool(bool),
                }
                let res: Result<ReadOut, String> = {
                    let Some(ba) = self.ba_mut(id) else { return Ok(Value::Undefined) };
                    match kind {
                        BuiltinFn::ByteArrayReadBoolean => ba.read_boolean().map(ReadOut::Bool),
                        BuiltinFn::ByteArrayReadByte => ba.read_byte().map(|v| ReadOut::Num(v as f64)),
                        BuiltinFn::ByteArrayReadUnsignedByte => {
                            ba.read_unsigned_byte().map(|v| ReadOut::Num(v as f64))
                        }
                        BuiltinFn::ByteArrayReadShort => ba.read_short().map(|v| ReadOut::Num(v as f64)),
                        BuiltinFn::ByteArrayReadUnsignedShort => {
                            ba.read_unsigned_short().map(|v| ReadOut::Num(v as f64))
                        }
                        BuiltinFn::ByteArrayReadInt => ba.read_int().map(|v| ReadOut::Num(v as f64)),
                        BuiltinFn::ByteArrayReadUnsignedInt => {
                            ba.read_unsigned_int().map(|v| ReadOut::Num(v as f64))
                        }
                        BuiltinFn::ByteArrayReadFloat => ba.read_float().map(|v| ReadOut::Num(v as f64)),
                        BuiltinFn::ByteArrayReadDouble => ba.read_double().map(ReadOut::Num),
                        _ => unreachable!(),
                    }
                };
                match res {
                    Ok(ReadOut::Num(n)) => Value::Number(n),
                    Ok(ReadOut::Bool(b)) => Value::Bool(b),
                    Err(_) => return Err(self.ba_eof(offset)),
                }
            }
            BuiltinFn::ByteArrayWriteBoolean | BuiltinFn::ByteArrayWriteByte
            | BuiltinFn::ByteArrayWriteUnsignedByte | BuiltinFn::ByteArrayWriteShort
            | BuiltinFn::ByteArrayWriteUnsignedShort | BuiltinFn::ByteArrayWriteInt
            | BuiltinFn::ByteArrayWriteUnsignedInt | BuiltinFn::ByteArrayWriteFloat
            | BuiltinFn::ByteArrayWriteDouble => {
                if let Value::Object(id) = receiver {
                    let id = *id;
                    let v = args.first().cloned().unwrap_or(Value::Undefined);
                    if let Some(ba) = self.ba_mut(id) {
                        let _ = match kind {
                            BuiltinFn::ByteArrayWriteBoolean => ba.write_boolean(v.as_bool()),
                            BuiltinFn::ByteArrayWriteByte => ba.write_byte(v.as_int32() as i8),
                            BuiltinFn::ByteArrayWriteUnsignedByte => {
                                ba.write_unsigned_byte(v.as_uint32() as u8)
                            }
                            BuiltinFn::ByteArrayWriteShort => ba.write_short(v.as_int32() as i16),
                            BuiltinFn::ByteArrayWriteUnsignedShort => {
                                ba.write_unsigned_short(v.as_uint32() as u16)
                            }
                            BuiltinFn::ByteArrayWriteInt => ba.write_int(v.as_int32()),
                            BuiltinFn::ByteArrayWriteUnsignedInt => ba.write_unsigned_int(v.as_uint32()),
                            BuiltinFn::ByteArrayWriteFloat => ba.write_float(v.as_number() as f32),
                            BuiltinFn::ByteArrayWriteDouble => ba.write_double(v.as_number()),
                            _ => unreachable!(),
                        };
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayReadUTFBytes => {
                let len = args.first().map(|v| v.as_uint32() as usize).unwrap_or(0);
                let Value::Object(id) = receiver else { return Ok(Value::Undefined) };
                let id = *id;
                let res = match self.ba_mut(id) {
                    Some(ba) => ba.read_bytes(len),
                    None => return Ok(Value::Undefined),
                };
                match res {
                    Ok(bytes) => Value::String(Rc::from(Self::decode_utf_bytes(&bytes))),
                    Err(_) => return Err(self.ba_eof(offset)),
                }
            }
            BuiltinFn::ByteArrayReadUTF => {
                let Value::Object(id) = receiver else { return Ok(Value::Undefined) };
                let id = *id;
                let res = match self.ba_mut(id) {
                    Some(ba) => ba.read_unsigned_short().and_then(|len| ba.read_bytes(len as usize)),
                    None => return Ok(Value::Undefined),
                };
                match res {
                    Ok(bytes) => Value::String(Rc::from(Self::decode_utf_bytes(&bytes))),
                    Err(_) => return Err(self.ba_eof(offset)),
                }
            }
            BuiltinFn::ByteArrayWriteUTF | BuiltinFn::ByteArrayWriteUTFBytes => {
                let val = args.first().cloned().unwrap_or(Value::Undefined);
                if matches!(val, Value::Null | Value::Undefined) {
                    return Err(self.ba_type_error("value", offset));
                }
                let s = self.coerce_to_string_vm(abc, &val, offset, 0)?;
                if let Value::Object(id) = receiver {
                    if let Some(ba) = self.ba_mut(*id) {
                        let _ = if matches!(kind, BuiltinFn::ByteArrayWriteUTF) {
                            ba.write_utf(&s)
                        } else {
                            ba.write_utf_bytes(&s)
                        };
                    }
                }
                Value::Undefined
            }
            BuiltinFn::ByteArrayReadMultiByte => {
                let len = args.first().map(|v| v.as_uint32() as usize).unwrap_or(0);
                let cs_val = args.get(1).cloned().unwrap_or(Value::Undefined);
                if matches!(cs_val, Value::Null | Value::Undefined) {
                    return Err(self.ba_type_error("charSet", offset));
                }
                let charset = self.coerce_to_string_vm(abc, &cs_val, offset, 0)?;
                let Value::Object(id) = receiver else { return Ok(Value::Undefined) };
                let id = *id;
                let res = match self.ba_mut(id) {
                    Some(ba) => ba.read_bytes(len),
                    None => return Ok(Value::Undefined),
                };
                match res {
                    Ok(raw) => Value::String(Rc::from(Self::decode_multi_byte(&raw, &charset))),
                    Err(_) => return Err(self.ba_eof(offset)),
                }
            }
            _ => return self.call_builtin_inner_group2(abc, kind, receiver, args, offset),
        };
        Ok(out)
    }
}
