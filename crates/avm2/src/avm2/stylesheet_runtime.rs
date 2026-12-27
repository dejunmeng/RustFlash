struct StyleSheetCssParser {
    input: Vec<char>,
    pos: usize,
}

impl StyleSheetCssParser {
    fn new(input: &str) -> Self {
        Self {
            input: input.chars().collect(),
            pos: 0,
        }
    }

    fn peek(&self) -> Option<char> {
        self.input.get(self.pos).copied()
    }

    fn peek2(&self) -> Option<(char, char)> {
        Some((*self.input.get(self.pos)?, *self.input.get(self.pos + 1)?))
    }

    fn consume_any(&mut self, expected: &[char]) -> Option<char> {
        let actual = self.peek()?;
        if expected.contains(&actual) {
            self.pos += 1;
            Some(actual)
        } else {
            None
        }
    }

    fn skip_comment(&mut self) -> bool {
        if self.peek2() != Some(('/', '*')) {
            return false;
        }
        self.pos += 2;
        while self.peek2() != Some(('*', '/')) {
            self.pos += 1;
            if self.peek().is_none() {
                return false;
            }
        }
        self.pos += 2;
        true
    }

    fn skip_whitespace_and_comments(&mut self) -> bool {
        let mut found = false;
        while self.skip_comment()
            || self.consume_any(&[' ', '\n', '\r', '\t']).is_some()
        {
            found = true;
        }
        found
    }

    fn consume_until_any(&mut self, expected: &[char]) -> String {
        let start = self.pos;
        while let Some(next) = self.peek() {
            if expected.contains(&next) {
                break;
            }
            self.pos += 1;
        }
        self.input[start..self.pos].iter().collect()
    }

    fn insert_property(
        properties: &mut Vec<(String, String)>,
        name: String,
        value: String,
    ) {
        if let Some((_, old_value)) = properties
            .iter_mut()
            .find(|(key, _)| key.as_str() == name.as_str())
        {
            *old_value = value;
        } else {
            properties.push((name, value));
        }
    }

    fn insert_rule(
        rules: &mut Vec<(String, Vec<(String, String)>)>,
        selector: String,
        properties: Vec<(String, String)>,
    ) {
        if let Some((_, old_properties)) = rules
            .iter_mut()
            .find(|(key, _)| key.as_str() == selector.as_str())
        {
            *old_properties = properties;
        } else {
            rules.push((selector, properties));
        }
    }

    fn parse_selectors(&mut self) -> Option<Vec<String>> {
        let mut result = Vec::new();
        loop {
            self.skip_whitespace_and_comments();
            let name = self.consume_until_any(&['{', ',', ' ', '\n', '\r', '\t']);
            if !name.is_empty() {
                result.push(name);
            }
            self.skip_whitespace_and_comments();
            match self.peek() {
                Some('{') => {
                    self.pos += 1;
                    if result.is_empty() {
                        result.push(String::new());
                    }
                    return Some(result);
                }
                Some(',') => {
                    self.pos += 1;
                }
                _ => return None,
            }
        }
    }

