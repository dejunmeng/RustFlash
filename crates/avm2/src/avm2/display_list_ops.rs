impl Avm2 {
    fn display_set_prop(
        &mut self,
        id: ObjId,
        name: &str,
        value: &Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        if !self.object_is_display(id) {
            return Ok(false);
        }
        if name == "soundTransform" {
            self.display_sound_transform_set(id, value);
            return Ok(true);
        }
        if matches!(name, "tabEnabled" | "tabIndex" | "tabChildren") {
            if Some(id) == self.stage_obj {
                if name == "tabChildren" {
                    if let Some(root) = self.root_obj {
                        if let Some(o) = self.heap.get_mut(root) {
                            if let Some(d) = o.display.as_mut() {
                                d.tab_children = value.as_bool();
                            }
                        }
                    }
                    return Ok(true);
                }
                return Err(self.stage_not_implemented("set", name, offset));
            }
            match name {
                "tabEnabled" => {
                    let enabled = value.as_bool();
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(d) = o.display.as_mut() {
                            d.tab_enabled = Some(enabled);
                        }
                    }
                    return Ok(true);
                }
                "tabIndex" => {
                    let idx = value.as_int32();
                    if idx < -1 {
                        let msg = format!(
                            "Error #2027: Parameter tabIndex must be a non-negative number; got {idx}."
                        );
                        let err = self.new_error_obj("RangeError", &msg, 2027);
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(d) = o.display.as_mut() {
                            d.tab_index = idx;
                        }
                    }
                    return Ok(true);
                }
                _ => {
                    let is_container = self
                        .class_idx_for_instance(id)
                        .map(|ci| self.class_is_kind(ci, "DisplayObjectContainer"))
                        .unwrap_or(false);
                    if !is_container {
                        let class = self.display_error_class_name(id);
                        let msg = format!(
                            "Error #1056: Cannot create property tabChildren on {class}."
                        );
                        let err = self.new_error_obj("ReferenceError", &msg, 1056);
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    let tab_children = value.as_bool();
                    if let Some(o) = self.heap.get_mut(id) {
                        if let Some(d) = o.display.as_mut() {
                            d.tab_children = tab_children;
                        }
                    }
                    return Ok(true);
                }
            }
        }
        if self.object_is_text_field(id) && matches!(name, "x" | "y" | "width" | "height") {
            self.text_field_apply_autosize_bounds(id);
        }
        if Some(id) == self.stage_obj {
            match name {
                "frameRate" => {
                    let n = value.as_number();
                    self.stage_frame_rate = if n.is_nan() {
                        f64::NAN
                    } else {
                        n.clamp(0.01, 1000.0)
                    };
                    return Ok(true);
                }
                "color" => {
                    self.stage_color = 0xFF00_0000 | (value.as_uint32() & 0x00FF_FFFF);
                    return Ok(true);
                }
                "stageFocusRect" => {
                    self.stage_stage_focus_rect = value.as_bool();
                    return Ok(true);
                }
                "displayState" => {
                    let mut next = self.value_to_string(value);
                    // Flash maps fullScreen to fullScreenInteractive (Ruffle
                    // Stage::set_display_state).
                    if next == "fullScreen" {
                        next = "fullScreenInteractive".to_string();
                    }
                    if next != self.stage_display_state {
                        self.stage_display_state = next.clone();
                        let full = next != "normal";
                        let interactive = next == "fullScreenInteractive";
                        self.dispatch_bare_event(
                            id,
                            "FullScreenEvent",
                            "fullScreen",
                            false,
                            false,
                            &[
                                ("fullScreen", Value::Bool(full)),
                                ("interactive", Value::Bool(interactive)),
                            ],
                        )?;
                    }
                    return Ok(true);
                }
                "colorCorrection" => {
                    if matches!(value, Value::Null | Value::Undefined) {
                        self.frames.push(FrameInfo {
                            abc_id: 0,
                            method: 0,
                            class: None,
                            builtin: Some("flash.display::Stage/set colorCorrection()"),
                        });
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #2007: Parameter colorCorrection must be non-null.",
                            2007,
                        );
                        self.frames.pop();
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                    self.stage_color_correction = self.value_to_string(value);
                    return Ok(true);
                }
                "scrollRect" => {
                    let is_rect = match value {
                        Value::Object(r) => self
                            .class_idx_for_instance(*r)
                            .map(|ci| self.class_is_kind(ci, "Rectangle"))
                            .unwrap_or(false),
                        Value::Null | Value::Undefined => true,
                        _ => false,
                    };
                    if is_rect {
                        return Err(self.stage_not_implemented("set", "scrollRect", offset));
                    }
                    let desc = self.value_to_string(value);
                    let err = self.new_error_obj(
                        "TypeError",
                        &format!(
                            "Error #1034: Type Coercion failed: cannot convert {desc} to flash.geom.Rectangle."
                        ),
                        1034,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                "accessibilityImplementation"
                | "accessibilityProperties"
                | "alpha"
                | "blendMode"
                | "cacheAsBitmap"
                | "contextMenu"
                | "filters"
                | "focusRect"
                | "height"
                | "mask"
                | "mouseEnabled"
                | "name"
                | "opaqueBackground"
                | "rotation"
                | "rotationX"
                | "rotationY"
                | "rotationZ"
                | "scale9Grid"
                | "scaleX"
                | "scaleY"
                | "scaleZ"
                | "tabEnabled"
                | "tabIndex"
                | "transform"
                | "visible"
                | "width"
                | "x"
                | "y"
                | "z" => {
                    return Err(self.stage_not_implemented("set", name, offset));
                }
                _ => {}
            }
        }
        match name {
            "transform" => {
                if let Value::Object(tid) = value {
                    if let Some(src) = self.heap.get(*tid).and_then(|o| o.transform_of) {
                        let src_disp = self.heap.display_object(src)
                            .cloned();
                        if let Some(sd) = src_disp {
                            if let Some(o) = self.heap.get_mut(id) {
                                if let Some(dd) = o.display.as_mut() {
                                    dd.mat_a = sd.mat_a;
                                    dd.mat_b = sd.mat_b;
                                    dd.mat_c = sd.mat_c;
                                    dd.mat_d = sd.mat_d;
                                    dd.mat_tx = sd.mat_tx;
                                    dd.mat_ty = sd.mat_ty;
                                    dd.scale_x = sd.scale_x;
                                    dd.scale_y = sd.scale_y;
                                    dd.rotation = sd.rotation;
                                    dd.skew = sd.skew;
                                    dd.z = sd.z;
                                    dd.has_matrix3d = sd.has_matrix3d;
                                    dd.color_xform = sd.color_xform;
                                    dd.transform_cached = false;
                                }
                            }
                        }
                    }
                }
                Ok(true)
            }
            "mouseEnabled" | "mouseChildren" => {
                self.heap
                    .set_prop(id, Rc::from(name), Value::Bool(value.as_bool()));
                Ok(true)
            }
            "doubleClickEnabled" if self.object_is_interactive(id) => {
                self.heap
                    .set_prop(id, Rc::from(name), Value::Bool(value.as_bool()));
                Ok(true)
            }
            "focus" if Some(id) == self.stage_obj => {
                let next = match value {
                    Value::Object(target) if self.object_is_interactive(*target) => Some(*target),
                    Value::Null | Value::Undefined => None,
                    _ => {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2065: The focus cannot be set for this target.",
                            2065,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                };
                if let Some(target) = next {
                    if self.object_is_text_field(target) {
                        self.text_field_apply_autosize_bounds(target);
                    }
                }
                self.set_focus(next)?;
                Ok(true)
            }
            "x" => {
                let bounds_offset = if self.object_is_text_field(id) {
                    self.heap.display_object(id)
                        .map(|d| {
                            if d.bounds_valid && d.instantiated_by_timeline {
                                f64::from(d.mat_a) * d.bounds.0 + f64::from(d.mat_c) * d.bounds.1
                            } else {
                                0.0
                            }
                        })
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                let x = rf_twips_from_pixels(value.as_number() - bounds_offset);
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.mat_tx = x;
                    }
                }
                Ok(true)
            }
            "y" => {
                let bounds_offset = if self.object_is_text_field(id) {
                    self.heap.display_object(id)
                        .map(|d| {
                            if d.bounds_valid && d.instantiated_by_timeline {
                                f64::from(d.mat_b) * d.bounds.0 + f64::from(d.mat_d) * d.bounds.1
                            } else {
                                0.0
                            }
                        })
                        .unwrap_or(0.0)
                } else {
                    0.0
                };
                let y = rf_twips_from_pixels(value.as_number() - bounds_offset);
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.mat_ty = y;
                    }
                }
                Ok(true)
            }
            "scaleX" => {
                self.display_set_scale_x(id, value.as_number());
                Ok(true)
            }
            "scaleY" => {
                self.display_set_scale_y(id, value.as_number());
                Ok(true)
            }
            "rotation" => {
                let n = value.as_number();
                let mut r = n % 360.0;
                if r < -180.0 {
                    r += 360.0;
                } else if r > 180.0 {
                    r -= 360.0;
                }
                self.display_ensure_scale_rotation(id);
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.rotation = r;
                        let rad = r.to_radians();
                        if !rad.is_nan() {
                            let skew = d.skew;
                            let scale_x = d.scale_x / 100.0;
                            let scale_y = d.scale_y / 100.0;
                            let (sin_x, cos_x) = rad.sin_cos();
                            let (sin_y, cos_y) = (rad + skew).sin_cos();
                            d.mat_a = (scale_x * cos_x) as f32;
                            d.mat_b = (scale_x * sin_x) as f32;
                            d.mat_c = (scale_y * -sin_y) as f32;
                            d.mat_d = (scale_y * cos_y) as f32;
                        }
                    }
                }
                Ok(true)
            }
            "z" => {
                let n = value.as_number();
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.z = n;
                        d.has_matrix3d = true;
                    }
                }
                Ok(true)
            }
            "name" => {
                let timeline_placed = self.heap.display_object(id)
                    .map(|d| d.instantiated_by_timeline)
                    .unwrap_or(false);
                if timeline_placed {
                    let err = self.new_error_obj(
                        "IllegalOperationError",
                        "Error #2078: The name property of a Timeline-placed object cannot be modified.",
                        2078,
                    );
                    return Err(Avm2Error::Threw { value: err, offset });
                }
                let name_val = match value {
                    Value::Null | Value::Undefined => None,
                    Value::String(s) => Some(Rc::clone(s)),
                    v => Some(Rc::from(self.value_to_string(v).as_str())),
                };
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.name = name_val;
                    }
                }
                Ok(true)
            }
            "blendMode" => {
                if matches!(value, Value::Null | Value::Undefined) {
                    let mut err = self.display_err_2007("blendMode");
                    if let Avm2Error::Threw { offset: error_offset, .. } = &mut err {
                        *error_offset = offset;
                    }
                    return Err(err);
                }
                let mode = self.value_to_string(value);
                const VALID: &[&str] = &[
                    "normal", "add", "alpha", "darken", "difference", "erase", "hardlight",
                    "invert", "layer", "lighten", "multiply", "overlay", "screen", "shader",
                    "subtract",
                ];
                if !VALID.contains(&mode.as_str()) {
                    return Err(self.display_err_message(
                        "ArgumentError",
                        "Error #2008: Parameter blendMode must be one of the accepted values.",
                        2008,
                        offset,
                    ));
                }
                self.heap.set_prop(id, Rc::from("blendMode"), Value::String(Rc::from(mode)));
                Ok(true)
            }
            "blendShader" => {
                let shader = match value {
                    Value::Object(sid) => *sid,
                    Value::Null | Value::Undefined => {
                        let mut err = self.display_err_2007("shader");
                        if let Avm2Error::Threw { offset: error_offset, .. } = &mut err {
                            *error_offset = offset;
                        }
                        return Err(err);
                    }
                    _ => {
                        let mut err = self.display_err_2007("shader");
                        if let Avm2Error::Threw { offset: error_offset, .. } = &mut err {
                            *error_offset = offset;
                        }
                        return Err(err);
                    }
                };
                let has_data = matches!(
                    self.heap.lookup(shader, "data"),
                    Some(Value::Object(_))
                );
                if !has_data {
                    let mut err = self.display_err_2007("data");
                    if let Avm2Error::Threw { offset: error_offset, .. } = &mut err {
                        *error_offset = offset;
                    }
                    return Err(err);
                }
                self.heap
                    .set_prop(id, Rc::from("blendShader"), Value::Object(shader));
                self.heap
                    .set_prop(id, Rc::from("blendMode"), Value::String(Rc::from("shader")));
                Ok(true)
            }
            "parent" | "root" | "stage" | "numChildren" | "children" => Ok(true),
            "mask" => {
                let v = match value {
                    Value::Null | Value::Undefined => None,
                    Value::Object(mid) if self.object_is_display(*mid) => Some(*mid),
                    _ => {
                        let err = self.new_error_obj(
                            "TypeError",
                            "Error #1034: Type Coercion failed: cannot convert value to flash.display.DisplayObject.",
                            1034,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    }
                };
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.mask = v;
                    }
                }
                Ok(true)
            }
            "metaData" => {
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.meta_data = Some(value.clone());
                    }
                }
                Ok(true)
            }
            "filters" => {
                let mut next: Vec<StoredFilter> = Vec::new();
                let is_empty = matches!(value, Value::Null | Value::Undefined);
                if !is_empty {
                    let arr = match value {
                        Value::Object(a) => Some(*a),
                        _ => None,
                    };
                    let Some(arr) = arr.filter(|a| self.heap.get(*a).map(|o| o.is_array).unwrap_or(false)) else {
                        let err = self.new_error_obj(
                            "ArgumentError",
                            "Error #2005: Parameter 0 is of the incorrect type. Should be type Filter.",
                            2005,
                        );
                        return Err(Avm2Error::Threw { value: err, offset });
                    };
                    let len = self.array_length_of(arr);
                    for i in 0..len {
                        let item = self.array_get(arr, i);
                        let ok = match item {
                            Value::Object(fid) => self.object_is_filter(fid),
                            _ => false,
                        };
                        if !ok {
                            let err = self.new_error_obj(
                                "ArgumentError",
                                "Error #2005: Parameter 0 is of the incorrect type. Should be type Filter.",
                                2005,
                            );
                            return Err(Avm2Error::Threw { value: err, offset });
                        }
                        // Quantize through the stored form (property reads via
                        // `obj.filters[i]` observe Fixed16/u8/f32-rounded
                        // values, matching Flash's render-filter round trip).
                        if let Value::Object(fid) = item {
                            match self.avm2_filter_to_stored(fid)? {
                                Some(f) => next.push(f),
                                None => {
                                    let err = self.new_error_obj(
                                        "ArgumentError",
                                        "Error #2005: Parameter 0 is of the incorrect type. Should be type Filter.",
                                        2005,
                                    );
                                    return Err(Avm2Error::Threw { value: err, offset });
                                }
                            }
                        }
                    }
                }
                let render = Self::stored_render_list(&next);
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.filters = next;
                        d.filters_assigned = true;
                    }
                }
                // Push to the display layer's SObject so the render path
                // (filter_engine) sees the new chain.
                self.pending_filter_updates.push((id, render));
                Ok(true)
            }
            "quality" if Some(id) == self.stage_obj => {
                let s = match value {
                    Value::Undefined | Value::Null => "high".to_string(),
                    v => self.value_to_string(v).to_lowercase(),
                };
                self.stage_quality = s;
                Ok(true)
            }
            "focusRect" => {
                let stored = match value {
                    Value::Bool(true) => Value::Bool(true),
                    Value::Null | Value::Undefined => Value::Null,
                    _ => Value::Bool(false),
                };
                self.heap.set_prop(id, Rc::from("focusRect"), stored);
                Ok(true)
            }
            "opaqueBackground" => {
                let stored = if matches!(value, Value::Null | Value::Undefined) {
                    None
                } else {
                    Some(value.clone())
                };
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.opaque_background = stored;
                    }
                }
                Ok(true)
            }
            "scrollRect" => {
                let v = match value {
                    Value::Null | Value::Undefined => None,
                    Value::Object(rid) => {
                        let x = self
                            .heap
                            .lookup(*rid, "x")
                            .map(|v| v.as_number())
                            .unwrap_or(0.0);
                        let y = self
                            .heap
                            .lookup(*rid, "y")
                            .map(|v| v.as_number())
                            .unwrap_or(0.0);
                        let w = self
                            .heap
                            .lookup(*rid, "width")
                            .map(|v| v.as_number())
                            .unwrap_or(0.0);
                        let h = self
                            .heap
                            .lookup(*rid, "height")
                            .map(|v| v.as_number())
                            .unwrap_or(0.0);
                        let x0 = x.round_ties_even();
                        let y0 = y.round_ties_even();
                        let x1 = (x + w).round_ties_even();
                        let y1 = (y + h).round_ties_even();
                        Some((x0, y0, (x1 - x0).max(0.0), (y1 - y0).max(0.0)))
                    }
                    _ => None,
                };
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.scroll_rect = v;
                    }
                }
                Ok(true)
            }
            "width" => {
                let is_text_field = self
                    .class_idx_for_instance(id)
                    .map(|ci| self.class_is_kind(ci, "TextField"))
                    .unwrap_or(false);
                if is_text_field {
                    let n = value.as_number();
                    if n.is_finite() && n >= 0.0 {
                        let (x, y, _, h) = self.display_text_field_bounds(id);
                        if let Some(state) =
                            self.heap.display_object_mut(id)
                        {
                            state.bounds = (x, y, n, h);
                            state.rect_bounds = state.bounds;
                            state.bounds_valid = true;
                            state.rect_bounds_valid = true;
                        }
                        self.heap.set_prop(id, Rc::from("width"), Value::Number(n));
                    }
                    self.text_field_update_auto_size_bounds(id);
                    return Ok(true);
                }
                let (_, _, bw, _) = self.display_own_bounds(id);
                let n = value.as_number();
                if bw != 0.0 && n >= 0.0 {
                    self.display_set_scale_x(id, n / bw);
                }
                Ok(true)
            }
            "height" => {
                let is_text_field = self
                    .class_idx_for_instance(id)
                    .map(|ci| self.class_is_kind(ci, "TextField"))
                    .unwrap_or(false);
                if is_text_field {
                    let n = value.as_number();
                    if n.is_finite() && n >= 0.0 {
                        let (x, y, w, _) = self.display_text_field_bounds(id);
                        if let Some(state) =
                            self.heap.display_object_mut(id)
                        {
                            state.bounds = (x, y, w, n);
                            state.rect_bounds = state.bounds;
                            state.bounds_valid = true;
                            state.rect_bounds_valid = true;
                        }
                        self.heap.set_prop(id, Rc::from("height"), Value::Number(n));
                    }
                    self.text_field_update_auto_size_bounds(id);
                    return Ok(true);
                }
                let (_, _, _, bh) = self.display_own_bounds(id);
                let n = value.as_number();
                if bh != 0.0 && n >= 0.0 {
                    self.display_set_scale_y(id, n / bh);
                }
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn init_shader_instance(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let data = match args.first() {
            None | Some(Value::Null) | Some(Value::Undefined) => Value::Null,
            Some(arg) => {
                if let Some(ci) = self.class_by_name.get("ShaderData").copied() {
                    let class_obj = self.classes[ci].class_obj;
                    let made =
                        self.construct_instance(abc, class_obj, vec![arg.clone()], offset)?;
                    if let Value::Object(sd_id) = &made {
                        // ShaderData now populates itself from the bytecode
                        // (pixelbender_runtime.rs); do not add `data`/
                        // `byteCode` dynamic keys here — they showed up in
                        // `for (k in shader.data)` (corpus
                        // pixelbender_dithering).
                        let _ = sd_id;
                    }
                    made
                } else {
                    Value::Null
                }
            }
        };
        self.heap.set_prop(id, Rc::from("data"), data);
        if self.heap.lookup(id, "precisionHint").is_none() {
            self.heap.set_prop(
                id,
                Rc::from("precisionHint"),
                Value::String(Rc::from("full")),
            );
        }
        Ok(())
    }

    fn display_mouse_coord(&self, id: ObjId, x_axis: bool) -> f64 {
        let Some(inv) = self.display_global_matrix(id).inverted() else {
            return 0.0;
        };
        let (x, y) = inv.apply(self.mouse_x, self.mouse_y);
        if x_axis { x } else { y }
    }

    fn stage_not_implemented(&mut self, action: &str, name: &str, offset: usize) -> Avm2Error {
        let frame: &'static str = match (action, name) {
            ("get", "textSnapshot") => "flash.display::Stage/get textSnapshot()",
            (_, "accessibilityImplementation") => "flash.display::Stage/set accessibilityImplementation()",
            (_, "accessibilityProperties") => "flash.display::Stage/set accessibilityProperties()",
            (_, "alpha") => "flash.display::Stage/set alpha()",
            (_, "blendMode") => "flash.display::Stage/set blendMode()",
            (_, "cacheAsBitmap") => "flash.display::Stage/set cacheAsBitmap()",
            (_, "contextMenu") => "flash.display::Stage/set contextMenu()",
            (_, "filters") => "flash.display::Stage/set filters()",
            (_, "focusRect") => "flash.display::Stage/set focusRect()",
            (_, "height") => "flash.display::Stage/set height()",
            (_, "mask") => "flash.display::Stage/set mask()",
            (_, "mouseEnabled") => "flash.display::Stage/set mouseEnabled()",
            (_, "name") => "flash.display::Stage/set name()",
            (_, "opaqueBackground") => "flash.display::Stage/set opaqueBackground()",
            (_, "rotation") => "flash.display::Stage/set rotation()",
            (_, "rotationX") => "flash.display::Stage/set rotationX()",
            (_, "rotationY") => "flash.display::Stage/set rotationY()",
            (_, "rotationZ") => "flash.display::Stage/set rotationZ()",
            (_, "scale9Grid") => "flash.display::Stage/set scale9Grid()",
            (_, "scaleX") => "flash.display::Stage/set scaleX()",
            (_, "scaleY") => "flash.display::Stage/set scaleY()",
            (_, "scaleZ") => "flash.display::Stage/set scaleZ()",
            (_, "scrollRect") => "flash.display::Stage/set scrollRect()",
            (_, "tabEnabled") => "flash.display::Stage/set tabEnabled()",
            (_, "tabIndex") => "flash.display::Stage/set tabIndex()",
            (_, "transform") => "flash.display::Stage/set transform()",
            (_, "visible") => "flash.display::Stage/set visible()",
            (_, "width") => "flash.display::Stage/set width()",
            (_, "x") => "flash.display::Stage/set x()",
            (_, "y") => "flash.display::Stage/set y()",
            (_, "z") => "flash.display::Stage/set z()",
            _ => "flash.display::Stage()",
        };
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
        let err = self.new_error_obj(
            "Error",
            "Error #2071: The Stage class does not implement this property or method.",
            2071,
        );
        self.frames.pop();
        self.frames.pop();
        Avm2Error::Threw { value: err, offset }
    }

    fn display_get_prop(
        &mut self,
        _abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        _offset: usize,
    ) -> Result<Option<Value>, Avm2Error> {
        if name == "soundTransform" {
            // Never null (corpus movieclip_soundtransform).
            return Ok(Some(self.display_sound_transform_get(id)));
        }
        if matches!(name, "rotation" | "scaleX" | "scaleY") {
            self.display_ensure_scale_rotation(id);
        }
        if self.object_is_text_field(id) && matches!(name, "x" | "y" | "width" | "height") {
            self.text_field_apply_autosize_bounds(id);
        }
        let state = match self.heap.display_object(id).cloned() {
            Some(d) => d,
            None => return Ok(None),
        };
        if matches!(name, "tabEnabled" | "tabIndex" | "tabChildren") {
            if Some(id) == self.stage_obj {
                return Ok(Some(match name {
                    "tabEnabled" => Value::Bool(false),
                    "tabIndex" => Value::Number(-1.0),
                    _ => Value::Bool(true),
                }));
            }
            match name {
                "tabEnabled" => {
                    let enabled = state
                        .tab_enabled
                        .unwrap_or_else(|| self.display_tab_enabled_default(id));
                    return Ok(Some(Value::Bool(enabled)));
                }
                "tabIndex" => return Ok(Some(Value::Number(state.tab_index as f64))),
                _ => {
                    let is_container = self
                        .class_idx_for_instance(id)
                        .map(|ci| self.class_is_kind(ci, "DisplayObjectContainer"))
                        .unwrap_or(false);
                    if is_container {
                        return Ok(Some(Value::Bool(state.tab_children)));
                    }
                    let class = self.display_error_class_name(id);
                    let msg = format!(
                        "Error #1069: Property tabChildren not found on {class} and there is no default value."
                    );
                    let err = self.new_error_obj("ReferenceError", &msg, 1069);
                    return Err(Avm2Error::Threw { value: err, offset: _offset });
                }
            }
        }
        if let Some(bitmap) = self.heap.get(id).and_then(|o| o.bitmap.clone()) {
            match name {
                "bitmapData" => {
                    return Ok(Some(match bitmap.bitmap_data {
                        Some(data) => Value::Object(data),
                        None => Value::Null,
                    }));
                }
                "pixelSnapping" => return Ok(Some(Value::String(bitmap.pixel_snapping))),
                "smoothing" => return Ok(Some(Value::Bool(bitmap.smoothing))),
                _ => {}
            }
        }
        if self.object_is_text_field(id)
            && matches!(
                name,
                "selectionBeginIndex" | "selectionEndIndex" | "caretIndex" | "selectedText"
            )
        {
            return Ok(Some(self.text_field_get_prop(id, name)));
        }
        if self.object_is_text_field(id)
            && matches!(
                name,
                "numLines"
                    | "textWidth"
                    | "textHeight"
                    | "maxScrollV"
                    | "bottomScrollV"
                    | "maxScrollH"
            )
        {
            if let Some(value) = self.text_field_get_property(id, name)? {
                return Ok(Some(value));
            }
        }
        if let Some(value) = self.text_field_simple_prop(id, name) {
            return Ok(Some(value));
        }
        if Some(id) == self.stage_obj {
            match name {
                "allowsFullScreen" => return Ok(Some(Value::Bool(true))),
                "allowsFullScreenInteractive" => return Ok(Some(Value::Bool(false))),
                "browserZoomFactor" => return Ok(Some(Value::Number(1.0))),
                "contentsScaleFactor" => {
                    return Ok(Some(Value::Number(self.stage_contents_scale_factor)))
                }
                "color" => {
                    let c = 0xFF00_0000 | (self.stage_color & 0x00FF_FFFF);
                    return Ok(Some(Value::Number(c as f64)));
                }
                "displayState" => {
                    return Ok(Some(Value::String(Rc::from(
                        self.stage_display_state.as_str(),
                    ))));
                }
                "frameRate" => return Ok(Some(Value::Number(self.stage_frame_rate))),
                "stageFocusRect" => {
                    return Ok(Some(Value::Bool(self.stage_stage_focus_rect)));
                }
                "colorCorrection" => {
                    return Ok(Some(Value::String(Rc::from(
                        self.stage_color_correction.as_str(),
                    ))));
                }
                "stage3Ds" => {
                    let vid = match self.stage_stage3ds {
                        Some(v) => v,
                        None => {
                            let elem = match self.class_by_name.get("Stage3D").copied() {
                                Some(ci) => VectorElem::Class {
                                    class_obj: self.classes[ci].class_obj,
                                    local: self.classes[ci].name.clone(),
                                    qualified: self.vector_class_display(ci),
                                },
                                None => VectorElem::Object,
                            };
                            let v = self.new_vector_value(elem, false, Vec::new());
                            match v {
                                Value::Object(id) => {
                                    self.stage_stage3ds = Some(id);
                                    id
                                }
                                _ => unreachable!(),
                            }
                        }
                    };
                    return Ok(Some(Value::Object(vid)));
                }
                "textSnapshot" => {
                    return Err(self.stage_not_implemented("get", "textSnapshot", _offset));
                }
                "width" | "height" => {
                    let (x0, y0, x1, y1) = self
                        .display_bounds_twips_local(id, true, 0)
                        .unwrap_or((0.0, 0.0, 0.0, 0.0));
                    let v = if name == "width" {
                        (x1 - x0) / 20.0
                    } else {
                        (y1 - y0) / 20.0
                    };
                    return Ok(Some(Value::Number(v.max(0.0))));
                }
                _ => {}
            }
        }
        let out = match name {
            "x" => {
                let bounds_offset = if self.object_is_text_field(id)
                    && state.bounds_valid
                    && state.instantiated_by_timeline
                {
                    f64::from(state.mat_a) * state.bounds.0 + f64::from(state.mat_c) * state.bounds.1
                } else {
                    0.0
                };
                Some(Value::Number(state.mat_tx as f64 / 20.0 + bounds_offset))
            }
            "y" => {
                let bounds_offset = if self.object_is_text_field(id)
                    && state.bounds_valid
                    && state.instantiated_by_timeline
                {
                    f64::from(state.mat_b) * state.bounds.0 + f64::from(state.mat_d) * state.bounds.1
                } else {
                    0.0
                };
                Some(Value::Number(state.mat_ty as f64 / 20.0 + bounds_offset))
            }
            "rotation" => {
                let rem = state.rotation % 360.0;
                let r = if rem <= 180.0 { rem } else { rem - 360.0 };
                Some(Value::Number(r))
            }
            "scaleX" => Some(Value::Number(state.scale_x / 100.0)),
            "scaleY" => Some(Value::Number(state.scale_y / 100.0)),
            "z" => Some(Value::Number(state.z)),
            "name" => Some(match state.name {
                Some(s) => Value::String(s),
                None => Value::Null,
            }),
            "blendShader" => Some(self.heap.lookup(id, "blendShader").unwrap_or(Value::Null)),
            "parent" => {
                // Ruffle `avm2_parent`: a non-container parent (e.g. a
                // SimpleButton's state child) reads back as null.
                let parent = match state.parent {
                    Some(p) => {
                        let is_container = self
                            .class_idx_for_instance(p)
                            .map(|ci| self.class_is_kind(ci, "DisplayObjectContainer"))
                            .unwrap_or(false);
                        if is_container {
                            Value::Object(p)
                        } else {
                            Value::Null
                        }
                    }
                    None => Value::Null,
                };
                Some(parent)
            }
            "root" => Some(match self.display_root_of(id) {
                Some(r) => Value::Object(r),
                None => Value::Null,
            }),
            "stage" => Some(match self.display_stage_of(id) {
                Some(s) => Value::Object(s),
                None => Value::Null,
            }),
            "mouseX" => Some(Value::Number(self.display_mouse_coord(id, true))),
            "mouseY" => Some(Value::Number(self.display_mouse_coord(id, false))),
            "scrollV" if self.object_is_text_field(id) => Some(Value::Number(
                self.heap
                    .lookup(id, "scrollV")
                    .map(|v| v.as_number())
                    .filter(|v| v.is_finite())
                    .unwrap_or(1.0),
            )),
            "mouseWheelEnabled" if self.object_is_text_field(id) => Some(Value::Bool(
                self.heap
                    .lookup(id, "mouseWheelEnabled")
                    .map(|v| v.as_bool())
                    .unwrap_or(true),
            )),
            "was_static" if self.object_is_text_field(id) => Some(Value::Bool(
                self.heap
                    .lookup(id, "was_static")
                    .map(|v| v.as_bool())
                    .unwrap_or(false),
            )),
            "maxChars" if self.object_is_text_field(id) => Some(Value::Number(
                self.heap
                    .lookup(id, "maxChars")
                    .map(|v| v.as_number())
                    .unwrap_or(0.0),
            )),
            "restrict" if self.object_is_text_field(id) => Some(
                match self.heap.lookup(id, "restrict") {
                    None | Some(Value::Null) | Some(Value::Undefined) => Value::Null,
                    Some(value) => value,
                },
            ),
            "selectable" if self.object_is_text_field(id) => Some(Value::Bool(
                self.heap
                    .lookup(id, "selectable")
                    .map(|v| v.as_bool())
                    .unwrap_or(true),
            )),
            "doubleClickEnabled" if self.object_is_interactive(id) => Some(Value::Bool(
                self.heap
                    .lookup(id, "doubleClickEnabled")
                    .map(|v| v.as_bool())
                    .unwrap_or(false),
            )),
            "mouseEnabled" if self.object_is_interactive(id) => {
                Some(Value::Bool(self.display_mouse_enabled(id)))
            }
            "mouseChildren"
                if self
                    .class_idx_for_instance(id)
                    .map(|ci| self.class_is_kind(ci, "DisplayObjectContainer"))
                    .unwrap_or(false) =>
            {
                Some(Value::Bool(self.display_mouse_children(id)))
            }
            "mask" => Some(match state.mask {
                Some(m) => Value::Object(m),
                None => Value::Null,
            }),
            "dropTarget"
                if self
                    .class_idx_for_instance(id)
                    .map(|ci| self.class_is_kind(ci, "Sprite"))
                    .unwrap_or(false) =>
            {
                Some(match state.drop_target {
                    Some(target) => Value::Object(target),
                    None => Value::Null,
                })
            }
            "metaData" => Some(state.meta_data.unwrap_or(Value::Null)),
            "quality" if Some(id) == self.stage_obj => {
                let q = self.stage_quality.to_uppercase();
                Some(Value::String(Rc::from(q.as_str())))
            }
            "focus" if Some(id) == self.stage_obj => Some(match self.focus_target {
                Some(target) => Value::Object(target),
                None => Value::Null,
            }),
            "opaqueBackground" => Some(state.opaque_background.unwrap_or(Value::Null)),
            "filters" => {
                // Each read returns a fresh Array of freshly reconstructed
                // filter objects (copy semantics: `filters === filters` is
                // false and mutating the returned array does not affect the
                // display object).
                let stored = state.filters.clone();
                let items: Vec<Value> = stored
                    .iter()
                    .filter_map(|f| self.stored_to_avm2_filter(f).map(Value::Object))
                    .collect();
                Some(self.new_array_with(items, None))
            }
            "focusRect" if self.object_is_interactive(id) => Some(
                self.heap
                    .lookup(id, "focusRect")
                    .unwrap_or(Value::Null),
            ),
            "scrollRect" => Some(match state.scroll_rect {
                Some((x, y, w, h)) => self.new_rect_value(x, y, w, h),
                None => Value::Null,
            }),
            "transform" => {
                let t = self.display_transform_obj(id);
                Some(Value::Object(t))
            }
            "graphics" => {
                let g = self.display_graphics_obj(id);
                Some(Value::Object(g))
            }
            "numChildren" => Some(Value::Number(
                (state.children.len() + state.pending_placements as usize) as f64,
            )),
            "children" => {
                let items = state
                    .children
                    .iter()
                    .map(|&c| Value::Object(c))
                    .collect::<Vec<_>>();
                Some(self.new_array_with(items, None))
            }
            "currentFrame" => {
                if let Some(info) = self.frame_info.get(&id).copied() {
                    // With scene data Flash reports the scene-relative
                    // frame; without scenes it is the absolute frame.
                    let (scenes, _, _) = self.timeline_scene_meta(id);
                    let cur0 = info.current_frame.saturating_sub(1);
                    let start = scenes
                        .iter()
                        .filter(|(f, _)| *f <= cur0)
                        .map(|(f, _)| *f)
                        .next_back()
                        .unwrap_or(0);
                    Some(Value::Number((cur0 - start + 1) as f64))
                } else if Some(id) == self.root_obj {
                    Some(Value::Number(1.0))
                } else if self
                    .class_idx_for_instance(id)
                    .map(|ci| self.class_is_kind(ci, "MovieClip"))
                    .unwrap_or(false)
                {
                    // ActionScript-constructed MovieClips with no timeline of
                    // their own report frame 0 until the timeline runs
                    // (`new MovieClip().currentFrame == 0` in Flash).
                    Some(Value::Number(0.0))
                } else {
                    None
                }
            }
            "totalFrames" | "framesLoaded" => {
                if let Some(info) = self.frame_info.get(&id).copied() {
                    Some(Value::Number(info.total_frames as f64))
                } else if Some(id) == self.root_obj {
                    Some(Value::Number(self.root_total_frames as f64))
                } else {
                    None
                }
            }
            "isPlaying" => {
                // Flash/Ruffle compatibility: MovieClip.isPlaying stays false
                // until ActionScript explicitly calls play() on the clip.
                let programmatically_played = self
                    .heap
                    .lookup(id, "__rf_programmatically_played")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                if let Some(info) = self.frame_info.get(&id).copied() {
                    Some(Value::Bool(programmatically_played && info.playing))
                } else if Some(id) == self.root_obj {
                    Some(Value::Bool(programmatically_played))
                } else if self
                    .class_idx_for_instance(id)
                    .map(|ci| self.class_is_kind(ci, "MovieClip"))
                    .unwrap_or(false)
                {
                    // A MovieClip created from ActionScript with no timeline
                    // is not playing until start() is called.
                    Some(Value::Bool(false))
                } else {
                    None
                }
            }
            "currentScene" => {
                let descs = self.scene_descriptors(id);
                let idx = self.current_scene_index(id);
                let (name, length, local) =
                    descs.into_iter().nth(idx).unwrap_or_default();
                let mut labels = Vec::with_capacity(local.len());
                for (f, n) in &local {
                    labels.push(self.make_frame_label_obj(n, *f));
                }
                Some(self.make_scene_obj(&name, labels, length))
            }
            "scenes" => {
                let descs = self.scene_descriptors(id);
                let mut items = Vec::with_capacity(descs.len());
                for (name, length, local) in descs {
                    let mut labels = Vec::with_capacity(local.len());
                    for (f, n) in &local {
                        labels.push(self.make_frame_label_obj(n, *f));
                    }
                    items.push(self.make_scene_obj(&name, labels, length));
                }
                Some(self.new_array_with(items, None))
            }
            "currentLabels" => {
                let descs = self.scene_descriptors(id);
                let idx = self.current_scene_index(id);
                let local = descs
                    .into_iter()
                    .nth(idx)
                    .map(|(_, _, l)| l)
                    .unwrap_or_default();
                let mut items = Vec::with_capacity(local.len());
                for (f, n) in &local {
                    items.push(self.make_frame_label_obj(n, *f));
                }
                Some(self.new_array_with(items, None))
            }
            "currentLabel" | "currentFrameLabel" => {
                // currentLabel is the label at or before the current frame;
                // currentFrameLabel is non-null only for a label naming the
                // frame the playhead is on.
                let (labels, total) = {
                    let (s, l, t) = self.timeline_scene_meta(id);
                    let _ = s;
                    (l, t)
                };
                let cur = self
                    .frame_info
                    .get(&id)
                    .map(|i| i.current_frame.saturating_sub(1))
                    .unwrap_or(0)
                    .clamp(0, total - 1);
                let exact = name == "currentFrameLabel";
                let found = labels
                    .iter()
                    .filter(|(f, _)| if exact { *f == cur } else { *f <= cur })
                    .max_by_key(|(f, _)| *f)
                    .map(|(_, n)| Value::String(Rc::from(n.as_str())));
                Some(found.unwrap_or(Value::Null))
            }
            "width" | "height" if self.object_is_text_field(id) => {
                let (bx, by, bw, bh) = self.display_own_bounds_mode(id, true);
                let matrix = self.display_local_matrix(id);
                let mut min_x = f64::INFINITY;
                let mut min_y = f64::INFINITY;
                let mut max_x = f64::NEG_INFINITY;
                let mut max_y = f64::NEG_INFINITY;
                for (px, py) in [
                    (bx, by),
                    (bx + bw, by),
                    (bx, by + bh),
                    (bx + bw, by + bh),
                ] {
                    let (tx, ty) = matrix.apply_vector(px, py);
                    min_x = min_x.min(tx);
                    min_y = min_y.min(ty);
                    max_x = max_x.max(tx);
                    max_y = max_y.max(ty);
                }
                let value = if name == "width" {
                    let x0 = (min_x * 20.0).round();
                    let x1 = (max_x * 20.0).round();
                    (x1 - x0) / 20.0
                } else {
                    let y0 = (min_y * 20.0).round();
                    let y1 = (max_y * 20.0).round();
                    (y1 - y0) / 20.0
                };
                Some(Value::Number(value.max(0.0)))
            }
            "width" => {
                let (_, _, w, _) = self.display_local_bounds_mode(id, true);
                Some(Value::Number(w))
            }
            "height" => {
                let (_, _, _, h) = self.display_local_bounds_mode(id, true);
                Some(Value::Number(h))
            }
            "stageWidth" if Some(id) == self.stage_obj => Some(Value::Number(self.stage_w)),
            "stageHeight" if Some(id) == self.stage_obj => Some(Value::Number(self.stage_h)),
            _ => None,
        };
        Ok(out)
    }

    fn display_err_2007(&mut self, param: &str) -> Avm2Error {
        let err = self.new_error_obj(
            "TypeError",
            &format!("Error #2007: Parameter {param} must be non-null."),
            2007,
        );
        Avm2Error::Threw { value: err, offset: 0 }
    }

    fn display_err_message(&mut self, kind: &str, msg: &str, code: u32, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(kind, msg, code as i32);
        Avm2Error::Threw { value: err, offset }
    }

    fn display_child_arg(
        &mut self,
        args: &[Value],
        idx: usize,
        param: &str,
        offset: usize,
    ) -> Result<ObjId, Avm2Error> {
        match args.get(idx) {
            None | Some(Value::Null) | Some(Value::Undefined) => {
                let mut e = self.display_err_2007(param);
                if let Avm2Error::Threw { offset: o, .. } = &mut e {
                    *o = offset;
                }
                Err(e)
            }
            Some(Value::Object(id)) if self.object_is_display(*id) => Ok(*id),
            Some(v) => {
                let desc = self.value_to_string(v);
                Err(self.display_err_message(
                    "TypeError",
                    &format!(
                        "Error #1034: Type Coercion failed: cannot convert {desc} to flash.display.DisplayObject."
                    ),
                    1034,
                    offset,
                ))
            }
        }
    }

    fn display_detach(&mut self, child: ObjId) {
        if self.focus_target == Some(child) {
            self.focus_target = None;
        }
        let Some(parent) = self.display_parent_of(child) else {
            return;
        };
        if let Some(d) = self.heap.display_object_mut(parent) {
            d.unlink_child(child);
        }
        if let Some(d) = self.heap.display_object_mut(child) {
            d.parent = None;
        }
    }

    /// Record that ActionScript removed `child` from `parent`'s display list.
    /// If it was a timeline-placed child, drop it from the parent's timeline
    /// depth tracking and mark its SObject id as script-removed so persistent
    /// timeline specs do not recreate it.
    fn note_script_removed_timeline_child(&mut self, parent: ObjId, child: ObjId) {
        if let Some(uid) = self.timeline_uid_of.remove(&child) {
            self.timeline_removed_uids.insert(uid);
        }
        if let Some(so) = self.timeline_so_of.remove(&child) {
            self.timeline_objs.remove(&so);
        }
        self.timeline_char_of.remove(&child);
        if let Some(map) = self.timeline_depth_lists.get_mut(&parent) {
            map.retain(|_, v| *v != child);
        }
        if let Some(kids) = self.timeline_children_of.get_mut(&parent) {
            kids.retain(|c| *c != child);
        }
    }

    fn display_remove_child_dispatch(
        &mut self,
        abc: &abc::AbcFile,
        child: ObjId,
        offset: usize,
        guarded: bool,
    ) -> Result<(), Avm2Error> {
        if self.display_parent_of(child).is_none() {
            return Ok(());
        }
        if guarded {
            let being = self.heap.display_object(child)
                .map(|d| d.being_removed)
                .unwrap_or(false);
            if being {
                let err = self.new_error_obj(
                    "Error",
                    "Error #2094: Event dispatch recursion overflow.",
                    2094,
                );
                return Err(Avm2Error::Threw { value: err, offset });
            }
            if let Some(d) = self.heap.display_object_mut(child) {
                d.being_removed = true;
            }
        }
        let r = (|| -> Result<(), Avm2Error> {
            self.dispatch_bare_event_class(abc, child, "Event", "removed", true, false, &[])?;
            if self.is_on_stage(child) {
                self.dispatch_removed_from_stage_rec(abc, child)?;
            }
            // A listener may have reparented the child; detach it from
            // whichever container currently owns it.
            if let Some(owner) = self.display_parent_of(child) {
                let is_root_self = self.heap.display_object(child)
                    .map(|d| d.root_self)
                    .unwrap_or(false);
                self.display_detach(child);
                self.note_script_removed_timeline_child(owner, child);
                if Some(owner) == self.stage_obj && is_root_self {
                    self.root_on_stage.insert(child, false);
                }
            }
            Ok(())
        })();
        if guarded {
            if let Some(d) = self.heap.display_object_mut(child) {
                d.being_removed = false;
            }
        }
        r
    }

    fn display_remove_child_with_events(
        &mut self,
        abc: &abc::AbcFile,
        child: ObjId,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        self.display_remove_child_dispatch(abc, child, offset, true)
    }

    fn display_insert_child(
        &mut self,
        abc: &abc::AbcFile,
        parent: ObjId,
        child: ObjId,
        target_index: usize,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if parent == child {
            return Err(self.display_err_message(
                "ArgumentError",
                "Error #2024: An object cannot be added as a child of itself.",
                2024,
                offset,
            ));
        }
        // Reject adding an ancestor as a child of its descendant.
        let mut cur = Some(parent);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(p) = cur else { break };
            if p == child {
                return Err(self.display_err_message(
                    "ArgumentError",
                    "Error #2150: An object cannot be added as a child to one of it's children (or children's children, etc.).",
                    2150,
                    offset,
                ));
            }
            cur = self.display_parent_of(p);
        }
        if Some(child) == self.stage_obj {
            return Err(self.display_err_message(
                "ArgumentError",
                "Error #3783: A Stage object cannot be added as the child of another object.",
                3783,
                offset,
            ));
        }
        let loader_root_reattach =
            Some(parent) == self.stage_obj && self.loader_content_parent_of(child).is_some();
        let old_parent = self.display_parent_of(child);
        let cur_len = self.heap.display_object(parent)
            .map(|d| d.children.len())
            .unwrap_or(0);
        if target_index > cur_len {
            return Err(self.display_err_message(
                "RangeError",
                "Error #2006: The supplied index is out of bounds.",
                2006,
                offset,
            ));
        }
        if Some(parent) == self.stage_obj {
            let is_root_self = self.heap.display_object(child)
                .map(|d| d.root_self)
                .unwrap_or(false);
            if is_root_self {
                self.root_on_stage.insert(child, true);
            }
        }
        let parent_changed = match old_parent {
            Some(old) if old != parent => {
                // Reparenting via addChild removes the child from its old
                // parent with normal removed events, but unlike removeChild
                // it bypasses the re-entrant removal guard (Ruffle
                // insert_at_index calls old_parent.remove_child directly).
                self.display_remove_child_dispatch(abc, child, offset, false)?;
                true
            }
            Some(old) => {
                if let Some(d) = self.heap.display_object_mut(old) {
                    d.unlink_child(child);
                }
                false
            }
            None => true,
        };
        let mut child_was_on_stage = self.is_on_stage(child);
        if loader_root_reattach {
            // Loader content has its own root clip. Moving that root directly
            // onto the Stage is a new root attachment for event purposes even
            // though the Loader itself was already on the Stage.
            child_was_on_stage = false;
        }
        let idx = {
            let len = self.heap.display_object(parent)
                .map(|d| d.children.len())
                .unwrap_or(0);
            target_index.min(len)
        };
        if let Some(o) = self.heap.get_mut(parent) {
            if let Some(d) = o.display.as_mut() {
                d.children.insert(idx, child);
            }
        }
        let is_timeline_child = self.timeline_so_of.contains_key(&child);
        if let Some(o) = self.heap.get_mut(child) {
            if let Some(d) = o.display.as_mut() {
                d.parent = Some(parent);
                if is_timeline_child {
                    d.script_owned = true;
                }
            }
        }
        if parent_changed {
            self.dispatch_added_display(abc, parent, child, child_was_on_stage)?;
        }
        if loader_root_reattach {
            self.pending_reattach_frames.push(child);
        }
        Ok(())
    }

    fn call_display_op(
        &mut self,
        abc: &abc::AbcFile,
        op: DisplayOp,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(op.trace_frame()),
        });
        let r = self.call_display_op_inner(abc, op, receiver, args, offset);
        self.frames.pop();
        r
    }

    fn call_display_op_inner(
        &mut self,
        abc: &abc::AbcFile,
        op: DisplayOp,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = receiver else {
            return Ok(Value::Undefined);
        };
        let id = *id;
        if !self.object_is_display(id) {
            return Ok(Value::Undefined);
        }
        match op {
            DisplayOp::LocalToGlobal | DisplayOp::GlobalToLocal => {
                let p = args.first().cloned().unwrap_or(Value::Undefined);
                let Some((px, py)) = self.point_xy(&p) else {
                    return Err(Avm2Error::NotAnObject { offset });
                };
                let g = if Some(id) == self.stage_obj {
                    // Stage's own transform does not translate Stage-local
                    // coordinates into global coordinates.
                    DispMat::IDENTITY
                } else {
                    self.display_global_matrix(id)
                };
                let (ox, oy) = if op == DisplayOp::LocalToGlobal {
                    g.apply(px, py)
                } else {
                    match g.inverted() {
                        Some(inv) => inv.apply(px, py),
                        None => (px, py),
                    }
                };
                Ok(self.new_point_value(ox, oy))
            }
            DisplayOp::GetBounds => {
                if self.object_is_text_field(id) {
                    self.text_field_apply_autosize_bounds(id);
                }
                let target = args
                    .first()
                    .and_then(|v| match v {
                        Value::Object(t) if self.object_is_display(*t) => Some(*t),
                        _ => None,
                    });
                let (x, y, w, h) = self.display_bounds_in(id, target);
                Ok(self.new_rect_value(x, y, w, h))
            }
            DisplayOp::GetRect => {
                if self.object_is_text_field(id) {
                    self.text_field_apply_autosize_bounds(id);
                }
                let target = args
                    .first()
                    .and_then(|v| match v {
                        Value::Object(t) if self.object_is_display(*t) => Some(*t),
                        _ => None,
                    });
                let (x, y, w, h) = self.display_bounds_in_mode(id, target, false);
                Ok(self.new_rect_value(x, y, w, h))
            }
            DisplayOp::HitTestObject => {
                let Some(other) = args.first().and_then(|v| match v {
                    Value::Object(t) if self.object_is_display(*t) => Some(*t),
                    _ => None,
                }) else {
                    return Ok(Value::Bool(false));
                };
                if self.object_is_text_field(id) {
                    self.text_field_apply_autosize_bounds(id);
                }
                if self.object_is_text_field(other) {
                    self.text_field_apply_autosize_bounds(other);
                }
                let scroll_bounds = |object| {
                    self.heap.display_object(object)
                        .and_then(|d| d.scroll_rect_active)
                        .map(|(_, _, w, h)| (0.0, 0.0, w, h))
                };
                let a = if scroll_bounds(id).is_some() {
                    self.display_global_matrix_ex(id, false)
                } else {
                    self.display_global_matrix(id)
                };
                let b = if scroll_bounds(other).is_some() {
                    self.display_global_matrix_ex(other, false)
                } else {
                    self.display_global_matrix(other)
                };
                let (ax, ay, aw, ah) = scroll_bounds(id).unwrap_or_else(|| self.display_own_bounds(id));
                let (bx, by, bw, bh) = scroll_bounds(other).unwrap_or_else(|| self.display_own_bounds(other));
                if aw <= 0.0 || ah <= 0.0 || bw <= 0.0 || bh <= 0.0 {
                    return Ok(Value::Bool(false));
                }
                let mut min_ax = f64::INFINITY;
                let mut min_ay = f64::INFINITY;
                let mut max_ax = f64::NEG_INFINITY;
                let mut max_ay = f64::NEG_INFINITY;
                for (x, y) in [(ax, ay), (ax + aw, ay), (ax, ay + ah), (ax + aw, ay + ah)] {
                    let (tx, ty) = a.apply(x, y);
                    min_ax = min_ax.min(tx);
                    min_ay = min_ay.min(ty);
                    max_ax = max_ax.max(tx);
                    max_ay = max_ay.max(ty);
                }
                let mut min_bx = f64::INFINITY;
                let mut min_by = f64::INFINITY;
                let mut max_bx = f64::NEG_INFINITY;
                let mut max_by = f64::NEG_INFINITY;
                for (x, y) in [(bx, by), (bx + bw, by), (bx, by + bh), (bx + bw, by + bh)] {
                    let (tx, ty) = b.apply(x, y);
                    min_bx = min_bx.min(tx);
                    min_by = min_by.min(ty);
                    max_bx = max_bx.max(tx);
                    max_by = max_by.max(ty);
                }
                let hit = min_ax <= max_bx
                    && max_ax >= min_bx
                    && min_ay <= max_by
                    && max_ay >= min_by;
                Ok(Value::Bool(hit))
            }
            DisplayOp::HitTestPoint => {
                if self.object_is_text_field(id) {
                    self.text_field_apply_autosize_bounds(id);
                }
                let x = args.first().map(|v| v.as_number()).unwrap_or(f64::NAN);
                let y = args.get(1).map(|v| v.as_number()).unwrap_or(f64::NAN);
                let shape_flag = args.get(2).map(|v| v.as_bool()).unwrap_or(false);
                // Flash treats coordinates as root-relative when the hit
                // object's root is the player root (matches Ruffle's
                // hit_test_point `is_player_root` rule).
                let (gx, gy) = if self.display_root_of(id).is_some()
                    && self.display_root_of(id) == self.root_obj
                {
                    let rm = self.display_global_matrix(self.root_obj.unwrap());
                    rm.apply(x, y)
                } else {
                    (x, y)
                };
                if shape_flag {
                    let in_scroll_rect = self.heap.display_object(id)
                        .map(|state| self.display_global_in_scroll_rect(id, state, gx, gy))
                        .unwrap_or(true);
                    let hit = self.is_on_stage(id)
                        && in_scroll_rect
                        && self.display_hit_test_shape(id, gx, gy);
                    return Ok(Value::Bool(hit));
                }
                // Bounding-box hit test uses the object's stage-space AABB,
                // matching Ruffle's `hit_test_bounds`/`world_bounds`.
                let (bx, by, bw, bh) = self.display_world_bounds_mode(id, true);
                let hit = bw > 0.0
                    && bh > 0.0
                    && gx >= bx
                    && gx <= bx + bw
                    && gy >= by
                    && gy <= by + bh;
                Ok(Value::Bool(hit))
            }
            DisplayOp::GetObjectsUnderPoint => {
                let p = args.first().cloned().unwrap_or(Value::Undefined);
                let Some((px, py)) = self.point_xy(&p) else {
                    return Err(Avm2Error::NotAnObject { offset });
                };
                // Point is in stage coordinates for non-player roots; the root
                // film uses local coordinates in Flash as with hitTestPoint.
                let (gx, gy) = if self.display_root_of(id).is_some()
                    && self.display_root_of(id) == self.root_obj
                {
                    let rm = self.display_global_matrix(self.root_obj.unwrap());
                    rm.apply(px, py)
                } else {
                    (px, py)
                };
                let mut hits = Vec::new();
                self.display_objects_under_point(id, gx, gy, &mut hits);
                let values = hits.into_iter().map(Value::Object).collect();
                Ok(self.new_array_with(values, None))
            }
            DisplayOp::AddChild | DisplayOp::AddChildAt => {
                let child = self.display_child_arg(args, 0, "child", offset)?;
                let target_index = if op == DisplayOp::AddChild {
                    self.heap.display_object(id)
                        .map(|d| d.children.len())
                        .unwrap_or(0)
                } else {
                    match args.get(1) {
                        Some(v) => v.as_uint32() as usize,
                        None => 0,
                    }
                };
                self.display_insert_child(abc, id, child, target_index, offset)?;
                Ok(Value::Object(child))
            }
            DisplayOp::RemoveChild => {
                let child = self.display_child_arg(args, 0, "child", offset)?;
                let is_child = self.heap.display_object(id)
                    .map(|d| d.children.contains(&child))
                    .unwrap_or(false);
                if !is_child {
                    return Err(self.display_err_message(
                        "ArgumentError",
                        "Error #2025: The supplied DisplayObject must be a child of the caller.",
                        2025,
                        offset,
                    ));
                }
                self.display_remove_child_with_events(abc, child, offset)?;
                Ok(Value::Object(child))
            }
            DisplayOp::RemoveChildAt => {
                let index = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let children = self.heap.display_object(id)
                    .map(|d| d.children.clone())
                    .unwrap_or_default();
                if index < 0 || index as usize >= children.len() {
                    return Err(self.display_err_message(
                        "RangeError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                        offset,
                    ));
                }
                let child = children[index as usize];
                self.display_remove_child_with_events(abc, child, offset)?;
                Ok(Value::Object(child))
            }
            DisplayOp::RemoveChildren => {
                let from = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let to = args.get(1).map(|v| v.as_int32()).unwrap_or(i32::MAX);
                let children = self.heap.display_object(id)
                    .map(|d| d.children.clone())
                    .unwrap_or_default();
                let len = children.len() as i32;
                if (from >= len || from < 0) && to != i32::MAX {
                    return Err(self.display_err_message(
                        "RangeError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                        offset,
                    ));
                }
                if (to >= len || to < 0) && to != i32::MAX {
                    return Err(self.display_err_message(
                        "RangeError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                        offset,
                    ));
                }
                if from > to {
                    return Err(self.display_err_message(
                        "RangeError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                        offset,
                    ));
                }
                // `endIndex` is inclusive; `i32::MAX` means "to the end".
                let end_excl = if to == i32::MAX {
                    len as usize
                } else {
                    ((to as usize).saturating_add(1)).min(len as usize)
                };
                let start = (from.max(0) as usize).min(len as usize);
                let to_remove: Vec<ObjId> = children
                    .iter()
                    .copied()
                    .skip(start)
                    .take(end_excl.saturating_sub(start))
                    .collect();
                for child in to_remove {
                    self.display_remove_child_with_events(abc, child, offset)?;
                }
                Ok(Value::Undefined)
            }
            DisplayOp::GetChildAt => {
                let index = args.first().map(|v| v.as_int32()).unwrap_or(0);
                let (children, pending) = self.heap.display_object(id)
                    .map(|d| (d.children.clone(), d.pending_placements))
                    .unwrap_or_default();
                if index < 0 || index as usize >= children.len() {
                    // Flash places timeline children on the render list before
                    // their AVM2 side exists: such not-yet-constructed
                    // children read back as `null`.
                    if index >= 0 && (index as usize) < children.len() + pending as usize {
                        return Ok(Value::Null);
                    }
                    return Err(self.display_err_message(
                        "RangeError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                        offset,
                    ));
                }
                let child = children[index as usize];
                if self
                    .heap
                    .display_object(child)
                    .map(|d| !d.avm2_constructed)
                    .unwrap_or(false)
                {
                    return Ok(Value::Null);
                }
                Ok(Value::Object(child))
            }
            DisplayOp::GetChildByName => {
                let name = args.first().map(|v| self.value_to_string(v)).unwrap_or_default();
                let found = self.heap.display_object(id)
                    .and_then(|d| {
                        d.children.iter().copied().find(|c| {
                            self.heap.display_object(*c)
                                .and_then(|cd| cd.name.as_deref())
                                .map(|n| n == name)
                                .unwrap_or(false)
                        })
                    });
                Ok(match found {
                    Some(c) => Value::Object(c),
                    None => Value::Null,
                })
            }
            DisplayOp::GetChildIndex => {
                let child = self.display_child_arg(args, 0, "child", offset)?;
                let idx = self.heap.display_object(id)
                    .and_then(|d| d.children.iter().position(|c| *c == child));
                match idx {
                    Some(i) => Ok(Value::Number(i as f64)),
                    None => Err(self.display_err_message(
                        "ArgumentError",
                        "Error #2025: The supplied DisplayObject must be a child of the caller.",
                        2025,
                        offset,
                    )),
                }
            }
            DisplayOp::SetChildIndex => {
                let child = self.display_child_arg(args, 0, "child", offset)?;
                let target_index = args.get(1).map(|v| v.as_uint32() as usize).unwrap_or(0);
                let is_child = self.heap.display_object(id)
                    .map(|d| d.children.contains(&child))
                    .unwrap_or(false);
                if !is_child {
                    return Err(self.display_err_message(
                        "ArgumentError",
                        "Error #2025: The supplied DisplayObject must be a child of the caller.",
                        2025,
                        offset,
                    ));
                }
                let old_idx = self.heap.display_object(id)
                    .and_then(|d| d.children.iter().position(|c| *c == child))
                    .unwrap_or(0);
                let len = self.heap.display_object(id)
                    .map(|d| d.children.len())
                    .unwrap_or(0);
                if target_index > len {
                    return Err(self.display_err_message(
                        "RangeError",
                        "Error #2006: The supplied index is out of bounds.",
                        2006,
                        offset,
                    ));
                }
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.children.remove(old_idx);
                        let ins = target_index.min(d.children.len());
                        d.children.insert(ins, child);
                    }
                }
                Ok(Value::Undefined)
            }
            DisplayOp::SwapChildren | DisplayOp::SwapChildrenAt => {
                let (i0, i1) = if op == DisplayOp::SwapChildren {
                    let a = self.display_child_arg(args, 0, "child1", offset)?;
                    let b = self.display_child_arg(args, 1, "child2", offset)?;
                    let children = self.heap.display_object(id)
                        .map(|d| d.children.clone())
                        .unwrap_or_default();
                    let i0 = children.iter().position(|c| *c == a);
                    let i1 = children.iter().position(|c| *c == b);
                    match (i0, i1) {
                        (Some(x), Some(y)) => (x, y),
                        _ => {
                            return Err(self.display_err_message(
                                "ArgumentError",
                                "Error #2025: The supplied DisplayObject must be a child of the caller.",
                                2025,
                                offset,
                            ))
                        }
                    }
                } else {
                    let a = args.first().map(|v| v.as_int32()).unwrap_or(0);
                    let b = args.get(1).map(|v| v.as_int32()).unwrap_or(0);
                    let len = self.heap.display_object(id)
                        .map(|d| d.children.len() as i32)
                        .unwrap_or(0);
                    if a < 0 || a >= len || b < 0 || b >= len {
                        return Err(self.display_err_message(
                            "RangeError",
                            "Error #2006: The supplied index is out of bounds.",
                            2006,
                            offset,
                        ));
                    }
                    (a as usize, b as usize)
                };
                if let Some(o) = self.heap.get_mut(id) {
                    if let Some(d) = o.display.as_mut() {
                        d.children.swap(i0, i1);
                    }
                }
                Ok(Value::Undefined)
            }
            DisplayOp::Contains => {
                let Some(child) = args.first().and_then(|v| match v {
                    Value::Object(c) if self.object_is_display(*c) => Some(*c),
                    _ => None,
                }) else {
                    return Ok(Value::Bool(false));
                };
                let mut cur = Some(child);
                for _ in 0..MAX_PROTO_DEPTH {
                    let Some(c) = cur else { break };
                    if c == id {
                        return Ok(Value::Bool(true));
                    }
                    cur = self.display_parent_of(c);
                }
                Ok(Value::Bool(false))
            }
            DisplayOp::Stop => {
                self.set_timeline_playing(id, false);
                self.timeline_cmds.push(TimelineCmd::SetPlaying(id, false));
                Ok(Value::Undefined)
            }
            DisplayOp::Play => {
                let key: Rc<str> = Rc::from("__rf_programmatically_played");
                self.heap
                    .set_prop(id, Rc::clone(&key), Value::Bool(true));
                if let Some(obj) = self.heap.get_mut(id) {
                    if !obj.non_enumerable.iter().any(|k| **k == *key) {
                        obj.non_enumerable.push(key);
                    }
                }
                self.set_timeline_playing(id, true);
                self.timeline_cmds.push(TimelineCmd::SetPlaying(id, true));
                Ok(Value::Undefined)
            }
            DisplayOp::StopAllMovieClips => {
                self.timeline_cmds.push(TimelineCmd::StopAll(id));
                // Stop the VM-side playheads now: the Player flushes
                // StopAll after `advance_all`, so without this the
                // descendants would already have advanced a frame.
                // Also push a per-clip SetPlaying stop: the StopAll walk
                // resolves display threads through `SObject::thread`,
                // which the root clip never gets (only `owner_thread`),
                // so the root playhead needs the SetPlaying root branch
                // (same channel `MovieClip.stop()` uses).
                let mut stack: Vec<ObjId> = vec![id];
                while let Some(obj) = stack.pop() {
                    self.set_timeline_playing(obj, false);
                    self.timeline_cmds.push(TimelineCmd::SetPlaying(obj, false));
                    if let Some(d) = self.heap.display_object(obj) {
                        stack.extend(d.children.iter().copied());
                    }
                }
                Ok(Value::Undefined)
            }
            DisplayOp::StartDrag => {
                let lock_center = args.first().map(|v| v.as_bool()).unwrap_or(false);
                let constraint = args.get(1).and_then(|value| {
                    let Value::Object(rect) = value else { return None };
                    let number = |name: &str| {
                        self.heap.lookup(*rect, name).map(|v| v.as_number()).unwrap_or(0.0)
                    };
                    let x = number("x");
                    let y = number("y");
                    let width = number("width");
                    let height = number("height");
                    let (x0, x1) = if width < 0.0 { (x + width, x) } else { (x, x + width) };
                    let (y0, y1) = if height < 0.0 { (y + height, y) } else { (y, y + height) };
                    Some((x0, y0, x1 - x0, y1 - y0))
                });
                self.start_drag(id, lock_center, constraint);
                Ok(Value::Undefined)
            }
            DisplayOp::StopDrag => {
                self.stop_drag();
                Ok(Value::Undefined)
            }
            DisplayOp::StageInvalidate => {
                if Some(id) == self.stage_obj {
                    self.stage_invalidated = true;
                }
                Ok(Value::Undefined)
            }
            DisplayOp::LoaderUnload => {
                let info = self
                    .loader_info_by_loader
                    .get(&id)
                    .copied()
                    .or_else(|| match self.heap.lookup(id, "contentLoaderInfo") {
                        Some(Value::Object(li)) => Some(li),
                        _ => None,
                    });
                if let Some(info) = info {
                    self.loader_unload(abc, id, info, offset)?;
                }
                Ok(Value::Undefined)
            }
            DisplayOp::LoaderLoad => {
                let url = match args.first() {
                    Some(Value::String(s)) => s.to_string(),
                    Some(Value::Object(req_id)) => self
                        .heap
                        .lookup(*req_id, "url")
                        .map(|v| self.value_to_string(&v))
                        .unwrap_or_default(),
                    _ => String::new(),
                };
                let info = self
                    .loader_info_by_loader
                    .get(&id)
                    .copied()
                    .or_else(|| match self.heap.lookup(id, "contentLoaderInfo") {
                        Some(Value::Object(li)) => Some(li),
                        _ => None,
                    });
                let Some(info) = info else {
                    return Ok(Value::Undefined);
                };
                let domain = self.loader_request_domain(args);
                self.loader_unload(abc, id, info, offset)?;
                self.reset_loader_info_for_load(info);
                self.heap.set_prop(info, Rc::from("applicationDomain"), Value::Object(domain));
                let defer_completion = self.is_on_stage(id);
                self.pending_loaders.push(LoaderRequest {
                    loader: id,
                    info,
                    domain,
                    loader_url: self.current_movie_url.clone(),
                    url,
                    from_bytes: false,
                    bytes: None,
                    init_event: false,
                    bytes_total: 0,
                    started: false,
                    defer_completion,
                    content: None,
                });
                Ok(Value::Undefined)
            }
            DisplayOp::LoaderLoadBytes => {
                let bytes = match args.first() {
                    Some(Value::Object(ba_id)) => self
                        .heap
                        .get(*ba_id)
                        .and_then(|o| o.bytearray.as_ref())
                        .map(|ba| ba.bytes.clone())
                        .unwrap_or_default(),
                    _ => Vec::new(),
                };
                let info = self
                    .loader_info_by_loader
                    .get(&id)
                    .copied()
                    .or_else(|| match self.heap.lookup(id, "contentLoaderInfo") {
                        Some(Value::Object(li)) => Some(li),
                        _ => None,
                    });
                let Some(info) = info else {
                    return Ok(Value::Undefined);
                };
                let domain = self.loader_request_domain(args);
                self.loader_unload(abc, id, info, offset)?;
                self.reset_loader_info_for_load(info);
                self.heap.set_prop(info, Rc::from("applicationDomain"), Value::Object(domain));
                let is_swf = bytes.starts_with(b"FWS")
                    || bytes.starts_with(b"CWS")
                    || bytes.starts_with(b"ZWS")
                    || bytes.windows(3).any(|w| w == b"CWS");
                let is_jpeg = bytes.starts_with(&[0xFF, 0xD8]);
                let is_png = bytes.starts_with(&crate::avm2_png_codec::PNG_SIGNATURE);
                let is_jpegxr = crate::avm2_jpegxr::is_jpegxr(&bytes);
                let bytes_total = bytes.len();
                let defer_completion = is_swf && self.is_on_stage(id);
                if is_swf || is_jpeg || is_png || is_jpegxr {
                    let mut request = LoaderRequest {
                        loader: id,
                        info,
                        domain,
                        loader_url: self.current_movie_url.clone(),
                        url: String::new(),
                        from_bytes: true,
                        bytes: Some(bytes.clone()),
                        init_event: is_swf,
                        bytes_total,
                        // loadBytes has already emitted its progress sequence
                        // below; the host only needs to instantiate content.
                        started: true,
                        defer_completion,
                        content: None,
                    };
                    let mut progress_request = request.clone();
                    if is_swf {
                        let swf_offset = if bytes.starts_with(b"FWS")
                            || bytes.starts_with(b"CWS")
                            || bytes.starts_with(b"ZWS")
                        {
                            0
                        } else {
                            bytes.windows(3).position(|w| w == b"CWS").unwrap_or(0)
                        };
                        progress_request.bytes = Some(loader_info_uncompressed_bytes(
                            &bytes[swf_offset..],
                        ));
                    }
                    if is_swf {
                        // The host has already prepared the embedded/compressed
                        // SWF; keep those bytes for content instantiation while
                        // bytes_total continues to describe the source package.
                        request.bytes = progress_request.bytes.clone();
                    }
                    // Flash consumes a ByteArray supplied to loadBytes before
                    // the call returns: both progress events and the final
                    // LoaderInfo byte counts are observable immediately.
                    self.begin_loader_request(&progress_request)?;
                    self.pending_loaders.push(request);
                } else {
                    self.heap.set_prop(
                        info,
                        Rc::from("bytesTotal"),
                        Value::Number(bytes_total as f64),
                    );
                    self.dispatch_bare_event_class(
                        abc,
                        info,
                        "ProgressEvent",
                        "progress",
                        false,
                        false,
                        &[
                            ("bytesLoaded", Value::Number(0.0)),
                            ("bytesTotal", Value::Number(bytes_total as f64)),
                        ],
                    )?;
                    self.heap.set_prop(
                        info,
                        Rc::from("bytesLoaded"),
                        Value::Number(bytes_total as f64),
                    );
                    self.dispatch_bare_event_class(
                        abc,
                        info,
                        "ProgressEvent",
                        "progress",
                        false,
                        false,
                        &[
                            ("bytesLoaded", Value::Number(bytes_total as f64)),
                            ("bytesTotal", Value::Number(bytes_total as f64)),
                        ],
                    )?;
                    self.dispatch_bare_event_class(
                        abc,
                        info,
                        "IOErrorEvent",
                        "ioError",
                        false,
                        false,
                        &[(
                            "text",
                            Value::String(Rc::from(
                                "Error #2124: Loaded file is an unknown type.",
                            )),
                        )],
                    )?;
                }
                Ok(Value::Undefined)
            }
        }
    }

    /// Whether `id` is an instance of flash.filters.*Filter.
    fn object_is_filter(&self, id: ObjId) -> bool {
        let Some(ci) = self.class_idx_for_instance(id) else {
            return false;
        };
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { break };
            let name: &str = &self.classes[c].name;
            if name == "Filter" || name == "BitmapFilter" || name.ends_with("Filter") {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn class_is_display_object(&self, ci: usize) -> bool {
        let mut cur = Some(ci);
        for _ in 0..MAX_PROTO_DEPTH {
            let Some(c) = cur else { return false };
            if &*self.classes[c].name == "DisplayObject" {
                return true;
            }
            cur = self.classes[c].super_idx;
        }
        false
    }

    fn amf_omitted_value(&self, value: &Value) -> bool {
        let Value::Object(id) = value else { return false };
        if self.class_idx_by_obj.contains_key(id) {
            return true;
        }
        self.heap
            .get(*id)
            .map(|o| {
                o.builtin.is_some()
                    || o.native.is_some()
                    || o.script_method.is_some()
                    || o.is_function_obj
            })
            .unwrap_or(false)
    }

    fn avm_value_to_amf(&self, value: &Value) -> AmfValue {
        match value {
            Value::Undefined => AmfValue::Undefined,
            Value::Null => AmfValue::Null,
            Value::Bool(b) => AmfValue::Bool(*b),
            Value::Number(n) => AmfValue::Number(*n),
            Value::String(s) => AmfValue::String(s.to_string()),
            Value::Object(id) => {
                let Some(obj) = self.heap.get(*id) else {
                    return AmfValue::Undefined;
                };
                if self.class_idx_by_obj.contains_key(id)
                    || obj.builtin.is_some()
                    || obj.native.is_some()
                    || obj.script_method.is_some()
                    || obj.is_function_obj
                {
                    return AmfValue::Undefined;
                }
                if let Some(ba) = &obj.bytearray {
                    return AmfValue::ByteArray(ba.bytes.clone());
                }
                if let Some(ms) = obj.date_ms {
                    return AmfValue::Date(ms);
                }
                if let Some(state) = &obj.xml {
                    let class_name = self
                        .class_idx_for_instance(*id)
                        .map(|ci| self.classes[ci].name.to_string())
                        .unwrap_or_default();
                    if class_name == "XMLList" {
                        let class_obj = self
                            .class_idx_for_instance(*id)
                            .map(|ci| self.classes[ci].class_obj);
                        let alias = class_obj.and_then(|class_obj| {
                            self.class_aliases
                                .iter()
                                .find(|(_, id)| **id == class_obj)
                                .map(|(name, _)| name.clone())
                        });
                        return AmfValue::Object {
                            class_name: Some(alias.unwrap_or_default()),
                            sealed: Vec::new(),
                            dynamic: Vec::new(),
                        };
                    }
                    let text = match &state.value {
                        avm2_e4x::XmlValue::Node(node) => {
                            avm2_e4x::node_to_xml_string_indent(
                                node,
                                self.xml_settings.pretty_printing,
                                self.xml_settings.pretty_indent,
                            )
                        }
                        avm2_e4x::XmlValue::List(list) => list.to_xml_string_indent(
                            self.xml_settings.pretty_printing,
                            self.xml_settings.pretty_indent,
                        ),
                        _ => String::new(),
                    };
                    if class_name == "XMLDocument" {
                        return AmfValue::XmlDocument(text);
                    }
                    return AmfValue::Xml(text);
                }
                if obj.is_dictionary {
                    let weak_keys = obj.dict_weak_keys;
                    let props = obj.props.clone();
                    let objects = obj.dict_objects.clone();
                    let mut entries = Vec::new();
                    for (name, val) in props {
                        if name.is_empty() || self.amf_omitted_value(&val) {
                            continue;
                        }
                        entries.push((
                            AmfValue::String(name.to_string()),
                            self.avm_value_to_amf(&val),
                        ));
                    }
                    for (key_id, val) in objects {
                        if self.amf_omitted_value(&val) {
                            continue;
                        }
                        let key_amf = self.avm_value_to_amf(&Value::Object(key_id));
                        entries.push((key_amf, self.avm_value_to_amf(&val)));
                    }
                    return AmfValue::Dictionary { weak_keys, entries };
                }
                if obj.is_array {
                    let mut dense = Vec::new();
                    let mut assoc = Vec::new();
                    let entries = self.enumerants(*id);
                    let mut idx = 0usize;
                    for (name, val) in entries {
                        if self.amf_omitted_value(&val) {
                            continue;
                        }
                        let av = self.avm_value_to_amf(&val);
                        let expected = idx.to_string();
                        if name.as_ref() == expected.as_str() {
                            dense.push(av);
                            idx += 1;
                        } else {
                            assoc.push((name.to_string(), av));
                        }
                    }
                    if assoc.is_empty() {
                        AmfValue::Array(dense)
                    } else {
                        AmfValue::AssocArray { dense, assoc }
                    }
                } else {
                    if let Some(ci) = self.class_idx_for_instance(*id) {
                        if &*self.classes[ci].name == "Point" {
                            let x = self
                                .heap
                                .lookup(*id, "x")
                                .map(|v| v.as_number())
                                .unwrap_or(0.0);
                            let y = self
                                .heap
                                .lookup(*id, "y")
                                .map(|v| v.as_number())
                                .unwrap_or(0.0);
                            return AmfValue::Object {
                                class_name: None,
                                sealed: vec![
                                    ("x".to_string(), AmfValue::Number(x)),
                                    ("y".to_string(), AmfValue::Number(y)),
                                ],
                                dynamic: Vec::new(),
                            };
                        }
                        if self.class_is_display_object(ci) {
                            return AmfValue::Undefined;
                        }
                    }
                    let mut dynamic = Vec::new();
                    for (name, val) in self.enumerants(*id) {
                        if self.amf_omitted_value(&val) {
                            continue;
                        }
                        dynamic.push((name.to_string(), self.avm_value_to_amf(&val)));
                    }
                    AmfValue::Object {
                        class_name: None,
                        sealed: Vec::new(),
                        dynamic,
                    }
                }
            }
        }
    }

    fn amf_value_to_avm(
        &mut self,
        abc: &abc::AbcFile,
        value: &AmfValue,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        Ok(match value {
            AmfValue::Undefined => Value::Undefined,
            AmfValue::Null => Value::Null,
            AmfValue::Bool(b) => Value::Bool(*b),
            AmfValue::Number(n) => Value::Number(*n),
            AmfValue::String(s) | AmfValue::LongString(s) => Value::String(Rc::from(s.as_str())),
            AmfValue::ByteArray(bytes) => {
                let proto = self.class_proto_obj("ByteArray");
                let enc = self
                    .class_by_name
                    .get("ByteArray")
                    .and_then(|&ci| {
                        self.heap
                            .lookup(self.classes[ci].class_obj, "defaultObjectEncoding")
                    })
                    .map(|v| v.as_uint32())
                    .unwrap_or(3);
                let id = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    bytearray: Some(crate::avm2_bytearray::ByteArrayData {
                        bytes: bytes.clone(),
                        position: 0,
                        endian: crate::avm2_bytearray::Endian::BigEndian,
                        object_encoding: enc,
                    }),
                    ..Default::default()
                });
                Value::Object(id)
            }
            AmfValue::Array(items) => {
                let mut vals = Vec::with_capacity(items.len());
                for item in items {
                    vals.push(self.amf_value_to_avm(abc, item, offset)?);
                }
                let len = vals.len();
                self.new_array_with(vals, Some(len))
            }
            AmfValue::AssocArray { dense, assoc } => {
                let mut vals = Vec::with_capacity(dense.len());
                for item in dense {
                    vals.push(self.amf_value_to_avm(abc, item, offset)?);
                }
                let len = vals.len();
                let arr = self.new_array_with(vals, Some(len));
                let Value::Object(arr_id) = arr else {
                    return Ok(Value::Undefined);
                };
                for (key, item) in assoc {
                    let v = self.amf_value_to_avm(abc, item, offset)?;
                    self.set_dynamic_prop(arr_id, key, v);
                }
                Value::Object(arr_id)
            }
            AmfValue::Object {
                class_name,
                dynamic,
                sealed,
            } => {
                let mut target: Option<ObjId> = None;
                if let Some(name) = class_name.as_deref().filter(|n| !n.is_empty()) {
                    if let Some(&class_obj) = self.class_aliases.get(name) {
                        let is_xml_list = self
                            .class_idx_by_obj
                            .get(&class_obj)
                            .map(|ci| &*self.classes[*ci].name == "XMLList")
                            .unwrap_or(false);
                        if is_xml_list {
                            if let Value::Object(id) =
                                self.construct_xml_value(abc, "XMLList", &[], offset, false)?
                            {
                                target = Some(id);
                            }
                        } else if let Value::Object(id) =
                            self.construct_instance(abc, class_obj, Vec::new(), offset)?
                        {
                            target = Some(id);
                        }
                    }
                    let local = name
                        .rsplit("::")
                        .next()
                        .unwrap_or(name)
                        .rsplit('.')
                        .next()
                        .unwrap_or(name);
                    if let Some(&ci) = self
                        .class_by_name
                        .get(local)
                        .or_else(|| self.class_by_name.get(name))
                    {
                        let class_obj = self.classes[ci].class_obj;
                        if let Value::Object(id) =
                            self.construct_instance(abc, class_obj, Vec::new(), offset)?
                        {
                            target = Some(id);
                        }
                    }
                }
                let id = match target {
                    Some(id) => id,
                    None => self.heap.allocate(ScriptObject {
                        prototype: self.class_proto_obj("Object"),
                        ..Default::default()
                    }),
                };
                for (key, item) in sealed.iter().chain(dynamic.iter()) {
                    let v = self.amf_value_to_avm(abc, item, offset)?;
                    self.set_dynamic_prop(id, key, v);
                }
                Value::Object(id)
            }
            AmfValue::Date(ms) => {
                let proto = self.class_proto_obj("Date");
                let id = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    date_ms: Some(*ms),
                    ..Default::default()
                });
                Value::Object(id)
            }
            AmfValue::Dictionary { weak_keys, entries } => {
                let proto = self.class_proto_obj("Dictionary");
                let id = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    is_dictionary: true,
                    dict_weak_keys: *weak_keys,
                    ..Default::default()
                });
                for (k_amf, v_amf) in entries {
                    let key = self.amf_value_to_avm(abc, k_amf, offset)?;
                    let val = self.amf_value_to_avm(abc, v_amf, offset)?;
                    match &key {
                        Value::Object(key_id) => self.heap.dict_object_set(id, *key_id, val),
                        other => {
                            let name = other.as_string();
                            self.set_dynamic_prop(id, &name, val);
                        }
                    }
                }
                Value::Object(id)
            }
            AmfValue::Xml(text) => self.construct_xml_value(
                abc,
                "XML",
                &[Value::String(Rc::from(text.as_str()))],
                offset,
                false,
            )?,
            AmfValue::XmlDocument(text) => self.construct_xml_value(
                abc,
                "XMLDocument",
                &[Value::String(Rc::from(text.as_str()))],
                offset,
                false,
            )?,
            AmfValue::VectorInt(_)
            | AmfValue::VectorUint(_)
            | AmfValue::VectorDouble(_)
            | AmfValue::VectorObject { .. }
            | AmfValue::Unsupported(_) => Value::Undefined,
        })
    }

    fn ba_eof(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj("EOFError", "Error #2030: End of file was encountered.", 2030);
        Avm2Error::Threw { value: err, offset }
    }

    fn ba_io_error(&mut self, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "IOError",
            "Error #2058: There was an error decompressing the data.",
            2058,
        );
        Avm2Error::Threw { value: err, offset }
    }

    fn ba_type_error(&mut self, param: &str, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "TypeError",
            &format!("Error #2007: Parameter {param} must be non-null."),
            2007,
        );
        Avm2Error::Threw { value: err, offset }
    }

    /// Error thrown from a ByteArray compression wrapper, with the
    /// AS3 wrapper frame (`compress()`/`uncompress()`/`deflate()`/
    /// `inflate()`) and the native `_compress()`/`_uncompress()`
    /// frame on the captured stack (innermost first).
    fn ba_wrapped_error(
        &mut self,
        outer: &'static str,
        inner: &'static str,
        class: &str,
        message: &str,
        code: i32,
        offset: usize,
    ) -> Avm2Error {
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(outer),
        });
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(inner),
        });
        let err = self.new_error_obj(class, message, code);
        self.frames.pop();
        self.frames.pop();
        Avm2Error::Threw { value: err, offset }
    }

    fn ba_arg_error(&mut self, param: &str, offset: usize) -> Avm2Error {
        let err = self.new_error_obj(
            "ArgumentError",
            &format!("Error #2008: Parameter {param} must be one of the accepted values."),
            2008,
        );
        Avm2Error::Threw { value: err, offset }
    }

    fn uri_error(&mut self, e: &crate::avm2_uri::UriError, offset: usize) -> Avm2Error {
        // `UriError::message` is the full `URIError: Error #1052: ...`
        // form; Error's own `toString` adds the class prefix, so store the
        // message without it (matching Ruffle's ErrorObject message).
        let msg = e.message.strip_prefix("URIError: ").unwrap_or(&e.message);
        let err = self.new_error_obj("URIError", msg, e.code as i32);
        Avm2Error::Threw { value: err, offset }
    }

    fn json_error(&mut self, class: &str, id: i32, offset: usize) -> Avm2Error {
        let msg = match id {
            1129 => "Error #1129: Cyclic structure cannot be converted to JSON string.",
            1131 => "Error #1131: Replacer argument to JSON stringifier must be an array or a two parameter function.",
            1132 => "Error #1132: Invalid JSON parse input.",
            _ => "",
        };
        let err = self.new_error_obj(class, msg, id);
        Avm2Error::Threw { value: err, offset }
    }

    /// True for actual function values (closures, native/builtin functions).
    /// Class objects are *not* functions for JSON serialization purposes.
    fn is_function_obj_id(&self, id: ObjId) -> bool {
        if self.class_idx_by_obj.contains_key(&id) {
            return false;
        }
        self.heap
            .get(id)
            .map(|o| {
                o.builtin.is_some()
                    || o.native.is_some()
                    || o.script_method.is_some()
                    || o.is_function_obj
            })
            .unwrap_or(false)
    }

    fn is_function_value(&self, v: &Value) -> bool {
        matches!(v, Value::Object(id) if self.is_function_obj_id(*id))
    }

    fn json_new_object(&mut self) -> ObjId {
        let proto = self
            .class_by_name
            .get("Object")
            .map(|&ci| self.classes[ci].proto_obj);
        self.heap.allocate(ScriptObject {
            prototype: proto,
            ..Default::default()
        })
    }

    fn json_call_reviver(
        &mut self,
        abc: &abc::AbcFile,
        reviver: &Value,
        key: &str,
        value: Value,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        self.call_value(
            abc,
            reviver.clone(),
            Value::Null,
            vec![Value::String(Rc::from(key)), value],
            offset,
        )
    }

    /// Convert a parsed JSON document into AVM values, applying `reviver`
    /// bottom-up (Ruffle `deserialize_json_inner`).
    fn json_to_avm(
        &mut self,
        abc: &abc::AbcFile,
        jv: &crate::avm2_json::JsonValue,
        reviver: Option<&Value>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        use crate::avm2_json::JsonValue;
        Ok(match jv {
            JsonValue::Null => Value::Null,
            JsonValue::Bool(b) => Value::Bool(*b),
            JsonValue::Number(n) => Value::Number(*n),
            JsonValue::String(s) => Value::String(Rc::from(s.as_str())),
            JsonValue::Array(items) => {
                let mut out = Vec::with_capacity(items.len());
                for (i, item) in items.iter().enumerate() {
                    let val = self.json_to_avm(abc, item, reviver, offset)?;
                    let val = match reviver {
                        Some(f) => {
                            self.json_call_reviver(abc, f, &i.to_string(), val, offset)?
                        }
                        None => val,
                    };
                    out.push(val);
                }
                let len = out.len();
                self.new_array_with(out, Some(len))
            }
            JsonValue::Object(entries) => {
                let obj = self.json_new_object();
                for (key, item) in entries {
                    let val = self.json_to_avm(abc, item, reviver, offset)?;
                    let mapped = match reviver {
                        Some(f) => self.json_call_reviver(abc, f, key, val, offset)?,
                        None => val,
                    };
                    if !matches!(mapped, Value::Undefined) {
                        self.set_dynamic_prop(obj, key, mapped);
                    }
                }
                Value::Object(obj)
            }
        })
    }

    /// Apply `toJSON` (if present on an object) and then a replacer function,
    /// mirroring Ruffle's `AvmSerializer::map_value`.
    fn json_map_value(
        &mut self,
        abc: &abc::AbcFile,
        value: Value,
        key: &str,
        replacer: &Option<JsonReplacer>,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let mut value = value;
        if let Value::Object(id) = &value {
            let id = *id;
            // A sealed object without a `toJSON` trait simply has no hook
            // (ReferenceError #1069 is not thrown during JSON stringify).
            let to_json = match self.resolve_property(abc, &Value::Object(id), "toJSON", offset) {
                Ok(v) => v,
                Err(Avm2Error::Threw { value: Value::Object(eid), .. })
                    if matches!(self.heap.lookup(eid, "errorID"), Some(Value::Number(n)) if n == 1069.0) =>
                {
                    Value::Undefined
                }
                Err(e) => return Err(e),
            };
            if self.is_function_value(&to_json) {
                value = self.call_value(
                    abc,
                    to_json,
                    Value::Object(id),
                    vec![Value::String(Rc::from(key))],
                    offset,
                )?;
            }
        }
        if let Some(JsonReplacer::Function(f)) = replacer {
            value = self.call_value(
                abc,
                f.clone(),
                Value::Null,
                vec![Value::String(Rc::from(key)), value],
                offset,
            )?;
        }
        Ok(value)
    }

}
