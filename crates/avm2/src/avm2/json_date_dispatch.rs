impl Avm2 {
    /// Public members of an object for JSON.stringify, in Ruffle's order:
    /// instance slots, then prototype getters, then dynamic properties.
    fn json_object_members(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        offset: usize,
    ) -> Result<Vec<(String, Value)>, Avm2Error> {
        let mut out: Vec<(String, Value)> = Vec::new();
        let mut seen: Vec<String> = Vec::new();
        // Runtime class instances expose only public slots/getters; plain
        // dynamic objects and builtin instances have no trait filter.
        let mut public_slots: Option<Vec<String>> = None;
        let mut public_getters: Option<Vec<String>> = None;
        if let Some(proto) = self.heap.get(id).and_then(|o| o.prototype) {
            if let Some(&ci) = self.class_idx_by_proto.get(&proto) {
                let mut slots = Vec::new();
                let mut getters = Vec::new();
                let mut cur_ci = Some(ci);
                for _ in 0..256 {
                    let Some(c) = cur_ci else { break };
                    let class_abc = self
                        .abcs
                        .get(self.classes[c].abc_id as usize)
                        .cloned();
                    if let Some(cabc) = class_abc {
                        for tr in &self.classes[c].instance_traits {
                            match tr.kind {
                                abc::TraitKind::Slot { .. } | abc::TraitKind::Const { .. } => {
                                    if let Some(n) = public_trait_name(&cabc, tr.name) {
                                        slots.push(n);
                                    }
                                }
                                abc::TraitKind::Getter { .. } => {
                                    if let Some(n) = public_trait_name(&cabc, tr.name) {
                                        getters.push(n);
                                    }
                                }
                                _ => {}
                            }
                        }
                    }
                    cur_ci = self.classes[c].super_idx;
                }
                public_slots = Some(slots);
                public_getters = Some(getters);
            }
        }
        let is_class_obj = self.class_idx_by_obj.contains_key(&id);
        if is_class_obj {
            // Class objects expose `length` (constructor arity in Flash;
            // 1 for the abstract Object class and common builtins).
            out.push(("length".to_string(), Value::Number(1.0)));
            seen.push("length".to_string());
        }
        let slot_count = self.heap.get(id).map(|o| o.slot_names.len()).unwrap_or(0);
        for i in 0..slot_count {
            let (name, v) = match self.heap.get(id) {
                Some(o) => {
                    let name = o.slot_names.get(i).cloned().unwrap_or_else(|| Rc::from(""));
                    let v = o.slots.get(i).cloned().unwrap_or(Value::Undefined);
                    (name, v)
                }
                None => break,
            };
            if name.is_empty() {
                continue;
            }
            let key = name.to_string();
            if let Some(pub_names) = &public_slots {
                if !pub_names.contains(&key) {
                    continue;
                }
            }
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            out.push((key, v));
        }
        let mut cur = self.heap.get(id).and_then(|o| o.prototype);
        for _ in 0..64 {
            let Some(p) = cur else { break };
            let getters: Vec<String> = self
                .heap
                .get(p)
                .map(|o| o.getters.iter().map(|(k, _)| k.to_string()).collect())
                .unwrap_or_default();
            for name in getters {
                if let Some(pub_names) = &public_getters {
                    if !pub_names.contains(&name) {
                        continue;
                    }
                }
                if seen.contains(&name) {
                    continue;
                }
                seen.push(name.clone());
                let v = self.resolve_property(abc, &Value::Object(id), &name, offset)?;
                out.push((name, v));
            }
            cur = self.heap.get(p).and_then(|o| o.prototype);
        }
        let is_proto_obj = self.class_idx_by_proto.contains_key(&id);
        let non_enum: Vec<String> = self
            .heap
            .get(id)
            .map(|o| o.non_enumerable.iter().map(|k| k.to_string()).collect())
            .unwrap_or_default();
        let props: Vec<(String, Value)> = self
            .heap
            .get(id)
            .map(|o| {
                o.props
                    .iter()
                    .filter(|(k, _)| {
                        !k.is_empty()
                            && !(is_proto_obj && &**k == "constructor")
                            && !non_enum.iter().any(|n| n.as_str() == &**k)
                    })
                    .map(|(k, v)| (k.to_string(), v.clone()))
                    .collect()
            })
            .unwrap_or_default();
        for (key, v) in props {
            if seen.contains(&key) {
                continue;
            }
            seen.push(key.clone());
            out.push((key, v));
        }
        Ok(out)
    }

    fn date_ms_of(&self, receiver: &Value) -> f64 {
        match receiver {
            Value::Object(id) => self
                .heap
                .get(*id)
                .and_then(|o| o.date_ms)
                .unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }

    fn date_store_ms(&mut self, receiver: &Value, ms: f64) {
        if let Value::Object(id) = receiver {
            if let Some(o) = self.heap.get_mut(*id) {
                if o.date_ms.is_some() {
                    o.date_ms = Some(ms);
                }
            }
        }
    }

    fn date_arg_num(
        &mut self,
        abc: &abc::AbcFile,
        args: &[Value],
        i: usize,
        offset: usize,
    ) -> Result<Option<f64>, Avm2Error> {
        match args.get(i) {
            None => Ok(None),
            Some(v) => Ok(Some(self.coerce_to_number_vm(abc, v, offset)?)),
        }
    }

    fn construct_date_ms(
        &mut self,
        abc: &abc::AbcFile,
        args: &[Value],
        offset: usize,
    ) -> Result<f64, Avm2Error> {
        use crate::avm2_date as d;
        let first = match args.first() {
            None | Some(Value::Undefined) => {
                // Current time: no wall clock in the VM; epoch is deterministic.
                return Ok(0.0);
            }
            Some(v) => v,
        };
        if args.len() > 1 {
            let year = self.coerce_to_number_vm(abc, first, offset)?;
            let month = self.coerce_to_number_vm(abc, args.get(1).unwrap_or(&Value::Undefined), offset)?;
            let date = match args.get(2) {
                None => 1.0,
                Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
            };
            let hour = match args.get(3) {
                None => 0.0,
                Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
            };
            let minute = match args.get(4) {
                None => 0.0,
                Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
            };
            let second = match args.get(5) {
                None => 0.0,
                Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
            };
            let millis = match args.get(6) {
                None => 0.0,
                Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
            };
            // Local timezone is UTC here.
            Ok(d::utc(year, month, date, hour, minute, second, millis))
        } else {
            match first {
                Value::String(s) => Ok(d::parse_date_string_with_offset(s, 0)),
                other => {
                    let n = self.coerce_to_number_vm(abc, other, offset)?;
                    Ok(d::time_clip(n))
                }
            }
        }
    }

    fn call_date_op(
        &mut self,
        abc: &abc::AbcFile,
        op: DateOp,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        use crate::avm2_date as d;
        use DateOp::*;
        const TZ: i32 = 0;
        let ms = self.date_ms_of(receiver);
        let num = |n: f64| Value::Number(n);
        Ok(match op {
            Parse => {
                let s = match args.first() {
                    Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
                    None => "undefined".to_string(),
                };
                num(d::parse_date_string_with_offset(&s, TZ))
            }
            Utc => {
                let mut vals = [f64::NAN; 7];
                let defaults = [f64::NAN, f64::NAN, 1.0, 0.0, 0.0, 0.0, 0.0];
                for i in 0..7 {
                    vals[i] = match args.get(i) {
                        None => defaults[i],
                        Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                    };
                }
                num(d::utc(vals[0], vals[1], vals[2], vals[3], vals[4], vals[5], vals[6]))
            }
            GetTime => num(d::get_time(ms)),
            SetTime => {
                let v = match args.first() {
                    None => f64::NAN,
                    Some(v) => self.coerce_to_number_vm(abc, v, offset)?,
                };
                let new_ms = d::set_time(v);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            GetTimezoneOffset => num(d::timezone_offset(ms, TZ)),
            GetFullYear => num(d::get_year(ms, TZ)),
            GetMonth => num(d::get_month(ms, TZ)),
            GetDate => num(d::get_date(ms, TZ)),
            GetDay => num(d::get_day(ms, TZ)),
            GetHours => num(d::get_hours(ms, TZ)),
            GetMinutes => num(d::get_minutes(ms, TZ)),
            GetSeconds => num(d::get_seconds(ms, TZ)),
            GetMilliseconds => num(d::get_milliseconds(ms, TZ)),
            GetUTCFullYear => num(d::get_utc_year(ms)),
            GetUTCMonth => num(d::get_utc_month(ms)),
            GetUTCDate => num(d::get_utc_date(ms)),
            GetUTCDay => num(d::get_utc_day(ms)),
            GetUTCHours => num(d::get_utc_hours(ms)),
            GetUTCMinutes => num(d::get_utc_minutes(ms)),
            GetUTCSeconds => num(d::get_utc_seconds(ms)),
            GetUTCMilliseconds => num(d::get_utc_milliseconds(ms)),
            SetFullYear => {
                let year = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_year(ms, TZ),
                };
                let month = self.date_arg_num(abc, args, 1, offset)?;
                let date = self.date_arg_num(abc, args, 2, offset)?;
                let new_ms = d::set_full_year(ms, year, month, date, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetMonth => {
                let month = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_month(ms, TZ),
                };
                let date = self.date_arg_num(abc, args, 1, offset)?;
                let new_ms = d::set_month(ms, month, date, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetDate => {
                let date = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_date(ms, TZ),
                };
                let new_ms = d::set_date(ms, date, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetHours => {
                let hour = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_hours(ms, TZ),
                };
                let minute = self.date_arg_num(abc, args, 1, offset)?;
                let second = self.date_arg_num(abc, args, 2, offset)?;
                let millis = self.date_arg_num(abc, args, 3, offset)?;
                let new_ms = d::set_hours(ms, hour, minute, second, millis, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetMinutes => {
                let minute = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_minutes(ms, TZ),
                };
                let second = self.date_arg_num(abc, args, 1, offset)?;
                let millis = self.date_arg_num(abc, args, 2, offset)?;
                let new_ms = d::set_minutes(ms, minute, second, millis, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetSeconds => {
                let second = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_seconds(ms, TZ),
                };
                let millis = self.date_arg_num(abc, args, 1, offset)?;
                let new_ms = d::set_seconds(ms, second, millis, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetMilliseconds => {
                let millis = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_milliseconds(ms, TZ),
                };
                let new_ms = d::set_milliseconds(ms, millis, TZ);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCFullYear => {
                let year = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_year(ms),
                };
                let month = self.date_arg_num(abc, args, 1, offset)?;
                let date = self.date_arg_num(abc, args, 2, offset)?;
                let new_ms = d::set_utc_full_year(ms, year, month, date);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCMonth => {
                let month = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_month(ms),
                };
                let date = self.date_arg_num(abc, args, 1, offset)?;
                let new_ms = d::set_utc_month(ms, month, date);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCDate => {
                let date = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_date(ms),
                };
                let new_ms = d::set_utc_date(ms, date);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCHours => {
                let hour = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_hours(ms),
                };
                let minute = self.date_arg_num(abc, args, 1, offset)?;
                let second = self.date_arg_num(abc, args, 2, offset)?;
                let millis = self.date_arg_num(abc, args, 3, offset)?;
                let new_ms = d::set_utc_hours(ms, hour, minute, second, millis);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCMinutes => {
                let minute = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_minutes(ms),
                };
                let second = self.date_arg_num(abc, args, 1, offset)?;
                let millis = self.date_arg_num(abc, args, 2, offset)?;
                let new_ms = d::set_utc_minutes(ms, minute, second, millis);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCSeconds => {
                let second = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_seconds(ms),
                };
                let millis = self.date_arg_num(abc, args, 1, offset)?;
                let new_ms = d::set_utc_seconds(ms, second, millis);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            SetUTCMilliseconds => {
                let millis = match self.date_arg_num(abc, args, 0, offset)? {
                    Some(v) => v,
                    None => d::get_utc_milliseconds(ms),
                };
                let new_ms = d::set_utc_milliseconds(ms, millis);
                self.date_store_ms(receiver, new_ms);
                num(new_ms)
            }
            ToString | ToJSON => Value::String(Rc::from(d::to_string(ms, TZ))),
            ToDateString | ToLocaleDateString => {
                Value::String(Rc::from(d::to_date_string(ms, TZ)))
            }
            ToTimeString => Value::String(Rc::from(d::to_time_string(ms, TZ))),
            ToLocaleString => Value::String(Rc::from(d::to_locale_string(ms, TZ))),
            ToLocaleTimeString => {
                Value::String(Rc::from(d::to_locale_time_string(ms, TZ)))
            }
            ToUTCString => Value::String(Rc::from(d::to_utc_string(ms))),
        })
    }

    /// Record the loaded SWF's stage dimensions (in pixels).
    pub fn set_stage_size(&mut self, width: f64, height: f64) {
        self.stage_w = width;
        self.stage_h = height;
    }

    /// Record the host scale mode (0 showAll, 1 noBorder, 2 exactFit, 3 noScale).
    pub fn set_stage_scale_mode(&mut self, mode: u8) {
        self.stage_scale_mode = mode.min(3);
    }

    /// Record the loaded SWF's raw header frame rate (Stage.frameRate).
    pub fn set_stage_frame_rate(&mut self, rate: f64) {
        self.stage_frame_rate = rate;
    }

    /// Record the loaded SWF's file version for version-dependent globals.
    pub fn set_swf_version(&mut self, version: u8) {
        self.swf_version = version;
        // JSON is API-versioned to Flash Player 11 / SWF 13 in playerglobal;
        // earlier SWFs see `JSON` as undefined (ReferenceError #1065).
        if version < 13 {
            self.class_by_name.remove("JSON");
            self.heap.delete_prop(self.global_scope, "JSON");
        }
        // Event.WORKER_STATE is exposed from SWF 17 onward.  Playerglobal
        // constants are registered once, so update this API-versioned property
        // when the root movie version is applied (including loader roots).
        if let Some(&ci) = self.class_by_name.get("Event") {
            let class_obj = self.classes[ci].class_obj;
            if version >= 17 {
                self.add_builtin_static_prop(
                    "Event",
                    "WORKER_STATE",
                    Value::String(Rc::from("workerState")),
                );
            } else {
                self.heap.delete_prop(class_obj, "WORKER_STATE");
            }
        }
    }

    fn new_array_with(&mut self, values: Vec<Value>, len: Option<usize>) -> Value {
        let proto = self
            .class_by_name
            .get("Array")
            .map(|&ci| self.classes[ci].proto_obj);
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            is_array: true,
            ..Default::default()
        });
        let final_len = len.unwrap_or(values.len());
        let mut props: Vec<(Rc<str>, Value)> = Vec::new();
        for (i, v) in values.into_iter().enumerate() {
            props.push((Rc::from(i.to_string()), v));
        }
        props.push((Rc::from("length"), Value::Number(final_len as f64)));
        if let Some(o) = self.heap.get_mut(id) {
            o.props = props;
        }
        Value::Object(id)
    }

    /// Build an Error instance directly (used by runtime-generated errors
    /// such as ReferenceError #1065 without going through bytecode).
    fn new_error_obj(&mut self, class_name: &str, message: &str, id: i32) -> Value {
        if id == 1009 && std::env::var("RF_DEBUG_RENDER").is_ok() {
            let info: Vec<_> = self
                .frames
                .iter()
                .rev()
                .take(6)
                .map(|f| {
                    let cls = f.class.and_then(|cid| {
                        self.class_idx_by_obj
                            .get(&cid)
                            .map(|ci| self.classes[*ci].name.to_string())
                    });
                    (f.abc_id, f.method, cls, f.builtin)
                })
                .collect();
            eprintln!("RF_ERR frames={info:?}");
        }
        if let Some(&ci) = self.class_by_name.get(class_name) {
            let proto = self.classes[ci].proto_obj;
            let stack = self.capture_stack_trace();
            let obj = self.heap.allocate(ScriptObject {
                prototype: Some(proto),
                captured_stack: Some(stack),
                ..Default::default()
            });
            self.heap.set_prop(obj, Rc::from("message"), Value::String(Rc::from(message)));
            self.heap.set_prop(obj, Rc::from("errorID"), Value::Number(id as f64));
            let own = matches!(
                class_name,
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
            let name = if own { class_name } else { "Error" };
            self.heap.set_prop(obj, Rc::from("name"), Value::String(Rc::from(name)));
            Value::Object(obj)
        } else {
            Value::String(Rc::from(format!("{class_name}: {message}")))
        }
    }

    fn builtin_frame_name(kind: BuiltinFn) -> Option<&'static str> {
        match kind {
            BuiltinFn::WorkerStart => Some("flash.system::Worker/start()"),
            BuiltinFn::WorkerTerminate => Some("flash.system::Worker/terminate()"),
            BuiltinFn::WorkerDomainCreateWorker => {
                Some("flash.system::WorkerDomain/createWorker()")
            }
            BuiltinFn::DomainMemoryCasi32 => Some("global/avm2.intrinsics.memory::casi32()"),
            BuiltinFn::ErrorThrowError => Some("Error$/throwError()"),
            BuiltinFn::FunctionCall => Some("Function/http://adobe.com/AS3/2006/builtin::call()"),
            BuiltinFn::FunctionApply => Some("Function/http://adobe.com/AS3/2006/builtin::apply()"),
            BuiltinFn::NumberToFixed => Some("Number/http://adobe.com/AS3/2006/builtin::toFixed()"),
            BuiltinFn::NumberToExponential => Some("Number/http://adobe.com/AS3/2006/builtin::toExponential()"),
            BuiltinFn::NumberToPrecision => Some("Number/http://adobe.com/AS3/2006/builtin::toPrecision()"),
            BuiltinFn::JsonParse => Some("JSON$/parse()"),
            BuiltinFn::JsonStringify => Some("JSON$/stringify()"),
            BuiltinFn::MouseRegisterCursor => Some("flash.ui::Mouse$/registerCursor()"),
            BuiltinFn::MouseUnregisterCursor => Some("flash.ui::Mouse$/unregisterCursor()"),
            BuiltinFn::ArraySort => Some("Array/http://adobe.com/AS3/2006/builtin::sort()"),
            BuiltinFn::ArraySortOn => Some("Array/http://adobe.com/AS3/2006/builtin::sortOn()"),
            _ => None,
        }
    }

    fn call_builtin(&mut self, abc: &abc::AbcFile, kind: BuiltinFn, receiver: &Value, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        let frame = Self::builtin_frame_name(kind);
        if let Some(name) = frame {
            self.frames.push(FrameInfo { abc_id: 0, method: 0, class: None, builtin: Some(name) });
        }
        let r = self.call_builtin_inner(abc, kind, receiver, args, offset);
        if frame.is_some() {
            self.frames.pop();
        }
        r
    }

    fn call_builtin_inner(&mut self, abc: &abc::AbcFile, kind: BuiltinFn, receiver: &Value, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        // NetFilterEvent.clone() constructs a new NetFilterEvent with the
        // original header/data.  Going through the class constructor also
        // preserves Flash's initial eventPhase instead of resetting it to 0.
        if matches!(kind, BuiltinFn::EventClone) {
            if let Value::Object(event_id) = receiver {
                if let Some(ci) = self.class_idx_for_instance(*event_id) {
                    if &*self.classes[ci].name == "NetFilterEvent" {
                        let class_obj = self.classes[ci].class_obj;
                        let clone_args = ["type", "bubbles", "cancelable", "header", "data"]
                            .into_iter()
                            .map(|name| self.heap.lookup(*event_id, name).unwrap_or(Value::Undefined))
                            .collect();
                        return self.construct_instance(abc, class_obj, clone_args, offset);
                    }
                }
            }
        }
        if matches!(kind, BuiltinFn::TextFieldSetSelection) {
            return self.call_textfield_set_selection(receiver, args, offset);
        }
        if matches!(
            kind,
            BuiltinFn::StyleSheetSetStyle
                | BuiltinFn::StyleSheetGetStyle
                | BuiltinFn::StyleSheetClear
                | BuiltinFn::StyleSheetParseCss
                | BuiltinFn::StyleSheetTransform
        ) {
            return self.call_stylesheet_builtin(abc, kind, receiver, args, offset);
        }
        if matches!(kind, BuiltinFn::FteCreateTextLine
            | BuiltinFn::FteRecreateTextLine
            | BuiltinFn::FteReleaseLines
            | BuiltinFn::FteGetElementAt
            | BuiltinFn::FteSetElements
            | BuiltinFn::FteReplaceElements
            | BuiltinFn::FteSplitTextElement
            | BuiltinFn::FteGetAtomIndexAtCharIndex)
        {
            return self.call_fte_builtin(abc, kind, receiver, args, offset);
        }
        if let Some(v) = self.call_net_builtin(abc, kind, receiver, args, offset)? {
            return Ok(v);
        }
        self.call_builtin_inner_group1(abc, kind, receiver, args, offset)
    }
}
