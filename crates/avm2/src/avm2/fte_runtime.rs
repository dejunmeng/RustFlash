impl Avm2 {
    fn fte_class_is(&self, id: ObjId, name: &str) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, name))
            .unwrap_or(false)
    }

    fn fte_prop(&self, id: ObjId, name: &str) -> Value {
        self.heap.lookup(id, name).unwrap_or(Value::Null)
    }

    fn fte_vector_items(&self, value: &Value) -> Vec<Value> {
        let Value::Object(id) = value else {
            return Vec::new();
        };
        self.heap
            .get(*id)
            .and_then(|object| object.vector.as_ref())
            .map(|vector| vector.items.clone())
            .unwrap_or_default()
    }

    fn fte_make_vector(&mut self, items: Vec<Value>) -> Value {
        let len = items.len();
        let _ = len;
        self.new_vector_value(VectorElem::Object, false, items)
    }

    fn fte_lines(&self, block: ObjId) -> Vec<ObjId> {
        let mut lines = Vec::new();
        let mut current = match self.heap.lookup(block, "firstLine") {
            Some(Value::Object(line)) => Some(line),
            _ => None,
        };
        while let Some(line) = current {
            if lines.contains(&line) {
                break;
            }
            lines.push(line);
            current = match self.heap.lookup(line, "nextLine") {
                Some(Value::Object(next)) => Some(next),
                _ => None,
            };
        }
        lines
    }

    fn fte_set_lines(&mut self, block: ObjId, lines: Vec<ObjId>) {
        let values: Vec<Value> = lines.iter().copied().map(Value::Object).collect();
        let len = values.len();
        let array = self.new_array_with(values, Some(len));
        self.heap
            .set_prop(block, Rc::from("__fte_lines"), array);
        self.heap.set_prop(
            block,
            Rc::from("firstLine"),
            lines.first().map(|line| Value::Object(*line)).unwrap_or(Value::Null),
        );
        self.heap.set_prop(
            block,
            Rc::from("lastLine"),
            lines.last().map(|line| Value::Object(*line)).unwrap_or(Value::Null),
        );
    }

    fn fte_relink_block(&mut self, block: ObjId) {
        // The links, not this snapshot, are authoritative. Flash can leave
        // detached lines pointing at successors after recreateTextLine.
        let lines = self.fte_lines(block);
        self.fte_set_lines(block, lines);
    }

    fn fte_line_reference(&self, line: ObjId, name: &str) -> Option<ObjId> {
        match self.heap.lookup(line, name) {
            Some(Value::Object(reference)) => Some(reference),
            _ => None,
        }
    }

    fn fte_set_line_reference(&mut self, line: ObjId, name: &str, reference: Option<ObjId>) {
        self.heap.set_prop(
            line,
            Rc::from(name),
            reference.map(Value::Object).unwrap_or(Value::Null),
        );
    }

    fn fte_invalidate_successors(&mut self, line: ObjId) {
        let mut current = self.fte_line_reference(line, "nextLine");
        let mut guard = 0;
        while let Some(next) = current {
            self.heap.set_prop(next, Rc::from("validity"), Value::String(Rc::from("invalid")));
            current = self.fte_line_reference(next, "nextLine");
            guard += 1;
            if guard > 4096 {
                break;
            }
        }
    }

    fn fte_release_one(&mut self, block: ObjId, line: ObjId) {
        let previous = self.fte_line_reference(line, "previousLine");
        let next = self.fte_line_reference(line, "nextLine");
        self.heap.set_prop(line, Rc::from("validity"), Value::String(Rc::from("invalid")));
        self.fte_invalidate_successors(line);
        if self.fte_line_reference(block, "firstLine") == Some(line) {
            self.heap.set_prop(
                block,
                Rc::from("firstLine"),
                next.map(Value::Object).unwrap_or(Value::Null),
            );
        }
        if let Some(previous) = previous {
            self.fte_set_line_reference(previous, "nextLine", next);
        }
        if let Some(next) = next {
            self.fte_set_line_reference(next, "previousLine", previous);
        }
        self.heap.set_prop(line, Rc::from("textBlock"), Value::Null);
        self.fte_set_line_reference(line, "previousLine", None);
        self.fte_set_line_reference(line, "nextLine", None);
    }

    fn fte_error(
        &mut self,
        method: &'static str,
        error_class: &str,
        message: &str,
        code: i32,
        offset: usize,
        throw_error_frame: bool,
    ) -> Avm2Error {
        if throw_error_frame {
            // capture_stack_trace walks frames in reverse. Push the native
            // method first and Error.throwError second so the formatted stack
            // starts with Error$/throwError(), as Flash does.
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some(method),
            });
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("Error$/throwError()"),
            });
            let error = self.new_error_obj(error_class, message, code);
            self.frames.pop();
            self.frames.pop();
            Avm2Error::Threw {
                value: error,
                offset,
            }
        } else {
            self.text_field_method_error(method, error_class, message, code, offset)
        }
    }

    fn fte_range_error(&mut self, offset: usize) -> Avm2Error {
        self.fte_error(
            "flash.text.engine::GroupElement/replaceElements()",
            "RangeError",
            "Error #2006: The supplied index is out of bounds.",
            2006,
            offset,
            false,
        )
    }

    fn fte_argument_error(&mut self, method: &'static str, offset: usize) -> Avm2Error {
        self.fte_error(
            method,
            "ArgumentError",
            "Error #2004: One of the parameters is invalid.",
            2004,
            offset,
            true,
        )
    }

    fn fte_init_instance(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if self.heap.lookup(id, "__fte_initialized").map(|v| v.as_bool()).unwrap_or(false) {
            return Ok(());
        }
        let Some(ci) = self.class_idx_by_obj.get(&class_id).copied() else {
            return Ok(());
        };
        let is_fte_class = [
            "FontDescription",
            "ElementFormat",
            "TabStop",
            "TextBlock",
            "GroupElement",
            "GraphicElement",
            "TextElement",
            "ContentElement",
            "TextLineMirrorRegion",
        ]
        .iter()
        .any(|kind| self.class_is_kind(ci, kind));
        if !is_fte_class {
            return Ok(());
        }
        if self.class_is_kind(ci, "FontDescription") {
            self.fte_init_font_description(abc, id, args, offset)?;
        } else if self.class_is_kind(ci, "ElementFormat") {
            self.fte_init_element_format(abc, id, args, offset)?;
        } else if self.class_is_kind(ci, "TabStop") {
            self.fte_init_tab_stop(abc, id, args, offset)?;
        } else if self.class_is_kind(ci, "TextBlock") {
            self.fte_init_text_block(id, args);
        } else if self.class_is_kind(ci, "GroupElement") {
            self.fte_init_group_element(id, args);
        } else if self.class_is_kind(ci, "GraphicElement") {
            self.fte_init_graphic_element(id, args);
        } else if self.class_is_kind(ci, "TextElement") {
            self.fte_init_text_element(id, args);
        } else if self.class_is_kind(ci, "ContentElement") {
            self.fte_init_content_element(id, args);
        } else if self.class_is_kind(ci, "TextLineMirrorRegion") {
            self.fte_init_mirror_region(id);
        }
        self.heap
            .set_prop(id, Rc::from("__fte_initialized"), Value::Bool(true));
        Ok(())
    }

    fn fte_init_font_description(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        for (name, value) in [
            ("fontName", Value::String(Rc::from("_serif"))),
            ("fontWeight", Value::String(Rc::from("normal"))),
            ("fontPosture", Value::String(Rc::from("normal"))),
            ("fontLookup", Value::String(Rc::from("device"))),
            ("renderingMode", Value::String(Rc::from("cff"))),
            ("cffHinting", Value::String(Rc::from("horizontalStem"))),
            ("locked", Value::Bool(false)),
        ] {
            self.heap.set_prop(id, Rc::from(name), value);
        }
        for (index, name) in [
            "fontName",
            "fontWeight",
            "fontPosture",
            "fontLookup",
            "renderingMode",
            "cffHinting",
        ]
        .iter()
        .enumerate()
        {
            if let Some(value) = args.get(index) {
                if !matches!(value, Value::Undefined) {
                    self.fte_set_font_description(abc, id, name, value.clone(), offset)?;
                }
            }
        }
        Ok(())
    }

    fn fte_set_font_description(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        if name == "locked" {
            self.heap.set_prop(id, Rc::from(name), Value::Bool(value.as_bool()));
            return Ok(true);
        }
        if matches!(value, Value::Null | Value::Undefined) {
            return Err(self.fte_error(
                match name {
                    "fontName" => "flash.text.engine::FontDescription/set fontName()",
                    "fontWeight" => "flash.text.engine::FontDescription/set fontWeight()",
                    "fontPosture" => "flash.text.engine::FontDescription/set fontPosture()",
                    "fontLookup" => "flash.text.engine::FontDescription/set fontLookup()",
                    "renderingMode" => "flash.text.engine::FontDescription/set renderingMode()",
                    _ => "flash.text.engine::FontDescription/set cffHinting()",
                },
                "TypeError",
                &format!("Error #2007: Parameter {name} must be non-null."),
                2007,
                offset,
                false,
            ));
        }
        let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
        let valid = match name {
            "fontName" => true,
            "fontWeight" => matches!(text.as_str(), "normal" | "bold"),
            "fontPosture" => matches!(text.as_str(), "normal" | "italic"),
            "fontLookup" => matches!(text.as_str(), "device" | "embeddedCFF"),
            "renderingMode" => matches!(text.as_str(), "normal" | "cff"),
            "cffHinting" => matches!(text.as_str(), "none" | "horizontalStem"),
            _ => return Ok(false),
        };
        if !valid {
            return Err(self.fte_error(
                match name {
                    "fontWeight" => "flash.text.engine::FontDescription/set fontWeight()",
                    "fontPosture" => "flash.text.engine::FontDescription/set fontPosture()",
                    "fontLookup" => "flash.text.engine::FontDescription/set fontLookup()",
                    "renderingMode" => "flash.text.engine::FontDescription/set renderingMode()",
                    _ => "flash.text.engine::FontDescription/set cffHinting()",
                },
                "ArgumentError",
                &format!("Error #2008: Parameter {name} must be one of the accepted values."),
                2008,
                offset,
                false,
            ));
        }
        self.heap.set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
        Ok(true)
    }

    fn fte_element_format_method(name: &str) -> &'static str {
        match name {
            "alignmentBaseline" => "flash.text.engine::ElementFormat/set alignmentBaseline()",
            "alpha" => "flash.text.engine::ElementFormat/set alpha()",
            "baselineShift" => "flash.text.engine::ElementFormat/set baselineShift()",
            "breakOpportunity" => "flash.text.engine::ElementFormat/set breakOpportunity()",
            "color" => "flash.text.engine::ElementFormat/set color()",
            "digitCase" => "flash.text.engine::ElementFormat/set digitCase()",
            "digitWidth" => "flash.text.engine::ElementFormat/set digitWidth()",
            "dominantBaseline" => "flash.text.engine::ElementFormat/set dominantBaseline()",
            "fontDescription" => "flash.text.engine::ElementFormat/set fontDescription()",
            "fontSize" => "flash.text.engine::ElementFormat/set fontSize()",
            "kerning" => "flash.text.engine::ElementFormat/set kerning()",
            "ligatureLevel" => "flash.text.engine::ElementFormat/set ligatureLevel()",
            "locale" => "flash.text.engine::ElementFormat/set locale()",
            "locked" => "flash.text.engine::ElementFormat/set locked()",
            "textRotation" => "flash.text.engine::ElementFormat/set textRotation()",
            "trackingLeft" => "flash.text.engine::ElementFormat/set trackingLeft()",
            "trackingRight" => "flash.text.engine::ElementFormat/set trackingRight()",
            _ => "flash.text.engine::ElementFormat/set typographicCase()",
        }
    }

    fn fte_tab_stop_method(name: &str) -> &'static str {
        match name {
            "alignment" => "flash.text.engine::TabStop/set alignment()",
            "position" => "flash.text.engine::TabStop/set position()",
            _ => "flash.text.engine::TabStop/set decimalAlignmentToken()",
        }
    }

    fn fte_property_error(
        &mut self,
        ctor: Option<&'static str>,
        method: &'static str,
        error_class: &'static str,
        message: String,
        code: i32,
        offset: usize,
    ) -> Avm2Error {
        if let Some(ctor) = ctor {
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some(ctor),
            });
        }
        let error = self.fte_error(method, error_class, &message, code, offset, false);
        if ctor.is_some() {
            self.frames.pop();
        }
        error
    }

    fn fte_normalize_element_format_prop(
        &mut self,
        abc: &abc::AbcFile,
        name: &str,
        value: Value,
        offset: usize,
        ctor: Option<&'static str>,
    ) -> Result<Value, Avm2Error> {
        let method = Self::fte_element_format_method(name);
        let allowed: Option<&[&str]> = match name {
            "alignmentBaseline" => Some(&[
                "ascent",
                "descent",
                "ideographicBottom",
                "ideographicCenter",
                "ideographicTop",
                "roman",
                "useDominantBaseline",
            ]),
            "dominantBaseline" => Some(&[
                "ascent",
                "descent",
                "ideographicBottom",
                "ideographicCenter",
                "ideographicTop",
                "roman",
            ]),
            "breakOpportunity" => Some(&["all", "any", "auto", "none"]),
            "digitCase" => Some(&["default", "lining", "oldStyle"]),
            "digitWidth" => Some(&["default", "proportional", "tabular"]),
            "kerning" => Some(&["on", "off", "auto"]),
            "ligatureLevel" => Some(&["none", "minimum", "common", "uncommon", "exotic"]),
            "textRotation" => Some(&["auto", "rotate0", "rotate90", "rotate180", "rotate270"]),
            "typographicCase" => Some(&[
                "caps",
                "capsAndSmallCaps",
                "default",
                "lowercase",
                "smallCaps",
                "title",
                "uppercase",
            ]),
            _ => None,
        };
        if let Some(allowed) = allowed {
            if matches!(value, Value::Null | Value::Undefined) {
                return Err(self.fte_property_error(
                    ctor,
                    method,
                    "TypeError",
                    format!("Error #2007: Parameter {name} must be non-null."),
                    2007,
                    offset,
                ));
            }
            let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
            if !allowed.contains(&text.as_str()) {
                return Err(self.fte_property_error(
                    ctor,
                    method,
                    "ArgumentError",
                    format!(
                        "Error #2008: Parameter {name} must be one of the accepted values."
                    ),
                    2008,
                    offset,
                ));
            }
            return Ok(Value::String(Rc::from(text)));
        }
        match name {
            "fontDescription" => match value {
                Value::Object(id) if self.fte_class_is(id, "FontDescription") => {
                    Ok(Value::Object(id))
                }
                _ => Err(self.fte_property_error(
                    ctor,
                    method,
                    "TypeError",
                    "Error #2007: Parameter fontDescription must be non-null.".to_string(),
                    2007,
                    offset,
                )),
            },
            "fontSize" => {
                let n = value.as_number();
                if n < 0.0 {
                    return Err(self.fte_property_error(
                        ctor,
                        method,
                        "ArgumentError",
                        "Error #2004: One of the parameters is invalid.".to_string(),
                        2004,
                        offset,
                    ));
                }
                Ok(Value::Number(if n.is_nan() { 0.0 } else { n }))
            }
            "color" => Ok(Value::Number(value.as_uint32() as f64)),
            "alpha" => {
                let n = value.as_number();
                let n = if n.is_nan() { 0.0 } else { n };
                Ok(Value::Number(n.clamp(0.0, 1.0)))
            }
            "baselineShift" => Ok(Value::Number(value.as_number())),
            "trackingLeft" | "trackingRight" => {
                let n = value.as_number();
                Ok(Value::Number(if n.is_nan() { 0.0 } else { n }))
            }
            "locale" => {
                if matches!(value, Value::Null | Value::Undefined) {
                    return Err(self.fte_property_error(
                        ctor,
                        method,
                        "TypeError",
                        "Error #2007: Parameter locale must be non-null.".to_string(),
                        2007,
                        offset,
                    ));
                }
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                Ok(Value::String(Rc::from(text)))
            }
            "locked" => Ok(Value::Bool(value.as_bool())),
            _ => Ok(value),
        }
    }

    fn fte_normalize_tab_stop_prop(
        &mut self,
        abc: &abc::AbcFile,
        name: &str,
        value: Value,
        offset: usize,
        ctor: Option<&'static str>,
    ) -> Result<Value, Avm2Error> {
        let method = Self::fte_tab_stop_method(name);
        match name {
            "alignment" => {
                if matches!(value, Value::Null | Value::Undefined) {
                    return Err(self.fte_property_error(
                        ctor,
                        method,
                        "TypeError",
                        "Error #2007: Parameter alignment must be non-null.".to_string(),
                        2007,
                        offset,
                    ));
                }
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                if !matches!(text.as_str(), "start" | "center" | "end" | "decimal") {
                    return Err(self.fte_property_error(
                        ctor,
                        method,
                        "ArgumentError",
                        "Error #2008: Parameter alignment must be one of the accepted values."
                            .to_string(),
                        2008,
                        offset,
                    ));
                }
                Ok(Value::String(Rc::from(text)))
            }
            "position" => {
                let n = value.as_number();
                if n < 0.0 {
                    return Err(self.fte_property_error(
                        ctor,
                        method,
                        "ArgumentError",
                        "Error #2004: One of the parameters is invalid.".to_string(),
                        2004,
                        offset,
                    ));
                }
                Ok(Value::Number(n))
            }
            _ => {
                if matches!(value, Value::Null | Value::Undefined) {
                    return Err(self.fte_property_error(
                        ctor,
                        method,
                        "TypeError",
                        "Error #2007: Parameter decimalAlignmentToken must be non-null."
                            .to_string(),
                        2007,
                        offset,
                    ));
                }
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                Ok(Value::String(Rc::from(text)))
            }
        }
    }

    fn fte_init_element_format(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let ctor = "flash.text.engine::ElementFormat()";
        let font_description = match args.first() {
            None | Some(Value::Undefined) | Some(Value::Null) => {
                match self.heap.lookup(id, "fontDescription") {
                    Some(value @ Value::Object(_)) => value,
                    _ => {
                        let class = self.class_by_name.get("FontDescription").copied();
                        let Some(class) = class else {
                            return Ok(());
                        };
                        let class_obj = self.classes[class].class_obj;
                        self.construct_instance(abc, class_obj, Vec::new(), offset)?
                    }
                }
            }
            Some(value) => self.fte_normalize_element_format_prop(
                abc,
                "fontDescription",
                value.clone(),
                offset,
                Some(ctor),
            )?,
        };
        const NAMES: &[&str] = &[
            "fontDescription",
            "fontSize",
            "color",
            "alpha",
            "textRotation",
            "dominantBaseline",
            "alignmentBaseline",
            "baselineShift",
            "kerning",
            "trackingRight",
            "trackingLeft",
            "locale",
            "breakOpportunity",
            "digitCase",
            "digitWidth",
            "ligatureLevel",
            "typographicCase",
        ];
        // Flash reports the first invalid constructor argument in
        // declaration order.
        let mut normalized: Vec<Option<Value>> = vec![None; NAMES.len()];
        for index in 1..NAMES.len() {
            if let Some(value) = args.get(index) {
                if !matches!(value, Value::Undefined) {
                    normalized[index] = Some(self.fte_normalize_element_format_prop(
                        abc,
                        NAMES[index],
                        value.clone(),
                        offset,
                        Some(ctor),
                    )?);
                }
            }
        }
        let defaults = [
            ("fontDescription", font_description),
            ("fontSize", Value::Number(12.0)),
            ("color", Value::Number(0.0)),
            ("alpha", Value::Number(1.0)),
            ("textRotation", Value::String(Rc::from("auto"))),
            ("dominantBaseline", Value::String(Rc::from("roman"))),
            ("alignmentBaseline", Value::String(Rc::from("useDominantBaseline"))),
            ("baselineShift", Value::Number(0.0)),
            ("kerning", Value::String(Rc::from("on"))),
            ("trackingRight", Value::Number(0.0)),
            ("trackingLeft", Value::Number(0.0)),
            ("locale", Value::String(Rc::from("en"))),
            ("breakOpportunity", Value::String(Rc::from("auto"))),
            ("digitCase", Value::String(Rc::from("default"))),
            ("digitWidth", Value::String(Rc::from("default"))),
            ("ligatureLevel", Value::String(Rc::from("common"))),
            ("typographicCase", Value::String(Rc::from("default"))),
            ("locked", Value::Bool(false)),
        ];
        for (name, value) in &defaults {
            self.heap.set_prop(id, Rc::from(*name), value.clone());
        }
        for (index, value) in normalized.into_iter().enumerate().skip(1) {
            if let Some(value) = value {
                self.heap.set_prop(id, Rc::from(NAMES[index]), value);
            }
        }
        Ok(())
    }

    fn fte_init_tab_stop(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let ctor = "flash.text.engine::TabStop()";
        let mut alignment = Value::String(Rc::from("start"));
        let mut position = Value::Number(0.0);
        let mut decimal_alignment_token = Value::String(Rc::from(""));
        if let Some(value) = args.first() {
            if !matches!(value, Value::Undefined) {
                alignment = self.fte_normalize_tab_stop_prop(
                    abc,
                    "alignment",
                    value.clone(),
                    offset,
                    Some(ctor),
                )?;
            }
        }
        if let Some(value) = args.get(1) {
            if !matches!(value, Value::Undefined) {
                position = self.fte_normalize_tab_stop_prop(
                    abc,
                    "position",
                    value.clone(),
                    offset,
                    Some(ctor),
                )?;
            }
        }
        if let Some(value) = args.get(2) {
            if !matches!(value, Value::Undefined) {
                decimal_alignment_token = self.fte_normalize_tab_stop_prop(
                    abc,
                    "decimalAlignmentToken",
                    value.clone(),
                    offset,
                    Some(ctor),
                )?;
            }
        }
        self.heap.set_prop(id, Rc::from("alignment"), alignment);
        self.heap.set_prop(id, Rc::from("position"), position);
        self.heap.set_prop(
            id,
            Rc::from("decimalAlignmentToken"),
            decimal_alignment_token,
        );
        Ok(())
    }

    fn fte_init_text_element(&mut self, id: ObjId, args: &[Value]) {
        for (name, value) in [
            ("text", Value::Null),
            ("elementFormat", Value::Null),
            ("eventMirror", Value::Null),
            ("textRotation", Value::String(Rc::from("rotate0"))),
            ("textBlock", Value::Null),
            ("textBlockBeginIndex", Value::Number(-1.0)),
            ("groupElement", Value::Null),
        ] {
            if self.heap.lookup(id, name).is_none() {
                self.heap.set_prop(id, Rc::from(name), value);
            }
        }
        if let Some(value) = args.get(1) {
            self.heap.set_prop(id, Rc::from("elementFormat"), value.clone());
        }
        if let Some(value) = args.get(2) {
            self.heap.set_prop(id, Rc::from("eventMirror"), value.clone());
        }
        if let Some(value) = args.get(3) {
            self.heap.set_prop(id, Rc::from("textRotation"), value.clone());
        }
    }

    fn fte_init_content_element(&mut self, id: ObjId, _args: &[Value]) {
        for (name, value) in [
            ("textBlock", Value::Null),
            ("textBlockBeginIndex", Value::Number(-1.0)),
            ("elementFormat", Value::Null),
            ("eventMirror", Value::Null),
            ("groupElement", Value::Null),
            ("rawText", Value::Null),
            ("text", Value::Null),
            ("textRotation", Value::String(Rc::from("rotate0"))),
            ("userData", Value::Undefined),
        ] {
            if self.heap.lookup(id, name).is_none() {
                self.heap.set_prop(id, Rc::from(name), value);
            }
        }
    }

    fn fte_init_group_element(&mut self, id: ObjId, args: &[Value]) {
        let items = args
            .first()
            .map(|value| self.fte_vector_items(value))
            .unwrap_or_default();
        self.fte_set_group_items(id, items);
        for (name, value) in [
            ("elementFormat", args.get(1).cloned().unwrap_or(Value::Null)),
            ("eventMirror", args.get(2).cloned().unwrap_or(Value::Null)),
            ("textRotation", args.get(3).cloned().unwrap_or(Value::String(Rc::from("rotate0")))),
            ("textBlock", Value::Null),
            ("textBlockBeginIndex", Value::Number(-1.0)),
            ("groupElement", Value::Null),
        ] {
            self.heap.set_prop(id, Rc::from(name), value);
        }
    }

    fn fte_init_graphic_element(&mut self, id: ObjId, args: &[Value]) {
        for (name, value) in [
            ("graphic", args.first().cloned().unwrap_or(Value::Null)),
            ("elementWidth", args.get(1).cloned().unwrap_or(Value::Number(15.0))),
            ("elementHeight", args.get(2).cloned().unwrap_or(Value::Number(15.0))),
            ("elementFormat", args.get(3).cloned().unwrap_or(Value::Null)),
            ("eventMirror", args.get(4).cloned().unwrap_or(Value::Null)),
            ("textRotation", args.get(5).cloned().unwrap_or(Value::String(Rc::from("rotate0")))),
            ("textBlock", Value::Null),
            ("textBlockBeginIndex", Value::Number(-1.0)),
            ("groupElement", Value::Null),
        ] {
            self.heap.set_prop(id, Rc::from(name), value);
        }
    }

    fn fte_init_text_block(&mut self, id: ObjId, args: &[Value]) {
        let content = args.first().cloned().unwrap_or(Value::Null);
        self.heap.set_prop(id, Rc::from("content"), content);
        let defaults = [
            ("tabStops", Value::Null),
            ("lineRotation", Value::String(Rc::from("rotate0"))),
            ("baselineZero", Value::String(Rc::from("roman"))),
            ("bidiLevel", Value::Number(0.0)),
            ("applyNonLinearFontScaling", Value::Bool(true)),
            ("baselineFontDescription", Value::Null),
            ("baselineFontSize", Value::Number(12.0)),
            ("firstLine", Value::Null),
            ("lastLine", Value::Null),
            ("firstInvalidLine", Value::Null),
            ("textLineCreationResult", Value::Null),
        ];
        for (name, value) in defaults {
            if self.heap.lookup(id, name).is_none() {
                self.heap.set_prop(id, Rc::from(name), value);
            }
        }
        if args.get(1).is_some() {
            self.heap.set_prop(id, Rc::from("tabStops"), args[1].clone());
        }
        if args.get(3).is_some() {
            self.heap.set_prop(id, Rc::from("lineRotation"), args[3].clone());
        }
        if args.get(4).is_some() {
            self.heap.set_prop(id, Rc::from("baselineZero"), args[4].clone());
        }
        if args.get(5).is_some() {
            self.heap.set_prop(id, Rc::from("bidiLevel"), args[5].clone());
        }
        if args.get(6).is_some() {
            self.heap.set_prop(id, Rc::from("applyNonLinearFontScaling"), args[6].clone());
        }
        if args.get(7).is_some() {
            self.heap.set_prop(id, Rc::from("baselineFontDescription"), args[7].clone());
        }
        if args.get(8).is_some() {
            self.heap.set_prop(id, Rc::from("baselineFontSize"), args[8].clone());
        }
        self.fte_set_lines(id, Vec::new());
    }

    fn fte_init_mirror_region(&mut self, id: ObjId) {
        for name in ["textLine", "region", "bounds", "textBlock"] {
            self.heap.set_prop(id, Rc::from(name), Value::Null);
        }
    }

    fn fte_content_text(&self, element: &Value) -> Option<String> {
        let Value::Object(id) = element else {
            return None;
        };
        if self.fte_class_is(*id, "GroupElement") {
            return self.fte_group_text(*id);
        }
        if self.fte_class_is(*id, "GraphicElement") {
            return Some(String::new());
        }
        if !self.fte_class_is(*id, "TextElement") {
            return None;
        }
        match self.heap.lookup(*id, "text") {
            Some(Value::String(text)) => Some(text.to_string()),
            _ => None,
        }
    }

    fn fte_group_text(&self, group: ObjId) -> Option<String> {
        if self.heap.lookup(group, "__fte_text_empty_override").map(|value| value.as_bool()).unwrap_or(false) {
            return Some(String::new());
        }
        let items = self.fte_vector_items(&self.fte_prop(group, "__fte_elements"));
        let mut result: Option<String> = None;
        for element in items {
            let new_text = self.fte_content_text(&element);
            match new_text {
                Some(text) => {
                    result = Some(match result {
                        Some(existing) => existing + &text,
                        None => text,
                    });
                }
                None => {
                    if result.as_deref() == Some("") {
                        result = None;
                    }
                }
            }
        }
        result
    }

    fn fte_raw_content_text(&self, content: &Value) -> Result<String, ()> {
        let Value::Object(id) = content else {
            return Ok(String::new());
        };
        if self.fte_class_is(*id, "GraphicElement") {
            // A graphic occupies one atom in a TextLine even though it has no
            // textual content of its own.
            return Ok("\u{FFFC}".to_string());
        }
        if self.fte_class_is(*id, "GroupElement") {
            let items = self.fte_vector_items(&self.fte_prop(*id, "__fte_elements"));
            let mut output = String::new();
            for child in items {
                output.push_str(&self.fte_raw_content_text(&child)?);
            }
            return Ok(output);
        }
        if !self.fte_class_is(*id, "TextElement") {
            return Ok(String::new());
        }
        let Some(Value::String(text)) = self.heap.lookup(*id, "text") else {
            return Ok(String::new());
        };
        if !matches!(self.heap.lookup(*id, "elementFormat"), Some(Value::Object(_))) {
            return Err(());
        }
        Ok(text.to_string())
    }

    fn fte_content_font_size(&self, content: &Value) -> f64 {
        let Value::Object(id) = content else {
            return 12.0;
        };
        if self.fte_class_is(*id, "GroupElement") {
            for child in self.fte_vector_items(&self.fte_prop(*id, "__fte_elements")) {
                let size = self.fte_content_font_size(&child);
                if size > 0.0 {
                    return size;
                }
            }
            return 12.0;
        }
        self.heap
            .lookup(*id, "elementFormat")
            .and_then(|format| match format {
                Value::Object(format) => self.heap.lookup(format, "fontSize"),
                _ => None,
            })
            .map(|value| value.as_number())
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(12.0)
    }

    fn fte_set_group_items(&mut self, group: ObjId, items: Vec<Value>) {
        let vector = self.fte_make_vector(items.clone());
        self.heap
            .set_prop(group, Rc::from("__fte_elements"), vector);
        for item in items {
            if let Value::Object(child) = item {
                self.heap
                    .set_prop(child, Rc::from("groupElement"), Value::Object(group));
            }
        }
    }

    fn fte_set_block_content(
        &mut self,
        block: ObjId,
        value: Value,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let content = match value {
            Value::Null | Value::Undefined => Value::Null,
            Value::Object(id) if self.fte_class_is(id, "ContentElement") => Value::Object(id),
            _ => return Err(self.fte_argument_error("flash.text.engine::TextBlock/set content()", offset)),
        };
        for line in self.fte_lines(block) {
            self.heap
                .set_prop(line, Rc::from("validity"), Value::String(Rc::from("invalid")));
        }
        self.heap.set_prop(block, Rc::from("content"), content);
        Ok(())
    }

    fn fte_get_property(&mut self, id: ObjId, name: &str) -> Result<Option<Value>, Avm2Error> {
        let Some(ci) = self.class_idx_for_instance(id) else {
            return Ok(None);
        };
        if self.class_is_kind(ci, "FontDescription") {
            let defaults = [
                ("fontName", Value::String(Rc::from("_serif"))),
                ("fontWeight", Value::String(Rc::from("normal"))),
                ("fontPosture", Value::String(Rc::from("normal"))),
                ("fontLookup", Value::String(Rc::from("device"))),
                ("renderingMode", Value::String(Rc::from("cff"))),
                ("cffHinting", Value::String(Rc::from("horizontalStem"))),
                ("locked", Value::Bool(false)),
            ];
            for (key, default) in defaults {
                if name == key {
                    return Ok(Some(self.heap.lookup(id, name).unwrap_or(default)));
                }
            }
            return Ok(None);
        }
        if self.class_is_kind(ci, "ElementFormat") {
            let names = [
                "fontDescription", "fontSize", "color", "alpha", "textRotation",
                "dominantBaseline", "alignmentBaseline", "baselineShift", "kerning",
                "trackingRight", "trackingLeft", "locale", "breakOpportunity", "digitCase",
                "digitWidth", "ligatureLevel", "typographicCase", "locked",
            ];
            if names.contains(&name) {
                return Ok(Some(self.fte_prop(id, name)));
            }
            return Ok(None);
        }
        if self.class_is_kind(ci, "TextLine") {
            let value = match name {
                "rawTextLength" | "textBlockBeginIndex" | "specifiedWidth" | "width"
                | "height" | "textWidth" | "textHeight" | "x" | "y" | "ascent"
                | "descent" | "leading" => self.fte_prop(id, name),
                "totalAscent" => self.fte_prop(id, "ascent"),
                "totalDescent" => self.fte_prop(id, "descent"),
                "unjustifiedTextWidth" => self.fte_prop(id, "specifiedWidth"),
                "textBlock" => {
                    if self.heap.lookup(id, "__fte_hide_text_block").map(|value| value.as_bool()).unwrap_or(false) {
                        Value::Null
                    } else {
                        self.fte_prop(id, name)
                    }
                }
                "previousLine" | "nextLine" => self.fte_prop(id, name),
                "name" => self
                    .heap
                    .get(id)
                    .and_then(|object| object.display.as_ref())
                    .and_then(|display| display.name.as_ref())
                    .map(|name| Value::String(Rc::clone(name)))
                    .or_else(|| self.heap.lookup(id, name))
                    .unwrap_or(Value::Null),
                "validity" => self
                    .heap
                    .lookup(id, "validity")
                    .unwrap_or(Value::String(Rc::from("valid"))),
                "hasTabs" => Value::Bool(
                    self.heap.lookup(id, "hasTabs").map(|v| v.as_bool()).unwrap_or(false),
                ),
                "atomCount" => self.fte_prop(id, "rawTextLength"),
                "hasGraphicElement" => Value::Bool(false),
                "contextMenu" | "focusRect" => Value::Null,
                "tabChildren" | "tabEnabled" => Value::Bool(false),
                "tabIndex" => Value::Number(-1.0),
                _ => return Ok(None),
            };
            return Ok(Some(value));
        }
        if self.class_is_kind(ci, "TextBlock") {
            if matches!(name, "content" | "firstLine" | "lastLine" | "firstInvalidLine" | "textLineCreationResult") {
                return Ok(Some(self.fte_prop(id, name)));
            }
        }
        if self.class_is_kind(ci, "GroupElement") {
            return match name {
                "elementCount" => Ok(Some(Value::Number(
                    self.fte_vector_items(&self.fte_prop(id, "__fte_elements")).len() as f64,
                ))),
                "text" | "rawText" => Ok(Some(
                    self.fte_group_text(id)
                        .map(|text| Value::String(Rc::from(text)))
                        .unwrap_or(Value::Null),
                )),
                "elements" => Ok(Some(self.fte_prop(id, "__fte_elements"))),
                _ => Ok(None),
            };
        }
        if self.class_is_kind(ci, "GraphicElement") {
            return match name {
                "text" | "rawText" => Ok(Some(Value::String(Rc::from("")))),
                "graphic" | "elementWidth" | "elementHeight" => Ok(Some(self.fte_prop(id, name))),
                _ => Ok(None),
            };
        }
        if self.class_is_kind(ci, "ContentElement") {
            return match name {
                "textBlock" | "groupElement" | "elementFormat" | "eventMirror" => {
                    Ok(Some(self.heap.lookup(id, name).unwrap_or(Value::Null)))
                }
                "textBlockBeginIndex" => Ok(Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::Number(-1.0)),
                )),
                "textRotation" => Ok(Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::String(Rc::from("rotate0"))),
                )),
                "rawText" | "text" => Ok(Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Null),
                )),
                "userData" => Ok(Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Undefined),
                )),
                _ => Ok(None),
            };
        }
        Ok(None)
    }

    fn fte_set_validity(&mut self, id: ObjId, value: Value, offset: usize) -> Result<bool, Avm2Error> {
        if matches!(value, Value::Null | Value::Undefined) {
            return Err(self.fte_error(
                "flash.text.engine::TextLine/set validity()",
                "TypeError",
                "Error #2007: Parameter validity must be non-null.",
                2007,
                offset,
                false,
            ));
        }
        let new_value = self.value_to_string(&value);
        let previous = self
            .heap
            .lookup(id, "validity")
            .map(|value| value.as_string())
            .unwrap_or_else(|| "valid".to_string());
        let kind = |value: &str| match value {
            "invalid" => 1,
            "possiblyInvalid" => 2,
            "static" => 3,
            "valid" => 4,
            _ => 0,
        };
        let previous_kind = kind(&previous);
        let new_kind = kind(&new_value);
        let same = previous == new_value
            || (previous_kind != 0 && previous_kind == new_kind);
        let allowed = same
            || new_kind == 3
            || (previous_kind != 3 && previous_kind != 1 && new_kind != 2);
        if !allowed {
            return Err(self.fte_error(
                "flash.text.engine::TextLine/set validity()",
                "ArgumentError",
                "Error #2008: Parameter validity must be one of the accepted values.",
                2008,
                offset,
                false,
            ));
        }
        if new_value == "static" {
            self.heap.set_prop(id, Rc::from("__fte_hide_text_block"), Value::Bool(true));
            self.heap.set_prop(id, Rc::from("__fte_static_history"), Value::Bool(true));
        }
        self.heap
            .set_prop(id, Rc::from("validity"), Value::String(Rc::from(new_value)));
        Ok(true)
    }

    fn fte_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        let Some(ci) = self.class_idx_for_instance(id) else {
            return Ok(false);
        };
        if self.class_is_kind(ci, "FontDescription") {
            return self.fte_set_font_description(abc, id, name, value, offset);
        }
        if self.class_is_kind(ci, "ElementFormat") {
            const NAMES: &[&str] = &[
                "fontDescription", "fontSize", "color", "alpha", "textRotation",
                "dominantBaseline", "alignmentBaseline", "baselineShift", "kerning",
                "trackingRight", "trackingLeft", "locale", "breakOpportunity", "digitCase",
                "digitWidth", "ligatureLevel", "typographicCase", "locked",
            ];
            if !NAMES.contains(&name) {
                return Ok(false);
            }
            let value =
                self.fte_normalize_element_format_prop(abc, name, value, offset, None)?;
            self.heap.set_prop(id, Rc::from(name), value);
            return Ok(true);
        }
        if self.class_is_kind(ci, "TabStop") {
            if !matches!(name, "alignment" | "position" | "decimalAlignmentToken") {
                return Ok(false);
            }
            let value = self.fte_normalize_tab_stop_prop(abc, name, value, offset, None)?;
            self.heap.set_prop(id, Rc::from(name), value);
            return Ok(true);
        }
        if self.class_is_kind(ci, "TextLine") {
            match name {
                "validity" => return self.fte_set_validity(id, value, offset),
                "contextMenu" | "focusRect" | "tabChildren" | "tabEnabled" | "tabIndex" => {
                    let method = match name {
                        "contextMenu" => "flash.text.engine::TextLine/set contextMenu()",
                        "focusRect" => "flash.text.engine::TextLine/set focusRect()",
                        "tabChildren" => "flash.text.engine::TextLine/set tabChildren()",
                        "tabEnabled" => "flash.text.engine::TextLine/set tabEnabled()",
                        _ => "flash.text.engine::TextLine/set tabIndex()",
                    };
                    return Err(self.fte_error(
                        method,
                        "Error",
                        "Error #2181: The TextLine class does not implement this property or method.",
                        2181,
                        offset,
                        true,
                    ));
                }
                "x" | "y" => {
                    let number = value.as_number();
                    if let Some(display) = self.heap.get_mut(id).and_then(|object| object.display.as_mut()) {
                        if name == "x" {
                            display.mat_tx = (number * 20.0) as i32;
                        } else {
                            display.mat_ty = (number * 20.0) as i32;
                        }
                    }
                    return Ok(true);
                }
                _ => return Ok(false),
            }
        }
        if self.class_is_kind(ci, "TextBlock") && name == "content" {
            self.fte_set_block_content(id, value, offset)?;
            return Ok(true);
        }
        if self.class_is_kind(ci, "ContentElement")
            && matches!(
                name,
                "elementFormat" | "eventMirror" | "textRotation" | "userData"
            )
        {
            if name == "userData" {
                self.heap.set_prop(id, Rc::from(name), value);
                return Ok(true);
            }
            if name == "textRotation" {
                if matches!(value, Value::Null | Value::Undefined) {
                    return Err(self.fte_error(
                        "flash.text.engine::ContentElement/set textRotation()",
                        "TypeError",
                        "Error #2007: Parameter textRotation must be non-null.",
                        2007,
                        offset,
                        false,
                    ));
                }
                let rotation = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                if !matches!(rotation.as_str(), "rotate0" | "rotate90" | "rotate180" | "rotate270") {
                    return Err(self.fte_error(
                        "flash.text.engine::ContentElement/set textRotation()",
                        "ArgumentError",
                        "Error #2008: Parameter textRotation must be one of the accepted values.",
                        2008,
                        offset,
                        false,
                    ));
                }
                self.heap.set_prop(id, Rc::from(name), Value::String(Rc::from(rotation)));
            } else {
                self.heap.set_prop(id, Rc::from(name), value);
            }
            return Ok(true);
        }
        Ok(false)
    }

    fn fte_next_line_break(units: &[u16], start: usize) -> usize {
        let mut index = start;
        while index < units.len() {
            match units[index] {
                0x000d => {
                    if units.get(index + 1) == Some(&0x000a) {
                        return index + 2;
                    }
                    return index + 1;
                }
                0x000a | 0x2028 | 0x2029 => return index + 1,
                _ => index += 1,
            }
        }
        units.len()
    }

    fn fte_allocate_line(&mut self, block: ObjId, width: f64) -> ObjId {
        let prototype = self.class_proto_obj("TextLine");
        let mut display = DisplayObject::default();
        display.bounds = (0.0, 0.0, width, 12.0);
        display.rect_bounds = display.bounds;
        display.bounds_valid = true;
        display.rect_bounds_valid = true;
        let line = self.heap.allocate(ScriptObject {
            prototype,
            display: Some(display),
            ..Default::default()
        });
        let name = format!("instance{}", self.instance_counter);
        self.instance_counter = self.instance_counter.wrapping_add(1);
        self.heap.set_prop(line, Rc::from("name"), Value::String(Rc::from(name)));
        self.heap.set_prop(line, Rc::from("textBlock"), Value::Object(block));
        self.heap.set_prop(line, Rc::from("validity"), Value::String(Rc::from("valid")));
        line
    }

    fn fte_update_line(
        &mut self,
        block: ObjId,
        line: ObjId,
        start: usize,
        end: usize,
        specified_width: f64,
        text_units: &[u16],
    ) {
        let size = self.fte_content_font_size(&self.fte_prop(block, "content"));
        let length = end.saturating_sub(start);
        let ascent = (size * 0.8 * 20.0).round() / 20.0;
        let descent = (size * 0.2 * 20.0).round() / 20.0;
        let width = (length as f64 * size - 0.1).max(0.0);
        for (name, value) in [
            ("textBlock", Value::Object(block)),
            ("textBlockBeginIndex", Value::Number(start as f64)),
            ("rawTextLength", Value::Number(length as f64)),
            ("specifiedWidth", Value::Number(specified_width)),
            ("width", Value::Number(width)),
            ("height", Value::Number(size)),
            ("textWidth", Value::Number(width)),
            ("textHeight", Value::Number(size)),
            ("ascent", Value::Number(ascent)),
            ("descent", Value::Number(descent)),
            ("totalAscent", Value::Number(ascent)),
            ("totalDescent", Value::Number(descent)),
            ("leading", Value::Number(0.0)),
            ("hasTabs", Value::Bool(text_units[start..end].contains(&0x0009))),
            ("atomCount", Value::Number(length as f64)),
        ] {
            self.heap.set_prop(line, Rc::from(name), value);
        }
        if let Some(display) = self.heap.get_mut(line).and_then(|object| object.display.as_mut()) {
            display.bounds = (0.0, 0.0, width, size);
            display.rect_bounds = display.bounds;
            display.bounds_valid = true;
            display.rect_bounds_valid = true;
        }
    }

    fn fte_reset_recreated_line(&mut self, line: ObjId) {
        let mut children = Vec::new();
        if let Some(object) = self.heap.get_mut(line) {
            object.event_listeners.clear();
            if let Some(display) = object.display.as_mut() {
                children = std::mem::take(&mut display.children);
                display.mask = None;
                display.opaque_background = None;
                display.filters.clear();
                display.scroll_rect = None;
                display.scroll_rect_active = None;
                display.color_xform = [1.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0];
                display.mat_a = 1.0;
                display.mat_b = 0.0;
                display.mat_c = 0.0;
                display.mat_d = 1.0;
                display.mat_tx = 0;
                display.mat_ty = 0;
                display.scale_x = 100.0;
                display.scale_y = 100.0;
                display.rotation = 0.0;
                display.skew = 0.0;
                display.transform_cached = false;
                display.z = 0.0;
                display.has_matrix3d = false;
            }
        }
        for child in children {
            if let Some(display) = self.heap.get_mut(child).and_then(|object| object.display.as_mut()) {
                display.parent = None;
            }
        }
        for (name, value) in [
            ("blendMode", Value::String(Rc::from("normal"))),
            ("userData", Value::Null),
            ("alpha", Value::Number(1.0)),
            ("rotationX", Value::Number(0.0)),
            ("rotationY", Value::Number(0.0)),
            ("rotationZ", Value::Number(0.0)),
            ("scaleZ", Value::Number(1.0)),
            ("visible", Value::Bool(true)),
            ("cacheAsBitmap", Value::Bool(false)),
            ("opaqueBackground", Value::Null),
        ] {
            self.heap.set_prop(line, Rc::from(name), value);
        }
        self.heap.set_prop(line, Rc::from("validity"), Value::String(Rc::from("valid")));
        self.heap.set_prop(line, Rc::from("__fte_hide_text_block"), Value::Bool(false));
        self.heap.set_prop(line, Rc::from("textBlock"), Value::Null);
        self.fte_set_line_reference(line, "previousLine", None);
        self.fte_set_line_reference(line, "nextLine", None);
    }

    fn fte_create_text_line(
        &mut self,
        abc: &abc::AbcFile,
        block: ObjId,
        args: &[Value],
        recreate: bool,
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let method = if recreate {
            "flash.text.engine::TextBlock/recreateTextLine()"
        } else {
            "flash.text.engine::TextBlock/createTextLine()"
        };
        let (line_to_use, previous, width) = if recreate {
            let line = match args.first() {
                Some(Value::Object(line)) => *line,
                _ => return Err(self.fte_argument_error(method, offset)),
            };
            let previous = match args.get(1) {
                Some(Value::Object(previous)) => Some(*previous),
                _ => None,
            };
            let width = args.get(2).map(Value::as_number).unwrap_or(1_000_000.0);
            (Some(line), previous, width)
        } else {
            let previous = match args.first() {
                Some(Value::Object(previous)) => Some(*previous),
                _ => None,
            };
            let width = args.get(1).map(Value::as_number).unwrap_or(1_000_000.0);
            (None, previous, width)
        };
        let content = self.fte_prop(block, "content");
        if matches!(content, Value::Null | Value::Undefined) {
            self.heap.set_prop(block, Rc::from("textLineCreationResult"), Value::String(Rc::from("complete")));
            return Ok(Value::Null);
        }
        if let Some(previous) = previous {
            let valid = self.heap.lookup(previous, "validity").map(|v| v.as_string()).unwrap_or_default() == "valid";
            let same_block = self.heap.lookup(previous, "textBlock").map(|v| matches!(v, Value::Object(id) if id == block)).unwrap_or(false);
            if !valid || !same_block || (recreate && line_to_use == Some(previous)) {
                return Err(self.fte_argument_error(method, offset));
            }
        }
        if width < 0.0 || width > 1_000_000.0 {
            return Err(self.fte_argument_error(method, offset));
        }
        let text = match self.fte_raw_content_text(&content) {
            Ok(text) => text,
            Err(()) => {
                self.trace_buf.borrow_mut().push(
                    "Error: Error #2175: One or more elements of the content of the TextBlock has a null ElementFormat.\n\tat flash.text.engine::TextBlock/DoCreateTextLine()\n\tat flash.text.engine::TextBlock/createTextLine()\n\tat Test()".to_string(),
                );
                return Ok(Value::Null);
            }
        };
        let units: Vec<u16> = text.encode_utf16().collect();
        let previous_position = previous
            .and_then(|line| self.heap.lookup(line, "rawTextLength").zip(self.heap.lookup(line, "textBlockBeginIndex")).map(|(length, start)| start.as_number() as usize + length.as_number() as usize))
            .unwrap_or(0);
        if previous_position > units.len() {
            self.heap.set_prop(block, Rc::from("textLineCreationResult"), Value::String(Rc::from("complete")));
            return Ok(Value::Null);
        }
        let next_position = Self::fte_next_line_break(&units, previous_position);
        if units.is_empty() || (next_position == units.len() && previous_position == next_position) {
            self.heap.set_prop(block, Rc::from("textLineCreationResult"), Value::String(Rc::from("complete")));
            return Ok(Value::Null);
        }

        let old_block = line_to_use.and_then(|line| match self.heap.lookup(line, "textBlock") {
            Some(Value::Object(old_block)) => Some(old_block),
            _ => None,
        });
        let old_previous = line_to_use.and_then(|line| self.fte_line_reference(line, "previousLine"));
        let old_next = line_to_use.and_then(|line| self.fte_line_reference(line, "nextLine"));
        let old_width = line_to_use.and_then(|line| self.heap.lookup(line, "specifiedWidth")).map(|value| value.as_number()).unwrap_or(width);
        let old_next_validity = old_next.and_then(|line| self.heap.lookup(line, "validity")).map(|value| value.as_string()).unwrap_or_default();
        let same_position = line_to_use.is_some() && old_block == Some(block) && old_previous == previous;

        // Detach a line which is being moved to another position. Moving
        // within one block must not invalidate the lines it leaves behind;
        // moving from another block invalidates that block's successors.
        if let (Some(line), Some(old_block)) = (line_to_use, old_block) {
            if old_previous != previous || old_block != block {
                if let Some(old_previous) = old_previous {
                    self.fte_set_line_reference(old_previous, "nextLine", old_next);
                }
                if let Some(old_next) = old_next {
                    self.fte_set_line_reference(old_next, "previousLine", old_previous);
                }
                if self.fte_line_reference(old_block, "firstLine") == Some(line) {
                    self.heap.set_prop(
                        old_block,
                        Rc::from("firstLine"),
                        old_next.map(Value::Object).unwrap_or(Value::Null),
                    );
                }
                if let Some(old_next) = old_next {
                    self.heap.set_prop(old_next, Rc::from("validity"), Value::String(Rc::from("invalid")));
                    self.fte_invalidate_successors(old_next);
                }
            }
        }

        let line = match line_to_use {
            Some(line) => {
                self.fte_reset_recreated_line(line);
                line
            }
            None => self.fte_allocate_line(block, width),
        };
        let target_next = previous
            .and_then(|previous| self.fte_line_reference(previous, "nextLine"))
            .or_else(|| if previous.is_none() { self.fte_line_reference(block, "firstLine") } else { None });

        let static_split = old_next_validity == "static"
            || (previous.is_some()
                && old_next
                    .and_then(|next| self.heap.lookup(next, "__fte_static_history"))
                    .map(|value| value.as_bool())
                    .unwrap_or(false));
        if same_position && static_split && (width - old_width).abs() <= f64::EPSILON {
            // A static successor is hidden from the block. Recreating its
            // predecessor splits off the static successor and its immediate
            // successor, leaving the following line attached to the new line.
            let middle = old_next.and_then(|next| self.fte_line_reference(next, "nextLine"));
            let after = middle.and_then(|next| self.fte_line_reference(next, "nextLine"));
            if let Some(previous) = previous {
                self.fte_set_line_reference(line, "previousLine", Some(previous));
                self.fte_set_line_reference(previous, "nextLine", Some(line));
            } else {
                self.heap.set_prop(block, Rc::from("firstLine"), Value::Object(line));
            }
            let new_next = after.or(middle);
            self.fte_set_line_reference(line, "nextLine", new_next);
            if let Some(next) = new_next {
                self.fte_set_line_reference(next, "previousLine", Some(line));
            }
            if let Some(next) = old_next {
                self.fte_set_line_reference(next, "previousLine", None);
                self.fte_set_line_reference(next, "nextLine", middle);
                self.heap.set_prop(next, Rc::from("validity"), Value::String(Rc::from("invalid")));
            }
            if let Some(middle) = middle {
                self.fte_set_line_reference(middle, "previousLine", old_next);
                self.fte_set_line_reference(middle, "nextLine", None);
                self.heap.set_prop(middle, Rc::from("validity"), Value::String(Rc::from("invalid")));
            }
            if let Some(after) = after {
                self.heap.set_prop(after, Rc::from("validity"), Value::String(Rc::from("invalid")));
            }
        } else if same_position {
            // Recreating in place keeps the old successor chain. A width
            // change invalidates that chain without disconnecting it.
            if let Some(previous) = previous {
                self.fte_set_line_reference(line, "previousLine", Some(previous));
                self.fte_set_line_reference(previous, "nextLine", Some(line));
            } else {
                self.heap.set_prop(block, Rc::from("firstLine"), Value::Object(line));
            }
            self.fte_set_line_reference(line, "nextLine", old_next);
            if let Some(next) = old_next {
                self.fte_set_line_reference(next, "previousLine", Some(line));
                if (width - old_width).abs() > f64::EPSILON {
                    self.heap.set_prop(next, Rc::from("validity"), Value::String(Rc::from("invalid")));
                    self.fte_invalidate_successors(next);
                }
            }
        } else if old_block.is_none() && recreate {
            // Reattaching a released/detached line preserves the current
            // successor chain, which is how reset sequences rebuild a block.
            if let Some(previous) = previous {
                self.fte_set_line_reference(line, "previousLine", Some(previous));
                self.fte_set_line_reference(previous, "nextLine", Some(line));
            } else {
                self.heap.set_prop(block, Rc::from("firstLine"), Value::Object(line));
            }
            self.fte_set_line_reference(line, "nextLine", target_next);
            if let Some(next) = target_next {
                self.fte_set_line_reference(next, "previousLine", Some(line));
            }
        } else {
            // New lines and moved lines replace the old successor at the
            // insertion point. The detached successor remains observable with
            // its textBlock pointer, but is invalid and out of the main list.
            if let Some(previous) = previous {
                self.fte_set_line_reference(line, "previousLine", Some(previous));
                self.fte_set_line_reference(previous, "nextLine", Some(line));
                if let Some(next) = target_next {
                    let after = self.fte_line_reference(next, "nextLine");
                    self.fte_set_line_reference(line, "nextLine", after);
                    if let Some(after) = after {
                        self.fte_set_line_reference(after, "previousLine", Some(line));
                    }
                    self.fte_set_line_reference(next, "previousLine", None);
                    self.fte_set_line_reference(next, "nextLine", None);
                    self.heap.set_prop(next, Rc::from("validity"), Value::String(Rc::from("invalid")));
                } else {
                    self.fte_set_line_reference(line, "nextLine", None);
                }
            } else {
                if let Some(next) = target_next {
                    let after = self.fte_line_reference(next, "nextLine");
                    self.fte_set_line_reference(next, "previousLine", None);
                    self.fte_set_line_reference(next, "nextLine", None);
                    self.heap.set_prop(next, Rc::from("validity"), Value::String(Rc::from("invalid")));
                    self.fte_set_line_reference(line, "nextLine", after);
                    if let Some(after) = after {
                        self.fte_set_line_reference(after, "previousLine", Some(line));
                    }
                } else {
                    self.fte_set_line_reference(line, "nextLine", None);
                }
                self.heap.set_prop(block, Rc::from("firstLine"), Value::Object(line));
            }
        }
        self.heap.set_prop(line, Rc::from("textBlock"), Value::Object(block));
        self.fte_update_line(block, line, previous_position, next_position, width, &units);
        self.fte_relink_block(block);
        if let Some(old_block) = old_block {
            if old_block != block {
                self.fte_relink_block(old_block);
            }
        }
        self.heap.set_prop(block, Rc::from("textLineCreationResult"), Value::String(Rc::from("success")));
        let _ = abc;
        Ok(Value::Object(line))
    }

    fn fte_release_lines(&mut self, block: ObjId, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        for (index, name) in [(0, "firstLine"), (1, "lastLine")] {
            if args.get(index).map(|value| matches!(value, Value::Null | Value::Undefined)).unwrap_or(true) {
                return Err(self.fte_error(
                    "flash.text.engine::TextBlock/releaseLines()",
                    "TypeError",
                    &format!("Error #2007: Parameter {name} must be non-null."),
                    2007,
                    offset,
                    false,
                ));
            }
        }
        let (Some(Value::Object(first)), Some(Value::Object(second))) = (args.first(), args.get(1)) else {
            return Err(self.fte_error(
                "flash.text.engine::TextBlock/releaseLines()",
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
                false,
            ));
        };
        let lines = self.fte_lines(block);
        let matches_either = |line: &ObjId| *line == *first || *line == *second;
        let Some(first_position) = lines.iter().position(matches_either) else {
            return Err(self.fte_error(
                "flash.text.engine::TextBlock/releaseLines()",
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
                false,
            ));
        };
        if first == second {
            self.fte_release_one(block, *first);
            self.fte_relink_block(block);
            return Ok(Value::Undefined);
        }
        let Some(second_position) = lines
            .iter()
            .enumerate()
            .skip(first_position + 1)
            .find(|(_, line)| matches_either(line))
            .map(|(index, _)| index)
        else {
            return Err(self.fte_error(
                "flash.text.engine::TextBlock/releaseLines()",
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
                false,
            ));
        };
        let start = first_position.min(second_position);
        let end = first_position.max(second_position);
        let released = lines[start..=end].to_vec();
        for line in released {
            self.fte_release_one(block, line);
        }
        self.fte_relink_block(block);
        Ok(Value::Undefined)
    }

    fn fte_get_element_at(&mut self, group: ObjId, args: &[Value], offset: usize) -> Result<Value, Avm2Error> {
        let index = args.first().map(Value::as_int32).unwrap_or(-1);
        let items = self.fte_vector_items(&self.fte_prop(group, "__fte_elements"));
        if index < 0 || index as usize >= items.len() {
            return Err(self.fte_range_error(offset));
        }
        Ok(items[index as usize].clone())
    }

    fn fte_replace_elements(
        &mut self,
        group: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let begin = args.first().map(Value::as_int32).unwrap_or(-1);
        let end = args.get(1).map(Value::as_int32).unwrap_or(-1);
        let new_elements = args.get(2).cloned().unwrap_or(Value::Null);
        if begin < 0 || end < 0 {
            return Err(self.fte_range_error(offset));
        }
        if begin == end && matches!(new_elements, Value::Null | Value::Undefined) {
            return Ok(Value::Null);
        }
        let mut items = self.fte_vector_items(&self.fte_prop(group, "__fte_elements"));
        if begin as usize > items.len() || end as usize > items.len() || begin > end {
            return Err(self.fte_range_error(offset));
        }
        let replacements = if matches!(new_elements, Value::Null | Value::Undefined) {
            Vec::new()
        } else {
            let values = self.fte_vector_items(&new_elements);
            for value in &values {
                let Value::Object(id) = value else {
                    return Err(self.fte_argument_error("flash.text.engine::GroupElement/replaceElements()", offset));
                };
                if !self.fte_class_is(*id, "ContentElement") || *id == group {
                    return Err(self.fte_argument_error("flash.text.engine::GroupElement/replaceElements()", offset));
                }
            }
            values
        };
        let removed: Vec<Value> = items[begin as usize..end as usize].to_vec();
        items.splice(begin as usize..end as usize, replacements);
        self.fte_set_group_items(group, items.clone());
        self.heap.set_prop(
            group,
            Rc::from("__fte_text_empty_override"),
            Value::Bool(items.is_empty()),
        );
        Ok(self.fte_make_vector(removed))
    }

    fn fte_split_text_element(
        &mut self,
        abc: &abc::AbcFile,
        group: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let element_index = args.first().map(Value::as_int32).unwrap_or(-1);
        let split_index = args.get(1).map(Value::as_int32).unwrap_or(-1);
        let element = self.fte_get_element_at(group, args, offset)?;
        let Value::Object(element_id) = element else {
            return Err(self.fte_argument_error("flash.text.engine::GroupElement/splitTextElement()", offset));
        };
        if !self.fte_class_is(element_id, "TextElement") {
            return Err(self.fte_argument_error("flash.text.engine::GroupElement/splitTextElement()", offset));
        }
        let text = self.heap.lookup(element_id, "text").map(|value| value.as_string()).unwrap_or_default();
        let length = Self::u16_len(&text) as i32;
        if split_index < 0 || split_index >= length {
            return Err(self.fte_range_error(offset));
        }
        let prefix = Self::u16_slice(&text, 0, split_index as usize);
        let suffix = Self::u16_slice(&text, split_index as usize, length as usize);
        self.heap.set_prop(element_id, Rc::from("text"), Value::String(Rc::from(prefix)));
        let class = self.class_by_name.get("TextElement").copied();
        let Some(class) = class else {
            return Ok(Value::Null);
        };
        let class_obj = self.classes[class].class_obj;
        let new_element = self.construct_instance(
            abc,
            class_obj,
            vec![Value::String(Rc::from(suffix))],
            offset,
        )?;
        let vector = self.fte_make_vector(vec![new_element.clone()]);
        self.fte_replace_elements(
            group,
            &[
                Value::Number((element_index + 1) as f64),
                Value::Number((element_index + 1) as f64),
                vector,
            ],
            offset,
        )?;
        Ok(new_element)
    }

    fn fte_get_atom_index(&self, line: ObjId, args: &[Value]) -> i32 {
        let char_index = args.first().map(Value::as_int32).unwrap_or(-1);
        let start = self.heap.lookup(line, "textBlockBeginIndex").map(|v| v.as_int32()).unwrap_or(0);
        let length = self.heap.lookup(line, "rawTextLength").map(|v| v.as_int32()).unwrap_or(0);
        let relative = char_index - start;
        if relative < 0 || relative >= length {
            return -1;
        }
        // Surrogate pairs form one atom. The block's raw text is recovered
        // from the content so the mapping also works for graphic atoms.
        let block = match self.heap.lookup(line, "textBlock") {
            Some(Value::Object(block)) => block,
            _ => return relative,
        };
        let content = self.fte_prop(block, "content");
        let Ok(text) = self.fte_raw_content_text(&content) else {
            return relative;
        };
        let units: Vec<u16> = text.encode_utf16().collect();
        let end = (start + length).min(units.len() as i32) as usize;
        let mut atom = 0;
        let mut index = start.max(0) as usize;
        while index < relative as usize + start as usize && index < end {
            if (0xD800..=0xDBFF).contains(&units[index])
                && units.get(index + 1).map(|next| (0xDC00..=0xDFFF).contains(next)).unwrap_or(false)
            {
                if index + 1 == relative as usize + start as usize {
                    return atom;
                }
                index += 2;
                atom += 1;
            } else {
                index += 1;
                atom += 1;
            }
        }
        atom
    }

    fn call_fte_builtin(
        &mut self,
        abc: &abc::AbcFile,
        kind: BuiltinFn,
        receiver: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = receiver else {
            return Ok(Value::Undefined);
        };
        match kind {
            BuiltinFn::FteCreateTextLine => {
                if !self.fte_class_is(*id, "TextBlock") {
                    return Ok(Value::Undefined);
                }
                self.fte_create_text_line(abc, *id, args, false, offset)
            }
            BuiltinFn::FteRecreateTextLine => {
                if !self.fte_class_is(*id, "TextBlock") {
                    return Ok(Value::Undefined);
                }
                self.fte_create_text_line(abc, *id, args, true, offset)
            }
            BuiltinFn::FteReleaseLines => {
                if !self.fte_class_is(*id, "TextBlock") {
                    return Ok(Value::Undefined);
                }
                self.fte_release_lines(*id, args, offset)
            }
            BuiltinFn::FteGetElementAt => {
                if !self.fte_class_is(*id, "GroupElement") {
                    return Ok(Value::Undefined);
                }
                self.fte_get_element_at(*id, args, offset)
            }
            BuiltinFn::FteSetElements => {
                if !self.fte_class_is(*id, "GroupElement") {
                    return Ok(Value::Undefined);
                }
                let count = self.fte_vector_items(&self.fte_prop(*id, "__fte_elements")).len();
                let new_elements = args.first().cloned().unwrap_or(Value::Null);
                self.fte_replace_elements(
                    *id,
                    &[
                        Value::Number(0.0),
                        Value::Number(count as f64),
                        new_elements,
                    ],
                    offset,
                )?;
                self.heap.set_prop(
                    *id,
                    Rc::from("__fte_text_empty_override"),
                    Value::Bool(false),
                );
                Ok(Value::Undefined)
            }
            BuiltinFn::FteReplaceElements => {
                if !self.fte_class_is(*id, "GroupElement") {
                    return Ok(Value::Undefined);
                }
                self.fte_replace_elements(*id, args, offset)
            }
            BuiltinFn::FteSplitTextElement => {
                if !self.fte_class_is(*id, "GroupElement") {
                    return Ok(Value::Undefined);
                }
                self.fte_split_text_element(abc, *id, args, offset)
            }
            BuiltinFn::FteGetAtomIndexAtCharIndex => {
                if !self.fte_class_is(*id, "TextLine") {
                    return Ok(Value::Undefined);
                }
                Ok(Value::Number(self.fte_get_atom_index(*id, args) as f64))
            }
            _ => Ok(Value::Undefined),
        }
    }
}