    fn parse_properties(&mut self) -> Option<Vec<(String, String)>> {
        let mut result = Vec::new();
        'main: loop {
            self.skip_whitespace_and_comments();
            match self.peek() {
                Some('}') => {
                    self.pos += 1;
                    return Some(result);
                }
                None => return Some(result),
                _ => {}
            }

            let name_start = self.pos;
            let mut name = self.consume_until_any(&[':', ' ', '\n', '\r', '\t']);
            if self.skip_whitespace_and_comments() {
                let next = self.peek();
                if next == Some(':') {
                    name = self.input[name_start..self.pos].iter().collect();
                } else if next.is_some() {
                    return None;
                }
            }
            match self.peek() {
                Some(':') => self.pos += 1,
                None => return None,
                _ => unreachable!(),
            }

            self.skip_whitespace_and_comments();
            let value_start = self.pos;
            let mut value = self.consume_until_any(&[';', ':', '}']);
            loop {
                match self.peek() {
                    Some(':') => {
                        self.pos = value_start;
                        let possible_value = self.consume_until_any(&['\n', '\r']);
                        if matches!(self.peek(), Some('\n' | '\r')) {
                            self.pos += 1;
                            Self::insert_property(&mut result, name.clone(), possible_value);
                            continue 'main;
                        }
                        self.pos = value_start;
                        value = self.consume_until_any(&[';', '}']);
                    }
                    Some(';') => {
                        self.pos += 1;
                        Self::insert_property(&mut result, name, value);
                        continue 'main;
                    }
                    Some('}') => {
                        self.pos += 1;
                        let end = value
                            .char_indices()
                            .find(|(_, ch)| matches!(ch, '\n' | '\r'))
                            .map(|(index, _)| index)
                            .unwrap_or(value.len());
                        Self::insert_property(
                            &mut result,
                            name,
                            value[..end].to_string(),
                        );
                        return Some(result);
                    }
                    None => return None,
                    _ => unreachable!(),
                }
            }
        }
    }

    fn parse(&mut self) -> Option<Vec<(String, Vec<(String, String)>)>> {
        let mut rules = Vec::new();
        loop {
            self.skip_whitespace_and_comments();
            if self.peek().is_none() {
                return Some(rules);
            }
            let selectors = self.parse_selectors()?;
            let properties = self.parse_properties()?;
            for selector in selectors {
                Self::insert_rule(&mut rules, selector, properties.clone());
            }
        }
    }
}

