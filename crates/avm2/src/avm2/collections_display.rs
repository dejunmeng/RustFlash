impl Avm2 {
    /// Construct a base `BitmapData` object carrying decoded SWF bitmap data.
    fn alloc_bitmap_data_object(&mut self, asset: &crate::bitmap::BitmapData) -> ObjId {
        let proto = self.class_proto_obj("BitmapData");
        let bd = crate::avm2_bitmapdata::BitmapData::from_argb_pixels(
            asset.width as u32,
            asset.height as u32,
            true,
            asset.pixels.clone(),
        )
        .ok();
        self.heap.allocate(ScriptObject {
            prototype: proto,
            bitmap_data: bd,
            ..Default::default()
        })
    }

    /// Parse `BitmapData(width, height, transparent=true, fillColor=0xFFFFFFFF)`
    /// arguments and install the payload on `id`.
    fn init_bitmapdata_instance(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        // A linked BitmapData asset is attached before a subclass
        // constructor runs, but it is not usable until super() initializes
        // the object. Preserve that asset while marking the early invalid
        // state as resolved.
        let preserve_linked = self.bitmapdata_early_invalid.contains(&id)
            && self
                .heap
                .get(id)
                .and_then(|o| o.bitmap_data.as_ref())
                .map(|bd| !bd.is_disposed())
                .unwrap_or(false);
        if preserve_linked {
            self.bitmapdata_early_invalid.remove(&id);
            return Ok(());
        }
        let width = args.first().map(|v| v.as_uint32()).unwrap_or(0);
        let height = args.get(1).map(|v| v.as_uint32()).unwrap_or(0);
        let transparent = args.get(2).map(|v| v.as_bool()).unwrap_or(true);
        let fill = args.get(3).map(|v| v.as_uint32()).unwrap_or(0xFFFF_FFFF);
        let valid_size = if width == 0 || height == 0 {
            false
        } else if self.swf_version <= 9 {
            width <= 2880 && height <= 2880
        } else if self.swf_version <= 12 {
            width < 0x2000
                && height < 0x2000
                && (width as u64) * (height as u64) < 0x100_0000
        } else {
            width <= 0x0666_6666
                && height <= 0x0666_6666
                && (width as u64) * (height as u64) < 0x2000_0000
        };
        if !valid_size {
            let err = self.new_error_obj(
                "ArgumentError",
                "Error #2015: Invalid BitmapData.",
                2015,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        }
        match crate::avm2_bitmapdata::BitmapData::new_runtime(width, height, transparent, fill) {
            Ok(bd) => {
                if let Some(o) = self.heap.get_mut(id) {
                    o.bitmap_data = Some(bd);
                }
                self.bitmapdata_early_invalid.remove(&id);
                Ok(())
            }
            Err(_) => {
                let err = self.new_error_obj(
                    "ArgumentError",
                    "Error #2015: Invalid BitmapData.",
                    2015,
                );
                Err(Avm2Error::Threw { value: err, offset })
            }
        }
    }

    /// Parse `Bitmap(bitmapData=null, pixelSnapping="auto", smoothing=false)`.
    fn init_bitmap_instance(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let data = match args.first() {
            None | Some(Value::Null) | Some(Value::Undefined) => None,
            Some(Value::Object(did)) if self.heap.get(*did).map(|o| o.bitmap_data.is_some()).unwrap_or(false) => {
                Some(*did)
            }
            Some(_) => {
                let err = self.new_error_obj(
                    "TypeError",
                    "Error #1034: Type Coercion failed: cannot convert value to flash.display.BitmapData.",
                    1034,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
        };
        let snapping = match args.get(1) {
            None | Some(Value::Undefined) | Some(Value::Null) => Rc::from("auto"),
            Some(v) => {
                let s = self.value_to_string(v);
                match crate::avm2_bitmapdata::PixelSnapping::parse(&s) {
                    Ok(p) => Rc::from(p.as_str()),
                    Err(_) => {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2008: Parameter pixelSnapping must be one of the accepted values.",
                            2008,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                }
            }
        };
        let smoothing = args.get(2).map(|v| v.as_bool()).unwrap_or(false);
        let (bw, bh) = data.map(|d| self.bitmap_data_dims(d)).unwrap_or((0, 0));
        if let Some(o) = self.heap.get_mut(id) {
            o.bitmap = Some(BitmapObjState {
                bitmap_data: data,
                width: bw,
                height: bh,
                pixel_snapping: snapping,
                smoothing,
            });
        }
        Ok(())
    }

    fn lookup_class_proto(&self, class_name: &str, name: &str) -> Option<Value> {
        let ci = self.class_by_name.get(class_name).copied()?;
        self.heap.lookup(self.classes[ci].proto_obj, name)
    }

    fn array_length_of(&self, id: ObjId) -> usize {
        if let Some(obj) = self.heap.get(id) {
            if let Some((_, v)) = obj.props.iter().find(|(k, _)| &**k == "length") {
                return v.as_uint32() as usize;
            }
            let mut max = 0usize;
            for (k, _) in &obj.props {
                if let Some(i) = array_index_from_key(k) {
                    max = max.max(i + 1);
                }
            }
            max
        } else {
            0
        }
    }

    fn array_get(&self, id: ObjId, idx: usize) -> Value {
        let key = idx.to_string();
        self.heap.lookup(id, &key).unwrap_or(Value::Undefined)
    }

    fn array_own_entries(&self, id: ObjId) -> Vec<(usize, Value)> {
        let mut out: Vec<(usize, Value)> = self
            .heap
            .get(id)
            .map(|o| {
                o.props
                    .iter()
                    .filter_map(|(k, v)| array_index_from_key(k).map(|i| (i, v.clone())))
                    .collect()
            })
            .unwrap_or_default();
        out.sort_by_key(|(i, _)| *i);
        out
    }

    fn array_prop_map(&self, id: ObjId, include_proto: bool) -> Vec<(usize, Value)> {
        let mut map: Vec<(usize, Value)> = Vec::new();
        let mut cur = Some(id);
        let mut depth = 0;
        while let Some(c) = cur {
            if depth >= MAX_PROTO_DEPTH { break; }
            if let Some(obj) = self.heap.get(c) {
                for (k, v) in &obj.props {
                    if let Some(i) = array_index_from_key(k) {
                        if !map.iter().any(|(idx, _)| *idx == i) {
                            map.push((i, v.clone()));
                        }
                    }
                }
                cur = obj.prototype;
            } else {
                break;
            }
            if !include_proto { break; }
            depth += 1;
        }
        map.sort_by_key(|(i, _)| *i);
        map
    }

    fn new_array_sparse(&mut self, entries: Vec<(usize, Value)>, len: usize) -> Value {
        let proto = self
            .class_by_name
            .get("Array")
            .map(|&ci| self.classes[ci].proto_obj);
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            is_array: true,
            ..Default::default()
        });
        let mut props: Vec<(Rc<str>, Value)> = Vec::new();
        for (i, v) in entries {
            props.push((Rc::from(i.to_string()), v));
        }
        props.push((Rc::from("length"), Value::Number(len as f64)));
        if let Some(o) = self.heap.get_mut(id) {
            o.props = props;
        }
        Value::Object(id)
    }

    fn array_set_len(&mut self, id: ObjId, len: usize) {
        if let Some(obj) = self.heap.get_mut(id) {
            obj.props.retain(|(k, _)| match array_index_from_key(k) {
                Some(i) => i < len,
                None => true,
            });
            if let Some(slot) = obj.props.iter_mut().find(|(k, _)| &**k == "length") {
                slot.1 = Value::Number(len as f64);
            } else {
                obj.props.push((Rc::from("length"), Value::Number(len as f64)));
            }
        }
    }

    fn array_write_sparse(&mut self, id: ObjId, entries: Vec<(usize, Value)>, len: usize) {
        let mut props: Vec<(Rc<str>, Value)> = entries
            .into_iter()
            .map(|(i, v)| (Rc::from(i.to_string()), v))
            .collect();
        props.push((Rc::from("length"), Value::Number(len as f64)));
        if let Some(o) = self.heap.get_mut(id) {
            o.props = props;
        }
    }

    fn array_set(&mut self, id: ObjId, idx: usize, value: Value) {
        let cur_len = self.array_length_of(id);
        let key = Rc::from(idx.to_string());
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(slot) = obj.props.iter_mut().find(|(k, _)| **k == *key) {
                slot.1 = value;
            } else {
                obj.props.push((key, value));
            }
            if idx >= cur_len {
                let new_len = idx + 1;
                if let Some(slot) = obj.props.iter_mut().find(|(k, _)| &**k == "length") {
                    slot.1 = Value::Number(new_len as f64);
                } else {
                    obj.props.push((Rc::from("length"), Value::Number(new_len as f64)));
                }
            }
        }
    }

    fn array_join(&self, id: ObjId, sep: &str) -> String {
        let len = self.array_length_of(id);
        let mut parts = Vec::with_capacity(len);
        for i in 0..len {
            let v = self.array_get(id, i);
            match v {
                Value::Undefined | Value::Null => parts.push(String::new()),
                other => parts.push(self.value_to_string(&other)),
            }
        }
        parts.join(sep)
    }

    fn array_values(&self, id: ObjId) -> Vec<Value> {
        let len = self.array_length_of(id);
        (0..len).map(|i| self.array_get(id, i)).collect()
    }

    /// Find an accessor (getter or setter) in the prototype chain. A nearer
    /// data property (slot/dynamic prop) shadows farther accessors.
    fn lookup_accessor(&self, id: ObjId, name: &str, getter: bool) -> Option<Value> {
        self.lookup_accessor_from(id, name, getter)
    }

    fn lookup_accessor_from(&self, start: ObjId, name: &str, getter: bool) -> Option<Value> {
        let mut cur = Some(start);
        let mut at_start = true;
        for _ in 0..MAX_PROTO_DEPTH {
            let obj = self.heap.get(cur?)?;
            let acc = if getter { &obj.getters } else { &obj.setters };
            if let Some((_, v)) = acc.iter().find(|(k, _)| &**k == name) {
                return Some(v.clone());
            }
            // Trait accessors (class/prototype getters and setters) win over
            // the instance's own dynamic properties (AVM2 vtable semantics);
            // a dynamic property only shadows farther prototype accessors.
            if !at_start
                && (obj.slot_names.iter().any(|n| &**n == name)
                    || obj.props.iter().any(|(k, _)| &**k == name))
            {
                return None;
            }
            at_start = false;
            cur = obj.prototype;
        }
        None
    }

    /// `initproperty` performs trait initialization and is allowed to write
    /// `const` traits (class field initializers — corpus stage3d_*);
    /// only SetProperty enforces the #1074 read-only guard. Returns `true`
    /// when the write was handled as a const-slot initialization.
    fn init_property_const_slot(&mut self, id: ObjId, name: &str, value: Value) -> bool {
        if !self.slot_is_const_name(id, name) {
            return false;
        }
        let slot_idx = self
            .heap
            .get(id)
            .and_then(|obj| obj.slot_names.iter().position(|n| &**n == name));
        let Some(i) = slot_idx else {
            self.heap.set_prop(id, Rc::from(name), value);
            return true;
        };
        if let Some(obj) = self.heap.get_mut(id) {
            if i >= obj.slots.len() {
                obj.slots.resize(i + 1, Value::Undefined);
            }
            obj.slots[i] = value;
        }
        true
    }

    fn set_property_vm(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        mut value: Value,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        // Property reads retry a missing qualified name with its local name.
        // Do the same for writes so an existing local slot/setter/native
        // property is used instead of being mistaken for a new sealed property.
        if let Some((uri, local)) = name.rsplit_once("::") {
            if !local.is_empty() {
                let direct_exists = self.heap.lookup(id, name).is_some()
                    || self.lookup_accessor(id, name, true).is_some()
                    || self.lookup_accessor(id, name, false).is_some();
                let local_exists = self.heap.lookup(id, local).is_some()
                    || self.lookup_accessor(id, local, true).is_some()
                    || self.lookup_accessor(id, local, false).is_some()
                    || (self.object_is_text_field(id)
                        && self.text_field_simple_prop(id, local).is_some());
                let flex_internal_dynamic = uri == "http://www.adobe.com/2006/flex/mx/internal"
                    && self.sealed_object_class_name(id).is_none();
                if !direct_exists && (local_exists || flex_internal_dynamic) {
                    return self.set_property_vm(abc, id, local, value, offset);
                }
            }
        }
        // Assigning a same-named dynamic value to a class prototype must not
        // overwrite its vtable trait.  Flash keeps the class slot/method/
        // accessor and ignores that prototype write; new prototype properties
        // (for example test_proto_var) remain ordinary dynamic properties.
        if self.class_idx_by_proto.contains_key(&id)
            && self.heap.get(id).map(|o| {
                o.slot_names.iter().any(|key| &**key == name)
                    || o.trait_names.iter().any(|key| &**key == name)
                    || o.getters.iter().any(|(key, _)| &**key == name)
                    || o.setters.iter().any(|(key, _)| &**key == name)
            })
            .unwrap_or(false)
        {
            return Ok(());
        }
        if matches!(name, "tabEnabled" | "tabIndex" | "tabChildren")
            && self.object_is_display(id)
            && self.display_set_prop(id, name, &value, offset)?
        {
            return Ok(());
        }
        // flash.utils.Timer.delay validates like Flash (#2066) and changing
        // it while running reschedules the next tick relative to now.
        // flash.utils.Timer.delay validates like Flash (#2066) and changing
        // it while running reschedules the next tick relative to now.
        if (name == "delay" || name == "repeatCount")
            && self.timer_states.iter().any(|(tid, _)| *tid == id)
        {
            if name == "delay" {
                let d = value.as_number();
                if !d.is_finite() || d < 0.0 {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.utils::Timer/set delay()"),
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
                let now = self.clock_now_ms();
                let seq = self.next_timer_seq;
                self.next_timer_seq += 1;
                if let Some((_, st)) = self.timer_states.iter_mut().find(|(tid, _)| *tid == id) {
                    st.delay_ms = d;
                    if st.running {
                        // Reschedule from now, ordering the timer after all
                        // others (fresh order sequence), like Flash.
                        st.next_due_ms = now + Self::timer_interval(d);
                        st.seq = seq;
                    }
                }
                self.heap.set_prop(id, Rc::from("delay"), Value::Number(d));
            } else {
                let r = value.as_int32();
                let mut stopped = false;
                if let Some((_, st)) = self.timer_states.iter_mut().find(|(tid, _)| *tid == id) {
                    st.repeat_count = r;
                    // Setting repeatCount to an already-reached nonzero count
                    // stops the timer without dispatching timerComplete.
                    if r != 0 && r <= st.current_count {
                        st.running = false;
                        stopped = true;
                    }
                }
                self.heap
                    .set_prop(id, Rc::from("repeatCount"), Value::Number(f64::from(r)));
                if stopped {
                    self.timer_sync_props(id);
                }
            }
            return Ok(());
        }
        if self.object_is_application_domain(id) && name == "domainMemory" {
            let too_short = match &value {
                Value::Object(memory) => self
                    .heap
                    .get(*memory)
                    .and_then(|o| o.bytearray.as_ref())
                    .map(|ba| ba.length() < 1024)
                    .unwrap_or(false),
                _ => false,
            };
            if too_short {
                return Err(self.domain_memory_length_error(offset));
            }
            let next = match &value {
                Value::Object(memory)
                    if self
                        .heap
                        .get(*memory)
                        .map(|o| o.bytearray.is_some())
                        .unwrap_or(false) =>
                {
                    Some(*memory)
                }
                Value::Null | Value::Undefined => None,
                _ => {
                    let err = self.new_error_obj(
                        "TypeError",
                        "Error #1034: Type Coercion failed: cannot convert value to flash.utils.ByteArray.",
                        1034,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
            };
            if let Some(memory) = next {
                self.domain_memory.insert(id, memory);
            } else {
                self.domain_memory.remove(&id);
            }
            return Ok(());
        }
        if name == "prototype"
            && self.heap.get(id).map(|o| o.is_function_obj).unwrap_or(false)
        {
            let p = match value {
                Value::Object(p) => Some(p),
                _ => None,
            };
            if let Some(o) = self.heap.get_mut(id) {
                o.es3_prototype = p;
                o.props.retain(|(k, _)| &**k != "prototype");
            }
            return Ok(());
        }
        if self.heap.get(id).map(|o| o.matrix3d.is_some()).unwrap_or(false) {
            match name {
                "rawData" => {
                    if let Value::Object(vid) = value {
                        let vals = self.heap.get(vid).and_then(|o| o.vector.as_ref()).map(|v| {
                            v.items
                                .iter()
                                .map(|x| x.as_number())
                                .collect::<Vec<f64>>()
                        });
                        if let Some(vals) = vals {
                            if vals.len() == 16 {
                                if let Some(m) =
                                    self.heap.get_mut(id).and_then(|o| o.matrix3d.as_mut())
                                {
                                    m.set_raw_data(&vals);
                                }
                            }
                        }
                    }
                    return Ok(());
                }
                "position" => {
                    let v3 = match &value {
                        Value::Object(vid) => {
                            self.heap.get(*vid).and_then(|o| o.vector3d)
                        }
                        _ => None,
                    };
                    if let Some(v) = v3 {
                        if let Some(m) =
                            self.heap.get_mut(id).and_then(|o| o.matrix3d.as_mut())
                        {
                            m.set_position(v);
                        }
                    }
                    return Ok(());
                }
                _ => {
                    if name.len() == 3
                        && name.as_bytes()[0] == b'm'
                        && (b'1'..=b'4').contains(&name.as_bytes()[1])
                        && (b'1'..=b'4').contains(&name.as_bytes()[2])
                    {
                        let n = self.coerce_to_number_vm(abc, &value, offset)?;
                        let idx = ((name.as_bytes()[1] - b'1') * 4
                            + (name.as_bytes()[2] - b'1')) as usize;
                        if let Some(m) =
                            self.heap.get_mut(id).and_then(|o| o.matrix3d.as_mut())
                        {
                            let mut data = m.raw_data();
                            data[idx] = n;
                            m.set_raw_data(&data);
                        }
                        return Ok(());
                    }
                }
            }
        }
        if self.heap.get(id).map(|o| o.vector3d.is_some()).unwrap_or(false) {
            let slot = match name {
                "x" => Some(0usize),
                "y" => Some(1usize),
                "z" => Some(2usize),
                "w" => Some(3usize),
                _ => None,
            };
            if let Some(idx) = slot {
                let n = self.coerce_to_number_vm(abc, &value, offset)?;
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(v) = o.vector3d.as_mut() {
                        v[idx] = n;
                    }
                }
                return Ok(());
            }
        }
        if self.heap.get(id).map(|o| o.vector.is_some()).unwrap_or(false) {
            let (elem, fixed, len) = match self.heap.get(id).and_then(|o| o.vector.as_ref()) {
                Some(v) => (v.elem.clone(), v.fixed, v.items.len()),
                None => (VectorElem::Star, false, 0),
            };
            if name == "length" {
                if fixed {
                    return Err(self.vector_fixed_error(offset));
                }
                let new_len = value.as_uint32() as usize;
                if let Some(vec) = self.heap.get_mut(id).and_then(|o| o.vector.as_mut()) {
                    vec.items.resize(new_len, Self::vector_default(&vec.elem));
                }
                return Ok(());
            }
            if name == "fixed" {
                if let Some(vec) = self.heap.get_mut(id).and_then(|o| o.vector.as_mut()) {
                    vec.fixed = value.as_bool();
                }
                return Ok(());
            }
            if let Some(idx) = Self::vector_index_name(name) {
                let coerced = self.vector_coerce_element(abc, &elem, value, offset)?;
                let final_v = match coerced {
                    Value::Undefined | Value::Null => Self::vector_default(&elem),
                    v => v,
                };
                if !fixed && idx == len {
                    if let Some(vec) = self.heap.get_mut(id).and_then(|o| o.vector.as_mut()) {
                        vec.items.push(final_v);
                    }
                    return Ok(());
                }
                if idx < len {
                    if let Some(vec) = self.heap.get_mut(id).and_then(|o| o.vector.as_mut()) {
                        vec.items[idx] = final_v;
                    }
                    return Ok(());
                }
                return Err(self.vector_range_error(idx as f64, len, offset));
            } else if let Ok(index) = name.parse::<f64>() {
                if self.swf_version >= 11 {
                    return Err(self.vector_range_error(index, len, offset));
                }
            }
        }
        // flash.display.GraphicsTrianglePath.culling: case-sensitive
        // "none"/"positive"/"negative"; other values (including
        // null) throw #2008 with the setter + throwError frames.
        if name == "culling"
            && self
                .class_idx_for_instance(id)
                .map(|ci| self.class_is_kind(ci, "GraphicsTrianglePath"))
                .unwrap_or(false)
        {
            let s = match &value {
                Value::Undefined => "none".to_string(),
                Value::String(s) => s.to_string(),
                v => self.value_to_string(v),
            };
            if !matches!(s.as_str(), "none" | "positive" | "negative") {
                self.frames.push(FrameInfo {
                    abc_id: 0,
                    method: 0,
                    class: None,
                    builtin: Some("flash.display::GraphicsTrianglePath/set culling()"),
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
            self.heap.set_prop(id, Rc::from("culling"), Value::String(Rc::from(s)));
            return Ok(());
        }
        // flash.net.Socket.endian validates like ByteArray.endian
        // (case-sensitive bigEndian/littleEndian, null/undefined and
        // other values throw) with its own builtin frame.
        if name == "endian"
            && self
                .class_idx_for_instance(id)
                .map(|ci| self.class_is_kind(ci, "Socket"))
                .unwrap_or(false)
        {
            let s = match &value {
                Value::Null | Value::Undefined => {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.net::Socket/set endian()"),
                    });
                    let err = self.new_error_obj(
                        "TypeError",
                        "Error #2007: Parameter endian must be non-null.",
                        2007,
                    );
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                Value::String(s) => s.to_string(),
                v => self.value_to_string(v),
            };
            match s.as_str() {
                "bigEndian" | "littleEndian" => {
                    self.heap.set_prop(id, Rc::from("endian"), Value::String(Rc::from(s)));
                    return Ok(());
                }
                _ => {
                    self.frames.push(FrameInfo {
                        abc_id: 0,
                        method: 0,
                        class: None,
                        builtin: Some("flash.net::Socket/set endian()"),
                    });
                    let err = self.new_error_obj(
                        "ArgumentError",
                        "Error #2008: Parameter type must be one of the accepted values.",
                        2008,
                    );
                    self.frames.pop();
                    return Err(Avm2Error::Threw { value: err, offset });
                }
            }
        }
        if self.heap.get(id).map(|o| o.bytearray.is_some()).unwrap_or(false) {
            if !name.is_empty() && name.bytes().all(|b| b.is_ascii_digit()) {
                if let Ok(idx) = name.parse::<usize>() {
                    let n = self.coerce_to_number_vm(abc, &value, offset)?;
                    let byte = (to_uint32(n) & 0xff) as u8;
                    if let Some(ba) = self.ba_mut(id) {
                        if idx >= ba.bytes.len() {
                            ba.bytes.resize(idx + 1, 0);
                        }
                        ba.bytes[idx] = byte;
                    }
                    return Ok(());
                }
            }
            match name {
                "length" => {
                    let n = value.as_uint32() as usize;
                    if let Some(ba) = self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut()) {
                        ba.set_length(n);
                    }
                    return Ok(());
                }
                "position" => {
                    let n = value.as_uint32() as usize;
                    if let Some(ba) = self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut()) {
                        ba.set_position(n);
                    }
                    return Ok(());
                }
                "endian" => {
                    let s = match &value {
                        Value::Null | Value::Undefined => {
                            self.frames.push(FrameInfo {
                                abc_id: 0,
                                method: 0,
                                class: None,
                                builtin: Some("flash.utils::ByteArray/set endian()"),
                            });
                            let err = self.new_error_obj(
                                "TypeError",
                                "Error #2007: Parameter endian must be non-null.",
                                2007,
                            );
                            self.frames.pop();
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                        Value::String(s) => s.to_string(),
                        v => self.value_to_string(v),
                    };
                    let e = match s.as_str() {
                        "bigEndian" => crate::avm2_bytearray::Endian::BigEndian,
                        "littleEndian" => crate::avm2_bytearray::Endian::LittleEndian,
                        _ => {
                            self.frames.push(FrameInfo {
                                abc_id: 0,
                                method: 0,
                                class: None,
                                builtin: Some("flash.utils::ByteArray/set endian()"),
                            });
                            let err = self.new_error_obj(
                                "ArgumentError",
                                "Error #2008: Parameter type must be one of the accepted values.",
                                2008,
                            );
                            self.frames.pop();
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                    };
                    if let Some(ba) = self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut()) {
                        ba.set_endian(e);
                    }
                    return Ok(());
                }
                "objectEncoding" => {
                    let v = value.as_uint32();
                    let enc = match v {
                        0 => 0,
                        3 => 3,
                        _ => {
                            let err = self.new_error_obj(
                                "ArgumentError",
                                "Error #2008: Parameter objectEncoding must be one of the accepted values.",
                                2008,
                            );
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                    };
                    if let Some(ba) = self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut()) {
                        ba.object_encoding = enc;
                    }
                    return Ok(());
                }
                "shareable" => return Ok(()),
                _ => {}
            }
        }
        if self.heap.get(id).map(|o| o.bitmap.is_some()).unwrap_or(false) {
            match name {
                "bitmapData" => {
                    let next = match &value {
                        Value::Null | Value::Undefined => None,
                        Value::Object(did)
                            if self
                                .heap
                                .get(*did)
                                .map(|o| o.bitmap_data.is_some())
                                .unwrap_or(false) =>
                        {
                            Some(*did)
                        }
                        _ => {
                            let err = self.new_error_obj(
                                "TypeError",
                                "Error #1034: Type Coercion failed: cannot convert value to flash.display.BitmapData.",
                                1034,
                            );
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                    };
                    let (bw, bh) = next.map(|d| self.bitmap_data_dims(d)).unwrap_or((0, 0));
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(b) = o.bitmap.as_mut() {
                            b.bitmap_data = next;
                            b.width = bw;
                            b.height = bh;
                        }
                    }
                    return Ok(());
                }
                "pixelSnapping" => {
                    let s = self.value_to_string(&value);
                    match crate::avm2_bitmapdata::PixelSnapping::parse(&s) {
                        Ok(p) => {
                            if let Some(o) = self.heap.get_mut(id) {
                                if let Some(b) = o.bitmap.as_mut() {
                                    b.pixel_snapping = Rc::from(p.as_str());
                                }
                            }
                            return Ok(());
                        }
                        Err(_) => {
                            let err = self.new_error_obj(
                                "ArgumentError",
                                "Error #2008: Parameter pixelSnapping must be one of the accepted values.",
                                2008,
                            );
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                    }
                }
                "smoothing" => {
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(b) = o.bitmap.as_mut() {
                            b.smoothing = value.as_bool();
                        }
                    }
                    return Ok(());
                }
                _ => {}
            }
        }
        if name == "lastIndex"
            && self.heap.get(id).map(|o| o.regexp.is_some()).unwrap_or(false)
        {
            let idx = value.as_int32() as isize as usize;
            if let Some(o) = self.heap.get_mut(id) {
                if let Some(r) = o.regexp.as_mut() {
                    r.last_index = idx;
                }
            }
            return Ok(());
        }
        if self.mouse_class_object() == Some(id) && name == "cursor" {
            self.set_mouse_cursor(&value, offset)?;
            return Ok(());
        }
        if let Some(setter) = self.lookup_accessor(id, name, false) {
            self.call_value(abc, setter, Value::Object(id), vec![value], offset)?;
            return Ok(());
        }
        let sealed_class = self.sealed_object_class_name(id);
        let class_name = sealed_class.clone().unwrap_or_else(|| {
            self.class_idx_for_instance(id)
                .map(|ci| self.av_error_class_name(ci))
                .unwrap_or_else(|| "Object".to_string())
        });
        if sealed_class.is_some() && self.object_method_trait(id, name) {
            let err = self.new_error_obj(
                "ReferenceError",
                &format!("Error #1037: Cannot assign to a method {name} on {class_name}."),
                1037,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        }
        if sealed_class.is_some()
            && (self.lookup_accessor(id, name, true).is_some()
                || self.slot_is_const_name(id, name))
        {
            let err = self.new_error_obj(
                "ReferenceError",
                &format!("Error #1074: Illegal write to read-only property {name} on {class_name}."),
                1074,
            );
            return Err(Avm2Error::Threw { value: err, offset });
        }
        if self.object_is_display(id) && !self.object_has_own_slot(id, name) {
            if self.display_set_prop(id, name, &value, offset)? {
                return Ok(());
            }
        }
        if let Some(owner) = self.heap.get(id).and_then(|o| o.transform_of) {
            if self.transform_set_prop(owner, name, &value, offset)? {
                return Ok(());
            }
        }
        // Assigning through SetProperty to a typed slot trait coerces the
        // value to the declared type (e.g. `var cast: Vector.<int> = x`).
        if let Some(sid) = self
            .heap
            .get(id)
            .and_then(|o| o.slot_names.iter().position(|n| &**n == name))
            .map(|i| i + 1)
        {
            if let Some(tname) = self.slot_types.get(&(id, sid)).cloned() {
                value = self.coerce_to_type_value(abc, &value, &tname, offset)?;
            }
        }
        // Match the sealed-object rule used by property reads, but report a
        // failed [[Put]] as #1056.  Keep Some(Undefined) slots valid and use
        // the same package-namespace alias fallback as the read path.
        let found = self.heap.lookup(id, name).or_else(|| {
            let alias = self.package_namespace_alias(id, name)?;
            self.heap.lookup(id, &alias)
        });
        let has_accessor = self.lookup_accessor(id, name, true).is_some()
            || self.lookup_accessor(id, name, false).is_some();
        let has_native_text_field_prop = self.object_is_text_field(id)
            && self.text_field_simple_prop(id, name).is_some();
        if found.is_none() && !has_accessor && !has_native_text_field_prop {
            if let Some(class) = self.sealed_object_class_name(id) {
                return Err(self.dynamic_ref_error_with_class(
                    1056, name, &class, offset,
                ));
            }
        }
        if (id == self.script_global || Some(id) == self.current_domain_global())
            && !self.object_has_own_slot(id, name)
            && self.global_scope_name_is_builtin(name)
        {
            // Playerglobal traits on the global scope (builtin classes and
            // top-level functions) take precedence over dynamic writes made
            // to a script global object (`this["int"] = "global"` does not
            // replace the `int` class).
            return Ok(());
        }
        self.set_dynamic_prop(id, name, value);
        Ok(())
    }

    fn global_scope_name_is_builtin(&self, name: &str) -> bool {
        match self.heap.lookup(self.global_scope, name) {
            Some(Value::Object(id)) => {
                self.class_idx_by_obj.contains_key(&id)
                    || self
                        .heap
                        .get(id)
                        .map(|o| o.is_function_obj || o.builtin.is_some())
                        .unwrap_or(false)
            }
            Some(Value::Undefined) => name == "undefined",
            Some(Value::Number(n)) if name == "NaN" || name == "Infinity" => {
                n.is_nan() || n.is_infinite() || n == 0.0
            }
            _ => false,
        }
    }

    fn set_dynamic_prop(&mut self, id: ObjId, name: &str, value: Value) {
        if self.heap.get(id).map(|o| o.is_array).unwrap_or(false) {
            if name == "length" {
                self.array_set_len(id, value.as_uint32() as usize);
                return;
            }
            if let Some(idx) = array_index_from_key(name) {
                self.array_set(id, idx, value);
                return;
            }
        }
        self.heap.set_prop(id, Rc::from(name), value);
    }

    /// True when `v` is a callable function value (used by String.replace's
    /// callback form).
    fn is_callable_value(&self, v: &Value) -> bool {
        if let Value::Object(id) = v {
            self.class_idx_by_obj.contains_key(id)
                || self
                    .heap
                    .get(*id)
                    .map(|o| {
                        o.script_method.is_some()
                            || o.native.is_some()
                            || o.builtin.is_some()
                            || o.is_function_obj
                    })
                    .unwrap_or(false)
        } else {
            false
        }
    }

    fn alloc_regexp_from_args(&mut self, abc: &abc::AbcFile, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        if let Some(Value::Object(pid)) = args.first() {
            if let Some(other) = self.heap.get(*pid).and_then(|o| o.regexp.clone()) {
                let no_flags = args.get(1).map_or(true, |v| matches!(v, Value::Undefined));
                if no_flags {
                    return self.alloc_regexp_source(&other.source, &other.flags, offset);
                }
                let err = self.new_error_obj(
                    "TypeError",
                    "Error #1100: Cannot supply flags when constructing one RegExp from another.",
                    1100,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
        }
        let source = match args.first() {
            None | Some(Value::Undefined) => String::new(),
            Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
        };
        let flags = match args.get(1) {
            None | Some(Value::Undefined) => String::new(),
            Some(v) => self.coerce_to_string_vm(abc, v, offset, 0)?,
        };
        self.alloc_regexp_source(&source, &flags, offset)
    }

    fn alloc_regexp_source(&mut self, source: &str, raw_flags: &str, _offset: usize) -> Result<Value, Avm2Error> {
        let (mut g, mut i, mut m, mut s, mut x) = (false, false, false, false, false);
        for c in raw_flags.chars() {
            match c {
                'g' => g = true,
                'i' => i = true,
                'm' => m = true,
                's' => s = true,
                'x' => x = true,
                _ => {}
            }
        }
        let mut canon = String::new();
        if g { canon.push('g'); }
        if i { canon.push('i'); }
        if m { canon.push('m'); }
        if s { canon.push('s'); }
        if x { canon.push('x'); }
        let mut module_flags = String::new();
        if g { module_flags.push('g'); }
        if i { module_flags.push('i'); }
        if m { module_flags.push('m'); }
        if s { module_flags.push('s'); }
        if x { module_flags.push('x'); }
        let regex = crate::avm2_regexp::Regex::compile(source, &module_flags)
            .ok()
            .map(Rc::new);
        let proto = self
            .class_by_name
            .get("RegExp")
            .map(|&ci| self.classes[ci].proto_obj);
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            regexp: Some(RegExpObj {
                regex,
                source: Rc::from(source),
                flags: Rc::from(canon.as_str()),
                last_index: 0,
            }),
            ..Default::default()
        });
        Ok(Value::Object(id))
    }

    /// `x` (extended) flag: drop unescaped whitespace and `#` comments
    /// outside character classes. Escaped characters are preserved so the
    /// engine's escape parser turns `\ ` into a literal space.
    fn preprocess_extended(source: &str) -> String {
        let units: Vec<u16> = source.encode_utf16().collect();
        let mut out: Vec<u16> = Vec::with_capacity(units.len());
        let mut in_class = false;
        let mut i = 0;
        while i < units.len() {
            let c = units[i];
            if c == b'\\' as u16 {
                out.push(c);
                if i + 1 < units.len() {
                    out.push(units[i + 1]);
                    i += 2;
                } else {
                    i += 1;
                }
                continue;
            }
            if in_class {
                if c == b']' as u16 {
                    in_class = false;
                }
                out.push(c);
                i += 1;
                continue;
            }
            if c == b'[' as u16 {
                in_class = true;
                out.push(c);
                i += 1;
                continue;
            }
            if c == b'#' as u16 {
                while i < units.len() && units[i] != 10 && units[i] != 13 {
                    i += 1;
                }
                continue;
            }
            if matches!(c, 9 | 10 | 11 | 12 | 13 | 32) {
                i += 1;
                continue;
            }
            out.push(c);
            i += 1;
        }
        String::from_utf16_lossy(&out)
    }

    /// Resolve a String method's pattern argument to a RegExp object: an
    /// existing RegExp is used as-is, anything else is coerced to a string
    /// and compiled with no flags (Ruffle behavior).
    fn regexp_obj_for_pattern(&mut self, abc: &abc::AbcFile, v: &Value, offset: usize) -> Result<ObjId, Avm2Error> {
        if let Value::Object(id) = v {
            if self.heap.get(*id).map(|o| o.regexp.is_some()).unwrap_or(false) {
                return Ok(*id);
            }
        }
        let s = self.coerce_to_string_vm(abc, v, offset, 0)?;
        let rv = self.alloc_regexp_source(&s, "", offset)?;
        match rv {
            Value::Object(id) => Ok(id),
            _ => unreachable!(),
        }
    }

    /// Execute a RegExp against `text`, honoring the `g` flag through the
    /// stored `lastIndex`, and update `lastIndex` to the match end like
    /// Ruffle's `RegExpData::exec`.
    fn regex_exec_on(&mut self, id: ObjId, text: &str) -> Option<crate::avm2_regexp::Match> {
        let info = self.heap.get(id).and_then(|o| o.regexp.clone())?;
        let regex = info.regex.as_ref()?;
        let is_global = info.flags.contains('g');
        let start = if is_global { info.last_index } else { 0 };
        if start > text.encode_utf16().count() {
            return None;
        }
        let m = regex.find_at(text, start)?;
        if is_global {
            if let Some(o) = self.heap.get_mut(id) {
                if let Some(r) = o.regexp.as_mut() {
                    r.last_index = m.end;
                }
            }
        }
        Some(m)
    }

    fn regexp_string_value(info: &RegExpObj) -> String {
        format!("/{}/{}", info.source, info.flags)
    }

    fn u16_len(s: &str) -> usize {
        s.encode_utf16().count()
    }

    fn u16_slice(s: &str, start: usize, end: usize) -> String {
        let units: Vec<u16> = s.encode_utf16().collect();
        let end = end.min(units.len());
        let start = start.min(end);
        String::from_utf16_lossy(&units[start..end])
    }

    fn find_u16_index(hay: &str, needle: &str) -> Option<usize> {
        let h: Vec<u16> = hay.encode_utf16().collect();
        let n: Vec<u16> = needle.encode_utf16().collect();
        if n.is_empty() {
            return Some(0);
        }
        if n.len() > h.len() {
            return None;
        }
        (0..=h.len() - n.len()).find(|&i| h[i..i + n.len()] == n[..])
    }

    /// Shared `String.replace` implementation. `pattern` is the regexp
    /// object id or None for a literal string pattern.
    fn string_replace_impl(
        &mut self,
        abc: &abc::AbcFile,
        text: &str,
        pattern: Value,
        replacement: Value,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let regexp_id = if let Value::Object(id) = &pattern {
            if self.heap.get(*id).map(|o| o.regexp.is_some()).unwrap_or(false) {
                Some(*id)
            } else {
                None
            }
        } else {
            None
        };
        if let Some(rid) = regexp_id {
            let info = match self.heap.get(rid).and_then(|o| o.regexp.clone()) {
                Some(i) => i,
                None => return Ok(Value::String(Rc::from(text))),
            };
            let Some(regex) = info.regex.clone() else {
                return Ok(Value::String(Rc::from(text)));
            };
            let is_global = info.flags.contains('g');
            let callback = if self.is_callable_value(&replacement) {
                Some(replacement.clone())
            } else {
                None
            };
            let template = if callback.is_none() {
                Some(self.coerce_to_string_vm(abc, &replacement, offset, 0)?)
            } else {
                None
            };
            let mut out = String::new();
            let mut start = 0usize;
            let total = Self::u16_len(text);
            let mut next = regex.find_at(text, start);
            if next.is_none() {
                return Ok(Value::String(Rc::from(text)));
            }
            while let Some(m) = next {
                out.push_str(&Self::u16_slice(text, start, m.start));
                let piece = if let Some(f) = &callback {
                    let mut args: Vec<Value> = Vec::new();
                    args.push(Value::String(Rc::from(Self::u16_slice(text, m.start, m.end))));
                    for g in m.captures.iter().skip(1) {
                        // flash passes "" for non-participating captures.
                        let s = match g {
                            Some((a, b)) => Self::u16_slice(text, *a, *b),
                            None => String::new(),
                        };
                        args.push(Value::String(Rc::from(s)));
                    }
                    args.push(Value::Number(m.start as f64));
                    args.push(Value::String(Rc::from(text)));
                    let v = self.call_value(abc, f.clone(), Value::Null, args, offset)?;
                    self.coerce_to_string_vm(abc, &v, offset, 0)?
                } else {
                    regex.expand(template.as_deref().unwrap_or(""), text, &m)
                };
                out.push_str(&piece);
                start = m.end;
                if m.start == m.end {
                    if start >= total {
                        break;
                    }
                    out.push_str(&Self::u16_slice(text, start, start + 1));
                    start += 1;
                }
                if !is_global {
                    break;
                }
                next = if start <= total { regex.find_at(text, start) } else { None };
            }
            out.push_str(&Self::u16_slice(text, start, total));
            return Ok(Value::String(Rc::from(out)));
        }
        // Literal string pattern.
        let pat = self.coerce_to_string_vm(abc, &pattern, offset, 0)?;
        let pos = match Self::find_u16_index(text, &pat) {
            Some(p) => p,
            None => return Ok(Value::String(Rc::from(text))),
        };
        let mut out = Self::u16_slice(text, 0, pos);
        if self.is_callable_value(&replacement) {
            let args = vec![
                Value::String(Rc::from(pat.as_str())),
                Value::Number(pos as f64),
                Value::String(Rc::from(text)),
            ];
            let v = self.call_value(abc, replacement, Value::Null, args, offset)?;
            out.push_str(&self.coerce_to_string_vm(abc, &v, offset, 0)?);
        } else {
            let r = self.coerce_to_string_vm(abc, &replacement, offset, 0)?;
            out.push_str(&r);
        }
        out.push_str(&Self::u16_slice(text, pos + Self::u16_len(&pat), Self::u16_len(text)));
        Ok(Value::String(Rc::from(out)))
    }

    /// Decode raw ByteArray bytes the way `toString` / `trace` does: strip a
    /// leading UTF-8 or UTF-16 BOM, then decode lossily. Embedded NULs are
    /// preserved.
    fn bytearray_text(bytes: &[u8]) -> String {
        if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
            Self::decode_avm_utf8(rest)
        } else if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .map(|c| u16::from_le_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
            let units: Vec<u16> = rest
                .chunks_exact(2)
                .map(|c| u16::from_be_bytes([c[0], c[1]]))
                .collect();
            String::from_utf16_lossy(&units)
        } else {
            Self::decode_avm_utf8(bytes)
        }
    }

    /// Flash's permissive AVM UTF-8 decoder (`DecodeAvmUtf8`): bytes that do
    /// not form a valid multi-byte sequence are kept as their raw Latin-1
    /// code unit instead of being replaced with U+FFFD.
    fn decode_avm_utf8(bytes: &[u8]) -> String {
        let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
        let mut index = 0usize;
        while index < bytes.len() {
            let first = bytes[index];
            let ones = first.leading_ones();
            index += 1;
            if ones <= 1 {
                units.push(first as u16);
                continue;
            }
            let mb_count = (ones.saturating_sub(1)).min(3) as usize;
            let bm = u8::MAX.checked_shr(ones).unwrap_or(0);
            let mut ch = (bm & first) as u32;
            if index + mb_count <= bytes.len() {
                let mb = &bytes[index..index + mb_count];
                let mut ok = true;
                for &b in mb {
                    if b.leading_ones() != 1 {
                        ok = false;
                        break;
                    }
                    ch = (ch << 6) | ((b & 0x3f) as u32);
                }
                if ok && ch >= 0x80 {
                    index += mb_count;
                    if ch < 0x10000 {
                        units.push(ch as u16);
                    } else {
                        let c = ch - 0x10000;
                        units.push(0xD800 + ((c >> 10) as u16));
                        units.push(0xDC00 + ((c & 0x3FF) as u16));
                    }
                    continue;
                }
            }
            units.push(first as u16);
        }
        // Preserve lone surrogate code units (CESU-8 style input) as
        // private-use markers U+E000..U+E7FF: Rust strings cannot hold
        // unpaired surrogates. escape()/encodeURI decode the markers back.
        let mut out = String::with_capacity(units.len());
        for r in char::decode_utf16(units.into_iter()) {
            match r {
                Ok(c) => out.push(c),
                Err(e) => {
                    let u = e.unpaired_surrogate();
                    out.push(
                        char::from_u32(0xE000 + (u as u32 - 0xD800))
                            .unwrap_or('\u{FFFD}'),
                    );
                }
            }
        }
        out
    }

    fn decode_utf_bytes(bytes: &[u8]) -> String {
        let bytes = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]).unwrap_or(bytes);
        let bytes = match bytes.iter().position(|b| *b == 0) {
            Some(n) => &bytes[..n],
            None => bytes,
        };
        Self::decode_avm_utf8(bytes)
    }

    fn decode_utf16_units(raw: &[u8], little: bool) -> String {
        let mut units: Vec<u16> = raw
            .chunks_exact(2)
            .map(|c| {
                if little {
                    u16::from_le_bytes([c[0], c[1]])
                } else {
                    u16::from_be_bytes([c[0], c[1]])
                }
            })
            .collect();
        if raw.len() % 2 != 0 {
            units.push(0xFFFD);
        }
        char::decode_utf16(units)
            .map(|r| r.unwrap_or(char::REPLACEMENT_CHARACTER))
            .collect()
    }

    fn is_shift_jis_label(label: &str) -> bool {
        matches!(
            label.trim().to_ascii_lowercase().as_str(),
            "shift-jis" | "shift_jis" | "sjis" | "csshiftjis" | "ms_kanji" | "windows-31j" | "x-sjis"
        )
    }

    fn shift_jis_table() -> &'static [(char, [u8; 2])] {
        &[
            ('次', [0x8E, 0x9F]),
            ('滋', [0x8E, 0xA0]),
            ('治', [0x8E, 0xA1]),
            ('爾', [0x8E, 0xA2]),
            ('璽', [0x8E, 0xA3]),
            ('痔', [0x8E, 0xA4]),
            ('磁', [0x8E, 0xA5]),
            ('示', [0x8E, 0xA6]),
            ('而', [0x8E, 0xA7]),
            ('耳', [0x8E, 0xA8]),
            ('自', [0x8E, 0xA9]),
            ('蒔', [0x8E, 0xAA]),
            ('辞', [0x8E, 0xAB]),
            ('汐', [0x8E, 0xAC]),
            ('鹿', [0x8E, 0xAD]),
        ]
    }

    fn decode_shift_jis(raw: &[u8]) -> String {
        let table = Self::shift_jis_table();
        let mut out = String::new();
        let mut i = 0;
        while i < raw.len() {
            let b = raw[i];
            if b < 0x80 {
                out.push(b as char);
                i += 1;
            } else if (0xA1..=0xDF).contains(&b) {
                out.push(char::from_u32(0xFF61 + (b - 0xA1) as u32).unwrap_or('?'));
                i += 1;
            } else if ((0x81..=0x9F).contains(&b) || (0xE0..=0xFC).contains(&b)) && i + 1 < raw.len() {
                let pair = [b, raw[i + 1]];
                if let Some((c, _)) = table.iter().find(|(_, p)| *p == pair) {
                    out.push(*c);
                } else {
                    out.push('\u{FFFD}');
                }
                i += 2;
            } else {
                out.push('\u{FFFD}');
                i += 1;
            }
        }
        out
    }

    fn encode_shift_jis(value: &str) -> Vec<u8> {
        let table = Self::shift_jis_table();
        let mut out = Vec::with_capacity(value.len());
        for c in value.chars() {
            if (c as u32) < 0x80 {
                out.push(c as u8);
            } else if let Some((_, p)) = table.iter().find(|(ch, _)| *ch == c) {
                out.extend_from_slice(p);
            } else if (0xFF61..=0xFF9F).contains(&(c as u32)) {
                out.push((c as u32 - 0xFF61 + 0xA1) as u8);
            } else {
                out.push(b'?');
            }
        }
        out
    }

    fn decode_multi_byte(raw: &[u8], charset: &str) -> String {
        let label = charset.trim().to_ascii_lowercase();
        let decoded = if Self::is_shift_jis_label(&label) {
            Self::decode_shift_jis(raw)
        } else {
            match label.as_str() {
                "utf-8" | "utf8" => String::from_utf8_lossy(raw).into_owned(),
                "utf-16le" | "unicode" => {
                    let raw = raw.strip_prefix(&[0xFF, 0xFE]).unwrap_or(raw);
                    Self::decode_utf16_units(raw, true)
                }
                "utf-16be" => {
                    let raw = raw.strip_prefix(&[0xFE, 0xFF]).unwrap_or(raw);
                    Self::decode_utf16_units(raw, false)
                }
                "utf-16" => {
                    if let Some(rest) = raw.strip_prefix(&[0xFE, 0xFF]) {
                        Self::decode_utf16_units(rest, false)
                    } else {
                        let rest = raw.strip_prefix(&[0xFF, 0xFE]).unwrap_or(raw);
                        Self::decode_utf16_units(rest, true)
                    }
                }
                "iso-8859-1" | "iso8859-1" | "latin1" | "windows-1252" | "cp1252" => {
                    raw.iter().map(|&b| b as char).collect()
                }
                _ => String::from_utf8_lossy(raw).into_owned(),
            }
        };
        match decoded.find('\0') {
            Some(n) => decoded[..n].to_string(),
            None => decoded,
        }
    }

    fn encode_multi_byte(value: &str, charset: &str) -> Vec<u8> {
        let label = charset.trim().to_ascii_lowercase();
        if Self::is_shift_jis_label(&label) {
            return Self::encode_shift_jis(value);
        }
        let utf16 = |little: bool| -> Vec<u8> {
            let mut out = Vec::with_capacity(value.len() * 2);
            for u in value.encode_utf16() {
                out.extend_from_slice(&if little { u.to_le_bytes() } else { u.to_be_bytes() });
            }
            out
        };
        match label.as_str() {
            "utf-16le" | "utf-16" | "unicode" => utf16(true),
            "utf-16be" => utf16(false),
            "iso-8859-1" | "iso8859-1" | "latin1" | "windows-1252" | "cp1252" => value
                .chars()
                .map(|c| u8::try_from(c as u32).unwrap_or(b'?'))
                .collect(),
            _ => value.as_bytes().to_vec(),
        }
    }

    fn ba_mut(&mut self, id: ObjId) -> Option<&mut crate::avm2_bytearray::ByteArrayData> {
        self.heap.get_mut(id).and_then(|o| o.bytearray.as_mut())
    }

    fn object_is_display(&self, id: ObjId) -> bool {
        self.heap.get(id).map(|o| o.display.is_some()).unwrap_or(false)
    }

    fn object_has_own_slot(&self, id: ObjId, name: &str) -> bool {
        self.heap
            .get(id)
            .map(|o| o.slot_names.iter().any(|n| &**n == name))
            .unwrap_or(false)
    }

    fn display_num_prop(&self, id: ObjId, name: &str, default: f64) -> f64 {
        match self.heap.lookup(id, name) {
            Some(Value::Number(n)) => n,
            Some(Value::Bool(b)) => {
                if b {
                    1.0
                } else {
                    0.0
                }
            }
            Some(Value::String(s)) => s.parse().unwrap_or(default),
            _ => default,
        }
    }

    fn loader_content_parent_of(&self, id: ObjId) -> Option<ObjId> {
        let parent = self.display_parent_of(id)?;
        let is_loader = self
            .class_idx_for_instance(parent)
            .map(|ci| self.class_is_kind(ci, "Loader"))
            .unwrap_or(false);
        if !is_loader {
            return None;
        }
        match self.heap.lookup(parent, "content") {
            Some(Value::Object(content)) if content == id => Some(parent),
            _ => None,
        }
    }

    fn display_root_of(&self, id: ObjId) -> Option<ObjId> {
        if Some(id) == self.stage_obj {
            return Some(id);
        }
        // A Loader's content is its own root clip, including bitmap content.
        // Its stage still comes from the Loader, so detaching the Loader also
        // detaches the content from the Stage.
        if self.loader_content_parent_of(id).is_some() {
            return Some(id);
        }
        let mut cur = id;
        for _ in 0..MAX_PROTO_DEPTH {
            if Some(cur) == self.stage_obj {
                return Some(cur);
            }
            let d = self.heap.get(cur)?.display.as_ref()?;
            if d.root_self {
                return Some(cur);
            }
            match d.parent {
                Some(p) => cur = p,
                None => return None,
            }
        }
        None
    }

    fn display_stage_of(&self, id: ObjId) -> Option<ObjId> {
        if let Some(loader) = self.loader_content_parent_of(id) {
            return self.display_stage_of(loader);
        }
        let root = self.display_root_of(id)?;
        self.heap.display_object(root)
            .and_then(|d| d.stage)
    }

    fn display_parent_of(&self, id: ObjId) -> Option<ObjId> {
        self.heap.display_object(id).and_then(|d| d.parent())
    }

    fn display_local_matrix(&self, id: ObjId) -> DispMat {
        self.heap.display_object(id)
            .map(|state| state.local_matrix())
            .unwrap_or(DispMat::IDENTITY)
    }

    /// Recompute cached scaleX/scaleY/rotation/skew from the raw matrix
    /// (mirrors Ruffle `DisplayObjectBase::cache_scale_rotation`).
    fn display_ensure_scale_rotation(&mut self, id: ObjId) {
        let Some(state) = self.heap.display_object_mut(id) else {
            return;
        };
        if state.transform_cached {
            return;
        }
        let a = f64::from(state.mat_a);
        let b = f64::from(state.mat_b);
        let c = f64::from(state.mat_c);
        let d = f64::from(state.mat_d);
        let rotation_x = b.atan2(a);
        let rotation_y = (-c).atan2(d);
        let scale_x = (a * a + b * b).sqrt();
        let scale_y = (c * c + d * d).sqrt();
        state.rotation = rotation_x.to_degrees();
        state.scale_x = scale_x * 100.0;
        state.scale_y = scale_y * 100.0;
        state.skew = rotation_y - rotation_x;
        state.transform_cached = true;
    }

    /// Rebuild matrix `a,b,c,d` from cached scale/rotation/skew using
    /// Flash's 16.16 fixed-point arithmetic (mirrors Ruffle).
    fn display_update_matrix_from_scale_rotation(&mut self, id: ObjId) {
        fn to_fixed16(value: f64) -> i32 {
            if value.abs() >= 32768.0 {
                i32::MIN
            } else {
                (value * 65536.0) as i32
            }
        }
        fn fixed16_mul_round(a: i32, b: i32) -> i32 {
            let product = (i64::from(a) * i64::from(b) + (1 << 15)) >> 16;
            product as i32
        }
        fn fixed16_sin_cos(degrees: i32) -> (i32, i32) {
            let d = f64::from(degrees) / 65536.0;
            let (sin, cos) = d.to_radians().sin_cos();
            (
                (sin * 65536.0).round() as i32,
                (cos * 65536.0).round() as i32,
            )
        }
        let Some(state) = self.heap.display_object_mut(id) else {
            return;
        };
        let rotation = to_fixed16(state.rotation);
        let skew = to_fixed16(state.skew.to_degrees());
        let scale_x = to_fixed16(state.scale_x / 100.0);
        let scale_y = to_fixed16(state.scale_y / 100.0);
        let (sin_x, cos_x) = fixed16_sin_cos(rotation);
        let (sin_y, cos_y) = fixed16_sin_cos(rotation.wrapping_add(skew));
        state.mat_a = (fixed16_mul_round(cos_x, scale_x) as f64 / 65536.0) as f32;
        state.mat_b = (fixed16_mul_round(sin_x, scale_x) as f64 / 65536.0) as f32;
        state.mat_c =
            (fixed16_mul_round(sin_y, scale_y).wrapping_neg() as f64 / 65536.0) as f32;
        state.mat_d = (fixed16_mul_round(cos_y, scale_y) as f64 / 65536.0) as f32;
    }

    fn display_set_scale_x(&mut self, id: ObjId, unit: f64) {
        self.display_ensure_scale_rotation(id);
        let new_pct = unit * 100.0;
        let changed = match self.heap.display_object_mut(id) {
            Some(state) if state.scale_x != new_pct => {
                state.scale_x = new_pct;
                true
            }
            _ => false,
        };
        if changed {
            self.display_update_matrix_from_scale_rotation(id);
        }
    }

    fn display_set_scale_y(&mut self, id: ObjId, unit: f64) {
        self.display_ensure_scale_rotation(id);
        let new_pct = unit * 100.0;
        let changed = match self.heap.display_object_mut(id) {
            Some(state) if state.scale_y != new_pct => {
                state.scale_y = new_pct;
                true
            }
            _ => false,
        };
        if changed {
            self.display_update_matrix_from_scale_rotation(id);
        }
    }

    fn new_matrix_value(&mut self, m: DispMat) -> Value {
        let proto = self.class_proto_obj("Matrix");
        let id = self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        });
        for (name, v) in [
            ("a", f64::from(m.a)),
            ("b", f64::from(m.b)),
            ("c", f64::from(m.c)),
            ("d", f64::from(m.d)),
            ("tx", m.tx as f64 / 20.0),
            ("ty", m.ty as f64 / 20.0),
        ] {
            self.heap.set_prop(id, Rc::from(name), Value::Number(v));
        }
        Value::Object(id)
    }

    fn display_transform_obj(&mut self, id: ObjId) -> ObjId {
        // Flash returns a fresh Transform facade object on every access
        // (`child.transform == child.transform` is false), each live-viewing
        // the same DisplayObject.
        let proto = self.class_proto_obj("Transform");
        self.heap.allocate(ScriptObject {
            prototype: proto,
            transform_of: Some(id),
            ..Default::default()
        })
    }

    fn transform_get_prop(&mut self, owner: ObjId, name: &str) -> Result<Option<Value>, Avm2Error> {
        match name {
            "perspectiveProjection" => {
                let v = self.perspective_transform_get(owner);
                Ok(Some(v))
            }
            "matrix" => {
                let has3d = self.heap.display_object(owner)
                    .map(|d| d.has_matrix3d)
                    .unwrap_or(false);
                if has3d {
                    return Ok(Some(Value::Null));
                }
                let m = self.display_local_matrix(owner);
                Ok(Some(self.new_matrix_value(m)))
            }
            "matrix3D" => {
                let (has3d, z) = self.heap.display_object(owner)
                    .map(|d| (d.has_matrix3d, d.z))
                    .unwrap_or((false, 0.0));
                if !has3d {
                    return Ok(Some(Value::Null));
                }
                let m = self.display_local_matrix(owner);
                let raw = [
                    f64::from(m.a),
                    f64::from(m.b),
                    0.0,
                    0.0,
                    f64::from(m.c),
                    f64::from(m.d),
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                    0.0,
                    m.tx as f64 / 20.0,
                    m.ty as f64 / 20.0,
                    z,
                    1.0,
                ];
                let m3 = crate::avm2_matrix3d::Matrix3D::with_raw_data(Some(&raw));
                Ok(Some(self.new_matrix3d_value(m3)))
            }
            "concatenatedMatrix" => {
                let m = if Some(owner) != self.stage_obj && self.display_is_descendant_of_stage(owner) {
                    self.display_global_matrix_ex(owner, false)
                } else {
                    let mut lm = self.display_local_matrix(owner);
                    let scale = self.stage_quality_scale();
                    lm.a *= scale;
                    lm.d *= scale;
                    lm
                };
                Ok(Some(self.new_matrix_value(m)))
            }
            "pixelBounds" => {
                let g = self.display_global_matrix(owner);
                let text_state = self.heap.display_object(owner).cloned();
                let text_unrendered = self.object_is_text_field(owner)
                    && text_state
                        .as_ref()
                        .map(|d| !d.text_pixels_rendered.get())
                        .unwrap_or(true)
                    && !["background", "border"].iter().any(|name| {
                        self.heap
                            .lookup(owner, name)
                            .map(|v| v.as_bool())
                            .unwrap_or(false)
                    });
                if text_unrendered {
                    // Before the first text rasterization Flash has no text
                    // pixels to report; the field's script rectangle is not a
                    // substitute for pixelBounds.
                    let (x, y) = g.apply(0.0, 0.0);
                    return Ok(Some(self.new_rect_value(x, y, 0.0, 0.0)));
                }
                let (bx, by, bw, bh) = self.display_own_bounds(owner);
                let corners = [
                    (bx, by),
                    (bx + bw, by),
                    (bx, by + bh),
                    (bx + bw, by + bh),
                ];
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for (x, y) in corners {
                    let (tx, ty) = g.apply(x, y);
                    min_x = min_x.min(tx);
                    min_y = min_y.min(ty);
                    max_x = max_x.max(tx);
                    max_y = max_y.max(ty);
                }
                if !min_x.is_finite() {
                    min_x = 0.0;
                    min_y = 0.0;
                    max_x = 0.0;
                    max_y = 0.0;
                }
                // pixelBounds is a raster-pixel rectangle, unlike the
                // fractional script bounds returned by getBounds/getRect.
                // Keep the origin and far edge on pixel boundaries and
                // normalize negative zero for ActionScript's number formatter.
                let clean_zero = |v: f64| if v == 0.0 { 0.0 } else { v };
                min_x = clean_zero(min_x.trunc());
                min_y = clean_zero(min_y.trunc());
                max_x = clean_zero(max_x.ceil());
                max_y = clean_zero(max_y.ceil());
                Ok(Some(self.new_rect_value(
                    min_x,
                    min_y,
                    (max_x - min_x).max(0.0),
                    (max_y - min_y).max(0.0),
                )))
            }
            "colorTransform" | "concatenatedColorTransform" => {
                let ct = self.heap.display_object(owner)
                    .map(|d| d.color_xform)
                    .unwrap_or([1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0]);
                let proto = self.class_proto_obj("ColorTransform");
                let id = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    ..Default::default()
                });
                for (n, v) in [
                    ("redMultiplier", ct[0]),
                    ("greenMultiplier", ct[1]),
                    ("blueMultiplier", ct[2]),
                    ("alphaMultiplier", ct[3]),
                    ("redOffset", ct[4]),
                    ("greenOffset", ct[5]),
                    ("blueOffset", ct[6]),
                    ("alphaOffset", ct[7]),
                ] {
                    self.heap.set_prop(id, Rc::from(n), Value::Number(v));
                }
                Ok(Some(Value::Object(id)))
            }
            _ => Ok(None),
        }
    }

    fn transform_set_prop(
        &mut self,
        owner: ObjId,
        name: &str,
        value: &Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        match name {
            "perspectiveProjection" => {
                self.perspective_transform_set(owner, value);
                Ok(true)
            }
            "matrix" => {
                let Value::Object(mid) = value else {
                    // Assigning null switches the object to 3D mode and keeps
                    // the existing matrix untouched.
                    if let Some(o) = self.heap.get_mut(owner) {
                        if let Some(ds) = o.display.as_mut() {
                            ds.has_matrix3d = true;
                        }
                    }
                    return Ok(true);
                };
                let g = |n: &str, d: f64| -> f64 {
                    self.heap
                        .lookup(*mid, n)
                        .map(|v| v.as_number())
                        .unwrap_or(d)
                };
                let (a, b, c, d, tx, ty) = (
                    g("a", 1.0),
                    g("b", 0.0),
                    g("c", 0.0),
                    g("d", 1.0),
                    g("tx", 0.0),
                    g("ty", 0.0),
                );
                if let Some(o) = self.heap.get_mut(owner) {
                    if let Some(ds) = o.display.as_mut() {
                        ds.mat_a = a as f32;
                        ds.mat_b = b as f32;
                        ds.mat_c = c as f32;
                        ds.mat_d = d as f32;
                        ds.mat_tx = rf_twips_from_pixels(tx);
                        ds.mat_ty = rf_twips_from_pixels(ty);
                        ds.transform_cached = false;
                        ds.has_matrix3d = false;
                    }
                }
                Ok(true)
            }
            "colorTransform" => {
                if let Value::Object(cid) = value {
                    let g = |n: &str, d: f64| -> f64 {
                        self.heap
                            .lookup(*cid, n)
                            .map(|v| v.as_number())
                            .unwrap_or(d)
                    };
                    let ct = [
                        g("redMultiplier", 1.0),
                        g("greenMultiplier", 1.0),
                        g("blueMultiplier", 1.0),
                        g("alphaMultiplier", 1.0),
                        g("redOffset", 0.0),
                        g("greenOffset", 0.0),
                        g("blueOffset", 0.0),
                        g("alphaOffset", 0.0),
                    ];
                    if let Some(o) = self.heap.get_mut(owner) {
                        if let Some(ds) = o.display.as_mut() {
                            ds.color_xform = ct;
                        }
                    }
                    return Ok(true);
                }
                Ok(true)
            }
            "matrix3D" => {
                let m3 = match value {
                    Value::Object(mid) => {
                        self.heap.get(*mid).and_then(|o| o.matrix3d.clone())
                    }
                    _ => None,
                };
                if let Some(m) = m3 {
                    let raw = m.raw_data();
                    if let Some(o) = self.heap.get_mut(owner) {
                        if let Some(ds) = o.display.as_mut() {
                            ds.mat_a = raw[0] as f32;
                            ds.mat_b = raw[1] as f32;
                            ds.mat_c = raw[4] as f32;
                            ds.mat_d = raw[5] as f32;
                            ds.mat_tx = rf_twips_from_pixels(raw[12]);
                            ds.mat_ty = rf_twips_from_pixels(raw[13]);
                            ds.z = raw[14];
                            ds.transform_cached = false;
                            ds.has_matrix3d = true;
                        }
                    }
                } else {
                    // null: back to 2D with identity matrix and z = 0.
                    if let Some(o) = self.heap.get_mut(owner) {
                        if let Some(ds) = o.display.as_mut() {
                            ds.mat_a = 1.0;
                            ds.mat_b = 0.0;
                            ds.mat_c = 0.0;
                            ds.mat_d = 1.0;
                            ds.mat_tx = 0;
                            ds.mat_ty = 0;
                            ds.z = 0.0;
                            ds.transform_cached = false;
                            ds.has_matrix3d = false;
                        }
                    }
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    /// Whether `id` is visible, accounting for the default-prototype
    /// `visible` value and dynamic/own overrides.
    fn display_visible_of(&self, id: ObjId) -> bool {
        self.heap
            .lookup(id, "visible")
            .map(|v| v.as_bool())
            .unwrap_or(true)
    }

    /// Recursive shapeFlag hit test (`DisplayObject.hitTestPoint(x,y,true)`):
    /// tests the object's own fill geometry and, for containers, children;
    /// masks restrict their maskee.
    fn display_hit_test_shape(&self, id: ObjId, gx: f64, gy: f64) -> bool {
        self.display_hit_test_shape_depth(id, gx, gy, 0)
    }

    fn display_hit_test_shape_depth(&self, id: ObjId, gx: f64, gy: f64, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        let Some(state) = self.heap.display_object(id) else {
            return false;
        };
        if let Some(mask) = state.mask {
            // An invisible mask still clips hit testing; only the mask's
            // geometry participates here.
            if !self.display_hit_test_shape_depth(mask, gx, gy, depth + 1) {
                return false;
            }
        }
        if self.display_own_geom_hit(id, state, gx, gy) {
            return true;
        }
        for &child in &state.children {
            if self.display_hit_test_shape_depth(child, gx, gy, depth + 1) {
                return true;
            }
        }
        false
    }

    /// Tests only `id`'s own fill geometry in its local coordinate space.
    fn display_own_geom_hit_local(
        &self,
        id: ObjId,
        state: &DisplayObject,
        lx: f64,
        ly: f64,
    ) -> bool {
        let is_text_field = self
            .class_idx_for_instance(id)
            .map(|ci| {
                self.class_is_kind(ci, "TextField") || self.class_is_kind(ci, "StaticText")
            })
            .unwrap_or(false);
        if is_text_field && state.bounds_valid {
            let (x, y, width, height) = state.bounds;
            if lx >= x && ly >= y && lx < x + width && ly < y + height {
                return true;
            }
        }
        if let Some(bitmap) = self.heap.get(id).and_then(|o| o.bitmap.clone()) {
            if bitmap.width > 0
                && bitmap.height > 0
                && lx >= 0.0
                && ly >= 0.0
                && lx < bitmap.width as f64
                && ly < bitmap.height as f64
            {
                return true;
            }
        }
        if !state.shape_edges.is_empty() && gfx_hit_edges(&state.shape_edges, lx, ly) {
            return true;
        }
        if !state.gfx_edges.is_empty() && gfx_hit_edges(&state.gfx_edges, lx, ly) {
            return true;
        }
        false
    }

    /// Tests only `id`'s own fill geometry (no children, no mask check).
    fn display_own_geom_hit(
        &self,
        id: ObjId,
        state: &DisplayObject,
        gx: f64,
        gy: f64,
    ) -> bool {
        let Some(inv) = self.display_global_matrix(id).inverted() else {
            return false;
        };
        let (lx, ly) = inv.apply(gx, gy);
        self.display_own_geom_hit_local(id, state, lx, ly)
    }

    /// True if `id` is the mask of another display object.
    fn display_is_mask_object(&self, id: ObjId) -> bool {
        self.heap.ids().any(|other| {
            other != id
                && self.heap.display_object(other)
                    .map(|d| d.mask == Some(id))
                    .unwrap_or(false)
        })
    }

    /// Depth-first front-to-back list of shape-hit objects under a global
    /// point, used by `DisplayObjectContainer.getObjectsUnderPoint`.
    fn display_objects_under_point(&self, id: ObjId, gx: f64, gy: f64, out: &mut Vec<ObjId>) {
        let mut stack = vec![id];
        while let Some(cur) = stack.pop() {
            let Some(state) = self.heap.display_object(cur) else {
                continue;
            };
            if cur != id {
                let is_mask = self.display_is_mask_object(cur);
                let visible = self.display_visible_of(cur);
                // Ruffle: SKIP_MASK | SKIP_INVISIBLE | SKIP_CHILDREN.
                if is_mask {
                    // skip masks
                } else if !visible && !is_mask {
                    // skip invisible objects
                } else {
                    let mask_ok = match state.mask {
                        Some(mask) => self.display_hit_test_shape(mask, gx, gy),
                        None => true,
                    };
                    if mask_ok && self.display_own_geom_hit(cur, state, gx, gy) {
                        out.push(cur);
                    }
                }
            }
            // Push children back-to-front so the frontmost child is visited
            // next (render_list iteration is back-to-front).
            let children: Vec<ObjId> = state.children.clone();
            for &child in children.iter().rev() {
                stack.push(child);
            }
        }
    }

    fn object_is_interactive(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "InteractiveObject"))
            .unwrap_or(false)
    }

    fn object_is_text_field(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "TextField"))
            .unwrap_or(false)
    }

    fn display_mouse_enabled(&self, id: ObjId) -> bool {
        self.heap
            .lookup(id, "mouseEnabled")
            .map(|v| v.as_bool())
            .unwrap_or(true)
    }

    fn display_text_accepts_mouse_pick(&self, id: ObjId) -> bool {
        self.display_mouse_enabled(id)
            && (self
                .heap
                .lookup(id, "selectable")
                .map(|v| v.as_bool())
                .unwrap_or(true)
                || !self
                    .heap
                    .lookup(id, "was_static")
                    .map(|v| v.as_bool())
                    .unwrap_or(false))
    }

    fn display_mouse_children(&self, id: ObjId) -> bool {
        self.heap
            .lookup(id, "mouseChildren")
            .map(|v| v.as_bool())
            .unwrap_or(true)
    }

    fn display_is_root_target(&self, id: ObjId) -> bool {
        Some(id) == self.stage_obj
            || self.heap.display_object(id)
                .map(|d| d.root_self)
                .unwrap_or(false)
    }

    fn combine_mouse_pick(&self, parent: ObjId, pick: Avm2MousePick) -> Avm2MousePick {
        match pick {
            Avm2MousePick::Hit(target) => {
                // Document roots and Stage are event dispatchers, but are not
                // valid targets for mouse hit events.
                if self.display_is_root_target(target) {
                    return Avm2MousePick::Miss;
                }
                if self.display_mouse_children(parent) {
                    return Avm2MousePick::Hit(target);
                }
                if self.display_mouse_enabled(parent) && !self.display_is_root_target(parent) {
                    return Avm2MousePick::Hit(parent);
                }
                Avm2MousePick::PropagateToParent
            }
            Avm2MousePick::PropagateToParent => {
                if self.display_mouse_enabled(parent) && !self.display_is_root_target(parent) {
                    Avm2MousePick::Hit(parent)
                } else {
                    Avm2MousePick::PropagateToParent
                }
            }
            Avm2MousePick::Miss => Avm2MousePick::Miss,
        }
    }

    fn display_mouse_shape_hit(&self, id: ObjId, gx: f64, gy: f64, depth: u32) -> bool {
        if depth > 64 {
            return false;
        }
        let Some(state) = self.heap.display_object(id) else {
            return false;
        };
        if self.display_is_mask_object(id) || !self.display_visible_of(id) {
            return false;
        }
        if let Some(mask) = state.mask {
            if !self.display_hit_test_shape(mask, gx, gy) {
                return false;
            }
        }
        let children = state.children.clone();
        let mut active_clip_depth = 0;
        for &child in &children {
            let child_clip_depth = self.display_clip_depth_of(child);
            if child_clip_depth > 0 {
                if self.display_clip_shape_hit(child, gx, gy, depth + 1) {
                    active_clip_depth = 0;
                } else {
                    active_clip_depth = child_clip_depth;
                }
            } else if self.display_depth_of(child) >= active_clip_depth
                && self.display_mouse_shape_hit(child, gx, gy, depth + 1)
            {
                return true;
            }
        }
        self.display_own_geom_hit(id, state, gx, gy)
    }

    fn display_global_in_scroll_rect(
        &self,
        id: ObjId,
        state: &DisplayObject,
        gx: f64,
        gy: f64,
    ) -> bool {
        let Some((x, y, width, height)) = state.scroll_rect_active else {
            return true;
        };
        let Some(inv) = self.display_global_matrix(id).inverted() else {
            return false;
        };
        let (local_x, local_y) = inv.apply(gx, gy);
        local_x >= x
            && local_y >= y
            && local_x < x + width
            && local_y < y + height
    }

    fn object_is_simple_button(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "SimpleButton"))
            .unwrap_or(false)
    }

}