impl Avm2 {
    fn object_is_stylesheet(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "StyleSheet"))
            .unwrap_or(false)
    }

    fn init_stylesheet_instance(&mut self, id: ObjId) {
        if self.heap.lookup(id, "__styles").is_some() {
            return;
        }
        let prototype = self.class_proto_obj("Object");
        let styles = self.heap.allocate(ScriptObject {
            prototype,
            ..Default::default()
        });
        let formats = self.heap.allocate(ScriptObject {
            prototype,
            ..Default::default()
        });
        self.heap
            .set_prop(id, Rc::from("__styles"), Value::Object(styles));
        self.heap
            .set_prop(id, Rc::from("__style_formats"), Value::Object(formats));
        let names = self.new_array_with(Vec::new(), Some(0));
        self.heap.set_prop(id, Rc::from("styleNames"), names);
    }

    fn stylesheet_map(&self, id: ObjId, name: &str) -> Option<ObjId> {
        match self.heap.lookup(id, name) {
            Some(Value::Object(map)) => Some(map),
            _ => None,
        }
    }

    fn stylesheet_refresh_names(&mut self, id: ObjId) {
        let Some(styles) = self.stylesheet_map(id, "__styles") else {
            return;
        };
        let names: Vec<Value> = self
            .heap
            .get(styles)
            .map(|object| {
                object
                    .props
                    .iter()
                    .map(|(name, _)| Value::String(Rc::clone(name)))
                    .collect()
            })
            .unwrap_or_default();
        let len = names.len();
        let array = self.new_array_with(names, Some(len));
        self.heap.set_prop(id, Rc::from("styleNames"), array);
    }

    fn stylesheet_shallow_copy(&mut self, source: ObjId) -> ObjId {
        let prototype = self.class_proto_obj("Object");
        let copy = self.heap.allocate(ScriptObject {
            prototype,
            ..Default::default()
        });
        let entries = self
            .heap
            .get(source)
            .map(|object| {
                let mut entries = object.props.clone();
                entries.extend(
                    object
                        .slot_names
                        .iter()
                        .cloned()
                        .zip(object.slots.iter().cloned()),
                );
                entries
            })
            .unwrap_or_default();
        for (name, value) in entries {
            self.heap.set_prop(copy, name, value);
        }
        copy
    }

    fn stylesheet_number(&self, value: &Value) -> f64 {
        match value {
            Value::Number(number) => *number,
            _ => self.value_to_string(value).parse::<f64>().unwrap_or(f64::NAN),
        }
    }

    fn stylesheet_parse_color(value: &Value) -> i32 {
        let Value::String(text) = value else {
            return 0;
        };
        let Some(hex) = text.strip_prefix('#') else {
            return 0;
        };
        let hex = hex.trim_end();
        if hex.len() > 6 {
            return 0;
        }
        u32::from_str_radix(hex, 16).map(|color| color as i32).unwrap_or(0)
    }

    fn stylesheet_parse_integer(&self, value: &Value) -> f64 {
        let text = self.value_to_string(value);
        crate::avm2_number_parse::parse_int(&text, None)
    }

    fn stylesheet_parse_float(&self, value: &Value) -> f64 {
        let text = self.value_to_string(value);
        crate::avm2_number_parse::parse_float_with_version(&text, self.swf_version)
    }

    fn stylesheet_parse_font_family(&self, value: &Value) -> String {
        let input = self.value_to_string(value);
        let mut output = String::new();
        for part in input.split(',') {
            let part = part.trim_start_matches(' ');
            let part = match part {
                "mono" => "_typewriter",
                "sans-serif" => "_sans",
                "serif" => "_serif",
                other => other,
            };
            if part.is_empty() {
                continue;
            }
            if !output.is_empty() {
                output.push(',');
            }
            output.push_str(part);
        }
        output
    }

    /// Build the sparse TextFormat used by the HTML parser. Property writes
    /// go through the normal TextFormat setters so validation and numeric
    /// coercions stay identical to ActionScript's `transform()` implementation.
    fn stylesheet_transform_sparse(
        &mut self,
        style: ObjId,
        abc: &abc::AbcFile,
        offset: usize,
    ) -> Result<ObjId, Avm2Error> {
        let target = self.allocate_text_format();

        if let Some(value) = self.heap.lookup(style, "color") {
            if value.as_bool() {
                let color = Self::stylesheet_parse_color(&value);
                self.text_format_set_property(
                    abc,
                    target,
                    "color",
                    Value::Number(color as f64),
                    offset,
                )?;
            }
        }
        if let Some(value) = self.heap.lookup(style, "display") {
            if value.as_bool() {
                let display = self.value_to_string(&value);
                self.text_format_set_property(
                    abc,
                    target,
                    "display",
                    Value::String(Rc::from(display)),
                    offset,
                )?;
            }
        }
        if let Some(value) = self.heap.lookup(style, "fontFamily") {
            if value.as_bool() {
                let font = self.stylesheet_parse_font_family(&value);
                self.text_format_set_property(
                    abc,
                    target,
                    "font",
                    Value::String(Rc::from(font)),
                    offset,
                )?;
            }
        }
        if let Some(value) = self.heap.lookup(style, "fontSize") {
            if value.as_bool() {
                let size = self.stylesheet_parse_integer(&value);
                if size > 0.0 {
                    self.text_format_set_property(
                        abc,
                        target,
                        "size",
                        Value::Number(size),
                        offset,
                    )?;
                }
            }
        }
        if let Some(value) = self.heap.lookup(style, "fontStyle") {
            let style_name = self.value_to_string(&value);
            if style_name == "italic" || style_name == "normal" {
                self.text_format_set_property(
                    abc,
                    target,
                    "italic",
                    Value::Bool(style_name == "italic"),
                    offset,
                )?;
            }
        }
        if let Some(value) = self.heap.lookup(style, "fontWeight") {
            let weight = self.value_to_string(&value);
            if weight == "bold" || weight == "normal" {
                self.text_format_set_property(
                    abc,
                    target,
                    "bold",
                    Value::Bool(weight == "bold"),
                    offset,
                )?;
            }
        }

        // StyleSheet.as always assigns kerning, even when the property was
        // absent. parseInt(undefined) is NaN, which the TextFormat setter
        // converts to false.
        let kerning = self.heap.lookup(style, "kerning").unwrap_or(Value::Undefined);
        let kerning_text = self.value_to_string(&kerning);
        let kerning_number = match kerning_text.as_str() {
            "true" => 1.0,
            "false" => 0.0,
            _ => self.stylesheet_parse_integer(&kerning),
        };
        self.text_format_set_property(
            abc,
            target,
            "kerning",
            Value::Number(kerning_number),
            offset,
        )?;

        for (css_name, property, integer) in [
            ("leading", "leading", true),
            ("letterSpacing", "letterSpacing", false),
            ("marginLeft", "leftMargin", false),
            ("marginRight", "rightMargin", false),
            ("textIndent", "indent", true),
        ] {
            if let Some(value) = self.heap.lookup(style, css_name) {
                if value.as_bool() {
                    let number = if integer {
                        self.stylesheet_parse_integer(&value)
                    } else {
                        self.stylesheet_parse_float(&value)
                    };
                    self.text_format_set_property(
                        abc,
                        target,
                        property,
                        Value::Number(number),
                        offset,
                    )?;
                }
            }
        }
        if let Some(value) = self.heap.lookup(style, "textAlign") {
            if value.as_bool() {
                let align = self.value_to_string(&value);
                self.text_format_set_property(
                    abc,
                    target,
                    "align",
                    Value::String(Rc::from(align)),
                    offset,
                )?;
            }
        }
        if let Some(value) = self.heap.lookup(style, "textDecoration") {
            let decoration = self.value_to_string(&value);
            if decoration == "underline" || decoration == "none" {
                self.text_format_set_property(
                    abc,
                    target,
                    "underline",
                    Value::Bool(decoration == "underline"),
                    offset,
                )?;
            }
        }
        Ok(target)
    }

    fn stylesheet_set_style_value(
        &mut self,
        id: ObjId,
        selector: String,
        style: Value,
        abc: &abc::AbcFile,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        self.init_stylesheet_instance(id);
        let selector = selector.to_lowercase();
        let copy = match style {
            Value::Object(source) => self.stylesheet_shallow_copy(source),
            _ => self.heap.allocate(ScriptObject {
                prototype: self.class_proto_obj("Object"),
                ..Default::default()
            }),
        };
        let Some(styles) = self.stylesheet_map(id, "__styles") else {
            return Ok(());
        };
        self.heap
            .set_prop(styles, Rc::from(selector.as_str()), Value::Object(copy));
        self.stylesheet_refresh_names(id);
        let format = self.stylesheet_transform_sparse(copy, abc, offset)?;
        if let Some(formats) = self.stylesheet_map(id, "__style_formats") {
            self.heap
                .set_prop(formats, Rc::from(selector.as_str()), Value::Object(format));
        }
        Ok(())
    }

    fn stylesheet_format_for(&self, sheet: ObjId, selector: &str) -> Option<ObjId> {
        let formats = self.stylesheet_map(sheet, "__style_formats")?;
        match self.heap.lookup(formats, &selector.to_lowercase()) {
            Some(Value::Object(format)) => Some(format),
            _ => None,
        }
    }

    fn clone_html_format(&mut self, source: ObjId) -> ObjId {
        let target = self.clone_text_format(source);
        if let Some(display) = self.heap.lookup(source, "__html_display") {
            self.heap
                .set_prop(target, Rc::from("__html_display"), display);
        }
        target
    }

    fn stylesheet_apply_style(
        &mut self,
        current: ObjId,
        sheet: ObjId,
        selector: &str,
    ) -> ObjId {
        let Some(style) = self.stylesheet_format_for(sheet, selector) else {
            return current;
        };
        let target = self.clone_html_format(current);
        let entries = self
            .heap
            .get(style)
            .map(|object| object.props.clone())
            .unwrap_or_default();
        for (name, value) in entries {
            if TEXT_FORMAT_PROPERTIES.contains(&name.as_ref())
                && name.as_ref() != "display"
                && !matches!(value, Value::Null | Value::Undefined)
            {
                self.heap.set_prop(target, name, value);
            }
        }
        if let Some(display) = self.heap.lookup(style, "display") {
            self.heap
                .set_prop(target, Rc::from("__html_display"), display);
        }
        target
    }

    fn stylesheet_class_selector(class: &str) -> String {
        format!(".{}", class.to_ascii_lowercase())
    }

    fn stylesheet_html_display(&self, format: ObjId) -> String {
        self.heap
            .lookup(format, "__html_display")
            .map(|value| value.as_string())
            .unwrap_or_else(|| "inline".to_string())
    }

    fn stylesheet_clear(&mut self, id: ObjId) {
        self.init_stylesheet_instance(id);
        let prototype = self.class_proto_obj("Object");
        let styles = self.heap.allocate(ScriptObject {
            prototype,
            ..Default::default()
        });
        let formats = self.heap.allocate(ScriptObject {
            prototype,
            ..Default::default()
        });
        self.heap
            .set_prop(id, Rc::from("__styles"), Value::Object(styles));
        self.heap
            .set_prop(id, Rc::from("__style_formats"), Value::Object(formats));
        self.stylesheet_refresh_names(id);
    }

    fn stylesheet_parse_css(
        &mut self,
        id: ObjId,
        css: String,
        abc: &abc::AbcFile,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let Some(rules) = StyleSheetCssParser::new(&css).parse() else {
            return Ok(());
        };
        for (selector, properties) in rules {
            let style = self.heap.allocate(ScriptObject {
                prototype: self.class_proto_obj("Object"),
                ..Default::default()
            });
            for (name, value) in properties {
                let mut property = String::new();
                let mut capitalize = false;
                for ch in name.chars() {
                    if ch == '-' && !capitalize {
                        capitalize = true;
                    } else if capitalize {
                        property.extend(ch.to_uppercase());
                        capitalize = false;
                    } else {
                        property.push(ch);
                    }
                }
                self.heap.set_prop(
                    style,
                    Rc::from(property.as_str()),
                    Value::String(Rc::from(value)),
                );
            }
            self.stylesheet_set_style_value(
                id,
                selector,
                Value::Object(style),
                abc,
                offset,
            )?;
        }
        Ok(())
    }

    fn call_stylesheet_builtin(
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
        let id = *id;
        match kind {
            BuiltinFn::StyleSheetSetStyle => {
                let selector = self.coerce_to_string_vm(
                    abc,
                    args.first().unwrap_or(&Value::Undefined),
                    offset,
                    0,
                )?;
                let style = args.get(1).cloned().unwrap_or(Value::Null);
                self.stylesheet_set_style_value(id, selector, style, abc, offset)?;
                Ok(Value::Undefined)
            }
            BuiltinFn::StyleSheetGetStyle => {
                let selector = self.coerce_to_string_vm(
                    abc,
                    args.first().unwrap_or(&Value::Undefined),
                    offset,
                    0,
                )?;
                let selector = selector.to_lowercase();
                let style = self
                    .stylesheet_map(id, "__styles")
                    .and_then(|styles| self.heap.lookup(styles, &selector));
                match style {
                    Some(Value::Object(style)) => {
                        let copy = self.stylesheet_shallow_copy(style);
                        Ok(Value::Object(copy))
                    }
                    _ => {
                        let empty = self.heap.allocate(ScriptObject {
                            prototype: self.class_proto_obj("Object"),
                            ..Default::default()
                        });
                        Ok(Value::Object(empty))
                    }
                }
            }
            BuiltinFn::StyleSheetClear => {
                self.stylesheet_clear(id);
                Ok(Value::Undefined)
            }
            BuiltinFn::StyleSheetParseCss => {
                let css = self.coerce_to_string_vm(
                    abc,
                    args.first().unwrap_or(&Value::Undefined),
                    offset,
                    0,
                )?;
                self.stylesheet_parse_css(id, css, abc, offset)?;
                Ok(Value::Undefined)
            }
            BuiltinFn::StyleSheetTransform => {
                match args.first() {
                    Some(Value::Object(style)) => {
                        let format = self.stylesheet_transform_sparse(*style, abc, offset)?;
                        Ok(Value::Object(format))
                    }
                    Some(value) if value.as_bool() => {
                        let error = self.new_error_obj(
                            "ReferenceError",
                            "Error #1069: Property not found on primitive value.",
                            1069,
                        );
                        Err(Avm2Error::Threw { value: error, offset })
                    }
                    _ => Ok(Value::Null),
                }
            }
            _ => Ok(Value::Undefined),
        }
    }
}
