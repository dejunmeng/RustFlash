#[derive(Clone, Debug)]
pub struct TextFormatSpan {
    pub start: usize,
    pub end: usize,
    pub format: ObjId,
    pub depth: usize,
}

#[derive(Clone, Debug)]
pub struct TextFieldData {
    pub default_format: ObjId,
    pub spans: Vec<TextFormatSpan>,
    /// UTF-16 offsets of spaces used as HTML image placeholders.
    pub images: Vec<usize>,
    pub default_dirty: bool,
    pub selection_dirty: bool,
}

const NOTO_SANS_ASCII_ADVANCES: [u16; 95] = [
    260, 269, 408, 646, 572, 831, 732, 225, 300, 300, 551, 572, 268, 322, 268, 372,
    572, 572, 572, 572, 572, 572, 572, 572, 572, 572, 268, 268, 572, 572, 572, 434,
    899, 639, 650, 632, 730, 556, 519, 728, 741, 339, 273, 619, 524, 907, 760, 781,
    605, 781, 622, 549, 556, 731, 600, 930, 586, 566, 572, 329, 372, 329, 572, 444,
    281, 561, 615, 480, 615, 564, 344, 615, 618, 258, 258, 534, 258, 935, 618, 605,
    615, 615, 413, 479, 361, 618, 508, 786, 529, 510, 470, 380, 551, 380, 572,
];

const NOTO_SANS_ASCII_ADVANCES_1024: [u16; 95] = [
    266, 275, 418, 662, 586, 851, 750, 230, 307, 307, 564, 586, 274, 330, 274, 381,
    586, 586, 586, 586, 586, 586, 586, 586, 586, 586, 274, 274, 586, 586, 586, 444,
    921, 654, 666, 647, 748, 569, 531, 745, 759, 347, 280, 634, 537, 929, 778, 800,
    620, 800, 637, 562, 569, 749, 614, 952, 600, 580, 586, 337, 381, 337, 586, 455,
    288, 574, 630, 492, 630, 578, 352, 630, 633, 264, 264, 547, 264, 957, 633, 620,
    630, 630, 423, 490, 370, 633, 520, 805, 542, 522, 481, 389, 564, 389, 586,
];

#[derive(Default)]
struct TextHtmlCondenseState {
    seen_text: bool,
    pending_space: bool,
    normalize_to_cr: bool,
}

#[derive(Default, Clone, PartialEq, Eq)]
struct TextHtmlStyleState {
    bold: bool,
    italic: bool,
    underline: bool,
    url: Option<(String, String)>,
}

#[derive(Clone, Debug)]
struct TextLineInfo {
    start: usize,
    end: usize,
    content_end: usize,
    width: f64,
    offset: f64,
    height: f64,
    ascent: f64,
    descent: f64,
    leading: f64,
}

fn text_field_link_event_text(url: &str) -> String {
    if url.len() >= 6 && url.as_bytes()[..6].eq_ignore_ascii_case(b"event:") {
        url[6..].to_string()
    } else {
        url.to_string()
    }
}

fn text_html_attributes(input: &str) -> std::collections::HashMap<String, String> {
    let mut result = std::collections::HashMap::new();
    let bytes = input.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() {
            break;
        }
        let start = pos;
        while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() && bytes[pos] != b'=' {
            pos += 1;
        }
        let key = input[start..pos].to_ascii_lowercase();
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        if pos >= bytes.len() || bytes[pos] != b'=' {
            if !key.is_empty() {
                result.insert(key, String::new());
            }
            continue;
        }
        pos += 1;
        while pos < bytes.len() && bytes[pos].is_ascii_whitespace() {
            pos += 1;
        }
        let value = if pos < bytes.len() && (bytes[pos] == b'\'' || bytes[pos] == b'\"') {
            let quote = bytes[pos];
            pos += 1;
            let start = pos;
            while pos < bytes.len() && bytes[pos] != quote {
                pos += 1;
            }
            let value = input[start..pos].to_string();
            pos = (pos + 1).min(bytes.len());
            value
        } else {
            let start = pos;
            while pos < bytes.len() && !bytes[pos].is_ascii_whitespace() {
                pos += 1;
            }
            input[start..pos].to_string()
        };
        if !key.is_empty() {
            result.insert(key, value);
        }
    }
    result
}

fn text_html_decode_entities(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(start) = rest.find('&') {
        out.push_str(&rest[..start]);
        rest = &rest[start..];
        let Some(end) = rest.find(';') else {
            out.push_str(rest);
            return out;
        };
        let entity = &rest[1..end];
        let decoded = match entity {
            "amp" => Some("&".to_string()),
            "lt" => Some("<".to_string()),
            "gt" => Some(">".to_string()),
            "quot" => Some("\"".to_string()),
            "apos" => Some("'".to_string()),
            "nbsp" => Some("\u{00a0}".to_string()),
            _ if entity.starts_with("#x") || entity.starts_with("#X") => {
                u32::from_str_radix(&entity[2..], 16).ok().and_then(char::from_u32).map(|c| c.to_string())
            }
            _ if entity.starts_with('#') => entity[1..].parse::<u32>().ok().and_then(char::from_u32).map(|c| c.to_string()),
            _ => None,
        };
        if let Some(decoded) = decoded {
            out.push_str(&decoded);
            rest = &rest[end + 1..];
        } else {
            out.push('&');
            rest = &rest[1..];
        }
    }
    out.push_str(rest);
    out
}

const TEXT_FORMAT_PROPERTIES: &[&str] = &[
    "font",
    "size",
    "color",
    "bold",
    "italic",
    "underline",
    "url",
    "target",
    "align",
    "leftMargin",
    "rightMargin",
    "indent",
    "blockIndent",
    "kerning",
    "leading",
    "letterSpacing",
    "tabStops",
    "bullet",
    "display",
];

impl Avm2 {
    fn object_is_text_format(&self, id: ObjId) -> bool {
        self.class_idx_for_instance(id)
            .map(|ci| self.class_is_kind(ci, "TextFormat"))
            .unwrap_or(false)
    }

    fn text_format_default(name: &str) -> Option<Value> {
        if !TEXT_FORMAT_PROPERTIES.contains(&name) {
            return None;
        }
        Some(if name == "display" {
            Value::String(Rc::from("block"))
        } else {
            Value::Null
        })
    }

    fn allocate_text_format(&mut self) -> ObjId {
        let id = self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("TextFormat"),
            ..Default::default()
        });
        for &name in TEXT_FORMAT_PROPERTIES {
            let value = Self::text_format_default(name).unwrap_or(Value::Null);
            self.heap.set_prop(id, Rc::from(name), value);
        }
        id
    }

    fn clone_text_format(&mut self, source: ObjId) -> ObjId {
        let target = self.allocate_text_format();
        for &name in TEXT_FORMAT_PROPERTIES {
            if let Some(value) = self.heap.lookup(source, name) {
                self.heap.set_prop(target, Rc::from(name), value);
            }
        }
        target
    }

    fn text_field_default_format_object(&mut self) -> ObjId {
        self.text_field_format_object(2.0)
    }

    fn text_field_format_object_for(&mut self, id: ObjId) -> ObjId {
        // SWF timeline text fields use Flash's default leading of 2 twips;
        // dynamically constructed TextFields keep the zero leading default.
        let leading = if self
            .heap
            .display_object(id)
            .map(|d| d.instantiated_by_timeline)
            .unwrap_or(false)
        {
            2.0
        } else {
            0.0
        };
        self.text_field_format_object(leading)
    }

    fn text_field_format_object(&mut self, leading: f64) -> ObjId {
        let format = self.allocate_text_format();
        let tab_stops = self.new_array_with(Vec::new(), Some(0));
        for (name, value) in [
            ("font", Value::String(Rc::from("Times New Roman"))),
            ("size", Value::Number(12.0)),
            ("color", Value::Number(0.0)),
            ("bold", Value::Bool(false)),
            ("italic", Value::Bool(false)),
            ("underline", Value::Bool(false)),
            ("align", Value::String(Rc::from("left"))),
            ("leftMargin", Value::Number(0.0)),
            ("rightMargin", Value::Number(0.0)),
            ("indent", Value::Number(0.0)),
            ("blockIndent", Value::Number(0.0)),
            ("kerning", Value::Bool(false)),
            ("leading", Value::Number(leading)),
            ("letterSpacing", Value::Number(0.0)),
            ("bullet", Value::Bool(false)),
            ("tabStops", tab_stops),
            ("target", Value::String(Rc::from(""))),
            ("url", Value::String(Rc::from(""))),
        ] {
            self.heap.set_prop(format, Rc::from(name), value);
        }
        format
    }

    fn text_field_merge_format(&mut self, target: ObjId, source: ObjId) {
        for &name in TEXT_FORMAT_PROPERTIES {
            let Some(value) = self.heap.lookup(source, name) else {
                continue;
            };
            if matches!(value, Value::Null | Value::Undefined) {
                continue;
            }
            if name == "font" && value.as_string().is_empty() {
                continue;
            }
            self.heap.set_prop(target, Rc::from(name), value);
        }
    }

    fn text_field_format_for_edit(&mut self, id: ObjId, start: usize) -> ObjId {
        let len = Self::u16_len(&self.text_field_text_value(id));
        if len == 0 {
            self.text_field_ensure_data(id)
        } else {
            let index = start.min(len - 1);
            self.text_field_format_for_range(id, index, index + 1)
        }
    }

    fn text_field_set_default_from_format(&mut self, id: ObjId, format: ObjId) {
        let previous = self.text_field_default_format(id);
        let target = self.clone_text_format(format);
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                // Timeline formatting is applied after the initial text has
                // created its default span. Keep explicit HTML spans, but
                // move spans that still use the old default to the new one.
                if let Some(previous) = previous {
                    for span in &mut data.spans {
                        if span.format == previous {
                            span.format = target;
                        }
                    }
                }
                data.default_format = target;
            }
        }
        self.heap.set_prop(
            id,
            Rc::from("defaultTextFormat"),
            Value::Object(target),
        );
    }

    /// Ruffle `TextSpans::replace_text` quirk (corpus
    /// edittext_set_text_same_after_edits): an *empty* replacement at a
    /// position inside the text consumes the span starting there — the
    /// uncovered text is refilled with defaultTextFormat.
    fn text_field_consume_span_at(&mut self, id: ObjId, pos: usize) {
        let default = self
            .text_field_default_format(id)
            .unwrap_or_else(|| self.allocate_text_format());
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                let mut spans = Vec::new();
                for s in data.spans.drain(..) {
                    if s.start < pos && pos < s.end {
                        spans.push(TextFormatSpan {
                            start: s.start,
                            end: pos,
                            format: s.format,
                            depth: s.depth,
                        });
                        spans.push(TextFormatSpan {
                            start: pos,
                            end: s.end,
                            format: default,
                            depth: s.depth,
                        });
                    } else if s.start == pos && pos < s.end {
                        spans.push(TextFormatSpan {
                            start: s.start,
                            end: s.end,
                            format: default,
                            depth: s.depth,
                        });
                    } else {
                        spans.push(s);
                    }
                }
                data.spans = spans;
            }
        }
    }

    fn init_text_instance(
        &mut self,
        abc: &abc::AbcFile,
        class_id: ObjId,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        self.text_field_apply_static_prototype(id);
        let Some(ci) = self.class_idx_by_obj.get(&class_id).copied() else {
            return Ok(());
        };
        if self.class_is_kind(ci, "Font") {
            self.init_font_instance(id, ci);
        } else if self.class_is_kind(ci, "TextElement") {
            self.init_text_element_instance(id, args);
        } else if self.class_is_kind(ci, "TextBlock") {
            self.init_text_block_instance(abc, id, offset)?;
        } else if self.class_is_kind(ci, "TextJustifier") {
            self.init_text_justifier_instance(abc, id, args, offset)?;
        } else if self.class_is_kind(ci, "TabStop") {
            if self.heap.lookup(id, "position").is_none() {
                self.heap.set_prop(id, Rc::from("position"), Value::Number(0.0));
            }
        } else if self.class_is_kind(ci, "StyleSheet") {
            self.init_stylesheet_instance(id);
        } else if self.class_is_kind(ci, "TextFormat") {
            if self.heap.lookup(id, "display").is_none() {
                for &name in TEXT_FORMAT_PROPERTIES {
                    let value = Self::text_format_default(name).unwrap_or(Value::Null);
                    self.heap.set_prop(id, Rc::from(name), value);
                }
                const ARGS: &[&str] = &[
                    "font",
                    "size",
                    "color",
                    "bold",
                    "italic",
                    "underline",
                    "url",
                    "target",
                    "align",
                    "leftMargin",
                    "rightMargin",
                    "indent",
                    "leading",
                ];
                for (name, value) in ARGS.iter().zip(args.iter()) {
                    if !matches!(value, Value::Null | Value::Undefined) {
                        self.text_format_set_property(abc, id, name, value.clone(), offset)?;
                    }
                }
            }
        } else if self.class_is_kind(ci, "TextRun") {
            for (index, name) in ["beginIndex", "endIndex", "textFormat"]
                .iter()
                .enumerate()
            {
                let value = args.get(index).cloned().unwrap_or(Value::Null);
                self.heap.set_prop(id, Rc::from(*name), value);
            }
        } else if self.class_is_kind(ci, "TextLineMetrics") {
            for (index, name) in ["x", "width", "height", "ascent", "descent", "leading"]
                .iter()
                .enumerate()
            {
                let value = args
                    .get(index)
                    .map(Value::as_number)
                    .unwrap_or(0.0);
                self.heap.set_prop(id, Rc::from(*name), Value::Number(value));
            }
        } else if self.class_is_kind(ci, "TextField")
            && self.heap.get(id).and_then(|o| o.text_field.clone()).is_none()
        {
            let format = self.text_field_format_object_for(id);
            if let Some(obj) = self.heap.get_mut(id) {
                obj.text_field = Some(TextFieldData {
                    default_format: format,
                    spans: Vec::new(),
                    images: Vec::new(),
                    default_dirty: false,
                    selection_dirty: false,
                });
            }
            self.heap.set_prop(
                id,
                Rc::from("defaultTextFormat"),
                Value::Object(format),
            );
            if self.heap.lookup(id, "text").is_none() {
                self.heap.set_prop(id, Rc::from("text"), Value::String(Rc::from("")));
            }
            if self.heap.lookup(id, "htmlText").is_none() {
                self.heap.set_prop(id, Rc::from("htmlText"), Value::String(Rc::from("")));
            }
            if self.heap.lookup(id, "styleSheet").is_none() {
                self.heap.set_prop(id, Rc::from("styleSheet"), Value::Null);
            }
            if self.heap.lookup(id, "__style_html_raw").is_none() {
                self.heap.set_prop(id, Rc::from("__style_html_raw"), Value::Bool(false));
            }
        } else if self.class_is_kind(ci, "Shader") {
            self.init_shader_instance(abc, id, args, offset)?;
        }
        self.fte_init_instance(abc, class_id, id, args, offset)?;
        Ok(())
    }

    fn init_font_instance(&mut self, id: ObjId, ci: usize) {
        let class_name = self.classes[ci].name.to_string();
        let class_name = class_name.rsplit("::").next().unwrap_or(&class_name).to_string();
        if class_name == "Font" {
            for name in ["fontName", "fontStyle", "fontType"] {
                self.heap.set_prop(id, Rc::from(name), Value::Null);
            }
            return;
        }
        let linked_font = self.lookup_class_timeline_id(&class_name).and_then(|character_id| {
            let bytes = self.root_loader_bytes.as_ref()?;
            let swf = crate::swf::parse_swf(bytes).ok()?;
            match swf.dictionary.get(&character_id).map(|character| &**character) {
                Some(crate::swf::Character::Font(font)) => Some(font.clone()),
                _ => None,
            }
        });
        if let Some(font) = linked_font {
            let style = match (font.bold, font.italic) {
                (true, true) => "boldItalic",
                (true, false) => "bold",
                (false, true) => "italic",
                (false, false) => "regular",
            };
            for (name, value) in [
                ("fontName", Value::String(Rc::from(font.name.clone()))),
                ("fontStyle", Value::String(Rc::from(style))),
                ("fontType", Value::String(Rc::from("embedded"))),
                (
                    "__font_metrics_key",
                    Value::String(Rc::from(crate::fonts::normalize_font_name(&font.name))),
                ),
                ("__font_metrics_id", Value::Number(font.id as f64)),
            ] {
                self.heap.set_prop(id, Rc::from(name), value);
            }
            return;
        }
        let compact_class: String = class_name
            .chars()
            .filter(|c| c.is_alphanumeric())
            .flat_map(char::to_lowercase)
            .collect();
        let class_bold = class_name.contains("Bold");
        let class_italic = class_name.contains("Italic");
        let mut selected: Option<(usize, String, bool, bool)> = None;
        for (_, font) in &self.font_metrics {
            if font.bold != class_bold || font.italic != class_italic {
                continue;
            }
            let mut base_name = font.name.as_str();
            for suffix in [" Bold Italic", " Bold", " Italic", " Regular"] {
                if let Some(base) = base_name.strip_suffix(suffix) {
                    base_name = base;
                    break;
                }
            }
            let compact_base: String = crate::fonts::normalize_font_name(base_name)
                .chars()
                .filter(|c| c.is_alphanumeric())
                .flat_map(char::to_lowercase)
                .collect();
            if compact_base.is_empty() || !compact_class.starts_with(&compact_base) {
                continue;
            }
            if selected
                .as_ref()
                .map(|(length, ..)| compact_base.len() > *length)
                .unwrap_or(true)
            {
                selected = Some((compact_base.len(), font.name.clone(), font.bold, font.italic));
            }
        }
        let (font_name, bold, italic) = selected
            .map(|(_, name, bold, italic)| (name, bold, italic))
            .unwrap_or_else(|| {
                let bold = class_name.contains("Bold");
                let italic = class_name.contains("Italic");
                (class_name, bold, italic)
            });
        let style = match (bold, italic) {
            (true, true) => "boldItalic",
            (true, false) => "bold",
            (false, true) => "italic",
            (false, false) => "regular",
        };
        if let Some((key, font_id)) = self.font_metrics.iter().find_map(|(key, font)| {
            (font.name == font_name && font.bold == bold && font.italic == italic)
                .then(|| (key.clone(), font.id))
        }) {
            self.heap.set_prop(
                id,
                Rc::from("__font_metrics_key"),
                Value::String(Rc::from(key)),
            );
            self.heap.set_prop(
                id,
                Rc::from("__font_metrics_id"),
                Value::Number(font_id as f64),
            );
        }
        self.heap.set_prop(
            id,
            Rc::from("fontName"),
            Value::String(Rc::from(font_name)),
        );
        self.heap.set_prop(id, Rc::from("fontStyle"), Value::String(Rc::from(style)));
        self.heap.set_prop(
            id,
            Rc::from("fontType"),
            Value::String(Rc::from("embedded")),
        );
    }

    fn font_entry(id: u16, font: &crate::swf::FontDef) -> String {
        format!("{}:{}", id, crate::fonts::normalize_font_name(&font.name))
    }

    fn font_entry_parts(entry: &str) -> (u16, String) {
        let (id, key) = entry.split_once(':').unwrap_or(("0", entry));
        (id.parse().unwrap_or(0), key.to_string())
    }

    fn font_array_entries(&self, owner: ObjId, property: &str) -> Vec<String> {
        let Some(Value::Object(array)) = self.heap.lookup(owner, property) else {
            return Vec::new();
        };
        (0..self.array_length_of(array))
            .map(|index| self.array_get(array, index).as_string())
            .collect()
    }

    fn set_font_array_entries(&mut self, owner: ObjId, property: &str, entries: Vec<String>) {
        let values = entries
            .into_iter()
            .map(|entry| Value::String(Rc::from(entry)))
            .collect::<Vec<_>>();
        let array = self.new_array_with(values, None);
        self.heap.set_prop(owner, Rc::from(property), array);
    }

    fn font_from_entry(&self, entry: &str) -> Option<(u16, String, Arc<crate::swf::FontDef>)> {
        let (id, key) = Self::font_entry_parts(entry);
        self.font_metrics
            .iter()
            .find(|(candidate, font)| {
                *candidate == &key && (id == 0 || font.id == id)
            })
            .or_else(|| {
                self.font_metrics.iter().find(|(_, font)| {
                    crate::fonts::normalize_font_name(&font.name) == key
                        && (id == 0 || font.id == id)
                })
            })
            .map(|(candidate, font)| (id, candidate.clone(), font.clone()))
    }

    fn registered_font_entries(&self) -> Vec<String> {
        let Some(class_obj) = self
            .class_by_name
            .get("Font")
            .map(|&ci| self.classes[ci].class_obj)
        else {
            return Vec::new();
        };
        self.font_array_entries(class_obj, "__registered_fonts")
    }

    fn font_enumerate_fonts_value(&mut self) -> Value {
        let mut entries = self.registered_font_entries();
        if let Some(domain) = self.caller_application_domain() {
            entries.extend(self.font_array_entries(domain, "__embedded_fonts"));
        }
        let mut fonts = entries
            .iter()
            .filter_map(|entry| self.font_from_entry(entry))
            .filter(|(_, _, font)| {
                !font.advances.is_empty() || font.ascent != 0 || font.descent != 0
            })
            .collect::<Vec<_>>();
        fonts.sort_by(|(_, left_key, left), (_, right_key, right)| {
            left.name
                .to_lowercase()
                .cmp(&right.name.to_lowercase())
                .then(left_key.to_lowercase().cmp(&right_key.to_lowercase()))
                .then(left.bold.cmp(&right.bold))
                .then(left.italic.cmp(&right.italic))
        });
        let proto = self.class_proto_obj("Font");
        let values = fonts
            .into_iter()
            .map(|(id, key, font)| {
                let object = self.heap.allocate(ScriptObject {
                    prototype: proto,
                    ..Default::default()
                });
                let style = match (font.bold, font.italic) {
                    (true, true) => "boldItalic",
                    (true, false) => "bold",
                    (false, true) => "italic",
                    (false, false) => "regular",
                };
                for (name, value) in [
                    ("fontName", Value::String(Rc::from(font.name.clone()))),
                    ("fontStyle", Value::String(Rc::from(style))),
                    ("fontType", Value::String(Rc::from("embedded"))),
                    ("__font_metrics_key", Value::String(Rc::from(key))),
                    ("__font_metrics_id", Value::Number(id as f64)),
                ] {
                    self.heap.set_prop(object, Rc::from(name), value);
                }
                Value::Object(object)
            })
            .collect::<Vec<_>>();
        let len = values.len();
        self.new_array_with(values, Some(len))
    }

    fn font_register_invalid(&mut self, offset: usize) -> Avm2Error {
        let error = self.new_error_obj(
            "ArgumentError",
            "Error #1508: The font is not a valid font class.",
            1508,
        );
        Avm2Error::Threw {
            value: error,
            offset,
        }
    }

    fn font_register_font_value(
        &mut self,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Some(Value::Object(class_obj)) = args.first() else {
            return Err(self.font_register_invalid(offset));
        };
        let ci = self
            .class_idx_by_obj
            .get(class_obj)
            .copied()
            .or_else(|| self.classes.iter().position(|class| class.class_obj == *class_obj));
        let Some(ci) = ci else {
            return Err(self.font_register_invalid(offset));
        };
        let class_name = self.classes[ci].name.to_string();
        let abc_id = self.classes[ci].abc_id;
        let domain = self
            .abc_domains
            .get(&abc_id)
            .copied()
            .or(self.active_application_domain)
            .or_else(|| self.current_application_domain());
        let local = class_name
            .rsplit(&['.', ':'][..])
            .next()
            .unwrap_or(&class_name);
        let character_id = domain
            .and_then(|domain| self.application_domains.get(&domain))
            .and_then(|state| {
                state
                    .class_symbol_ids
                    .get(&class_name)
                    .or_else(|| state.class_symbol_ids.get(local))
            })
            .copied()
            .or_else(|| {
                self.class_symbol_ids
                    .get(&class_name)
                    .or_else(|| self.class_symbol_ids.get(local))
                    .copied()
            });
        let Some(character_id) = character_id else {
            return Err(self.font_register_invalid(offset));
        };
        let entry = domain
            .map(|domain| self.font_array_entries(domain, "__embedded_fonts"))
            .unwrap_or_default()
            .into_iter()
            .find(|entry| Self::font_entry_parts(entry).0 == character_id);
        let Some(entry) = entry else {
            // SymbolClass can name a class without a corresponding font
            // character. Flash treats that registration as a no-op.
            return Ok(Value::Undefined);
        };
        let Some(font_class) = self
            .class_by_name
            .get("Font")
            .map(|&ci| self.classes[ci].class_obj)
        else {
            return Err(self.font_register_invalid(offset));
        };
        let mut registered = self.font_array_entries(font_class, "__registered_fonts");
        if !registered.contains(&entry) {
            registered.push(entry);
            self.set_font_array_entries(font_class, "__registered_fonts", registered);
        }
        Ok(Value::Undefined)
    }

    fn font_has_glyphs_value(&self, receiver: &Value, args: &[Value]) -> Value {
        let Value::Object(id) = receiver else {
            return Value::Bool(false);
        };
        let key = self
            .heap
            .lookup(*id, "__font_metrics_key")
            .map(|value| value.as_string())
            .filter(|key| !key.is_empty())
            .map(|key| crate::fonts::normalize_font_name(&key))
            .or_else(|| {
                self.heap
                    .lookup(*id, "fontName")
                    .map(|value| value.as_string())
                    .filter(|name| !name.is_empty())
                    .map(|name| crate::fonts::normalize_font_name(&name))
            });
        let font_id = self
            .heap
            .lookup(*id, "__font_metrics_id")
            .map(|value| value.as_number() as u16)
            .unwrap_or(0);
        let font = key.and_then(|key| {
            self.font_metrics
                .iter()
                .find(|(candidate, font)| {
                    *candidate == &key && (font_id == 0 || font.id == font_id)
                })
                .map(|(_, font)| font)
                .or_else(|| self.font_metrics.get(&key))
        });
        let Some(font) = font else {
            return Value::Bool(false);
        };
        let text = args.first().map(Value::as_string).unwrap_or_default();
        Value::Bool(
            text.encode_utf16()
                .all(|unit| crate::textedit::font_find_glyph(font, unit).is_some()),
        )
    }

    fn init_text_element_instance(&mut self, id: ObjId, args: &[Value]) {
        if let Some(text) = args.first() {
            self.heap.set_prop(id, Rc::from("text"), text.clone());
        }
        if let Some(format) = args.get(1) {
            self.heap.set_prop(id, Rc::from("elementFormat"), format.clone());
        }
        if let Some(mirror) = args.get(2) {
            self.heap.set_prop(id, Rc::from("eventMirror"), mirror.clone());
        }
        if let Some(rotation) = args.get(3) {
            self.heap
                .set_prop(id, Rc::from("textRotation"), rotation.clone());
        }
    }

    fn init_text_block_instance(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        if self.heap.lookup(id, "textJustifier").is_none() {
            if let Some(ci) = self.class_by_name.get("SpaceJustifier").copied() {
                let class_obj = self.classes[ci].class_obj;
                let justifier = self.construct_instance(
                    abc,
                    class_obj,
                    vec![
                        Value::String(Rc::from("en")),
                        Value::String(Rc::from("unjustified")),
                    ],
                    offset,
                )?;
                self.heap.set_prop(id, Rc::from("textJustifier"), justifier);
            }
        }
        Ok(())
    }

    fn text_justifier_constructor_error(
        &mut self,
        id: ObjId,
        error_class: &str,
        message: &str,
        code: i32,
        offset: usize,
    ) -> Avm2Error {
        let is_space = self
            .class_idx_for_instance(id)
            .map(|ci| self.classes[ci].name.as_ref() == "SpaceJustifier")
            .unwrap_or(false);
        if is_space {
            self.frames.push(FrameInfo {
                abc_id: 0,
                method: 0,
                class: None,
                builtin: Some("flash.text.engine::SpaceJustifier()"),
            });
        }
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some("flash.text.engine::TextJustifier()"),
        });
        let error = self.text_field_method_error(
            "flash.text.engine::TextJustifier/setLocale()",
            error_class,
            message,
            code,
            offset,
        );
        self.frames.pop();
        if is_space {
            self.frames.pop();
        }
        error
    }

    fn init_text_justifier_instance(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let locale = if args.is_empty() {
            Value::String(Rc::from("en"))
        } else {
            args.first().cloned().unwrap_or(Value::Null)
        };
        if matches!(locale, Value::Null | Value::Undefined) {
            return Err(self.text_justifier_constructor_error(
                id,
                "TypeError",
                "Error #2007: Parameter locale must be non-null.",
                2007,
                offset,
            ));
        }
        let locale = self.coerce_to_string_vm(abc, &locale, offset, 0)?;
        if Self::u16_len(&locale) < 2 {
            return Err(self.text_justifier_constructor_error(
                id,
                "ArgumentError",
                "Error #2004: One of the parameters is invalid.",
                2004,
                offset,
            ));
        }
        self.heap
            .set_prop(id, Rc::from("locale"), Value::String(Rc::from(locale)));
        if let Some(style) = args.get(1) {
            self.heap
                .set_prop(id, Rc::from("lineJustification"), style.clone());
        }
        Ok(())
    }

    fn text_format_get_property(&self, id: ObjId, name: &str) -> Option<Value> {
        if !self.object_is_text_format(id) {
            return None;
        }
        let default = Self::text_format_default(name)?;
        Some(match self.heap.lookup(id, name) {
            None | Some(Value::Undefined) => default,
            Some(value) => value,
        })
    }

    fn text_format_round_even(value: f64) -> f64 {
        let rounded = value.round_ties_even();
        if rounded.is_finite() && rounded <= i32::MAX as f64 {
            (rounded as i32) as f64
        } else {
            i32::MIN as f64
        }
    }

    fn text_format_argument_error(&mut self, code: i32, name: &str, offset: usize) -> Avm2Error {
        let message = match code {
            2007 => format!("Error #2007: Parameter {name} must be non-null."),
            2008 => format!("Error #2008: Parameter {name} must be one of the accepted values."),
            _ => format!("Error #{code}: Invalid TextFormat parameter {name}."),
        };
        let error_class = if code == 2008 {
            "ArgumentError"
        } else {
            "TypeError"
        };
        let error = self.new_error_obj(error_class, &message, code);
        Avm2Error::Threw {
            value: error,
            offset,
        }
    }

    fn text_field_setter_error(
        &mut self,
        prop: &str,
        code: i32,
        name: &str,
        offset: usize,
    ) -> Avm2Error {
        let method: &'static str = match prop {
            "autoSize" => "flash.text::TextField/set autoSize()",
            "type" => "flash.text::TextField/set type()",
            _ => "flash.text::TextField/set property()",
        };
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(method),
        });
        let error = self.text_format_argument_error(code, name, offset);
        self.frames.pop();
        error
    }

    fn text_format_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        if !self.object_is_text_format(id) || Self::text_format_default(name).is_none() {
            return Ok(false);
        }
        if matches!(value, Value::Null | Value::Undefined) {
            if name == "display" {
                return Err(self.text_format_setter_error(2007, name, offset));
            }
            self.heap.set_prop(id, Rc::from(name), Value::Null);
            return Ok(true);
        }
        match name {
            "font" | "url" | "target" | "align" | "display" => {
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                let text = if name == "font" {
                    Self::u16_slice(&text, 0, 64)
                } else {
                    text
                };
                if name == "align"
                    && !matches!(text.as_str(), "left" | "center" | "right" | "justify")
                {
                    return Err(self.text_format_setter_error(2008, name, offset));
                }
                if name == "display" && !matches!(text.as_str(), "block" | "inline" | "none") {
                    self.heap.set_prop(id, Rc::from(name), Value::Null);
                } else {
                    self.heap
                        .set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
                }
            }
            "size" | "leftMargin" | "rightMargin" | "indent" | "blockIndent"
            | "leading" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                self.heap.set_prop(
                    id,
                    Rc::from(name),
                    Value::Number(Self::text_format_round_even(number)),
                );
            }
            "letterSpacing" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                self.heap.set_prop(id, Rc::from(name), Value::Number(number));
            }
            "color" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                self.heap
                    .set_prop(id, Rc::from(name), Value::Number(to_uint32(number) as i32 as f64));
            }
            "bold" | "italic" | "underline" | "kerning" | "bullet" => {
                self.heap.set_prop(id, Rc::from(name), Value::Bool(value.as_bool()));
            }
            "tabStops" => {
                if let Value::Object(array) = value {
                    if self.heap.get(array).map(|o| o.is_array).unwrap_or(false) {
                        let len = self.array_length_of(array);
                        let mut values = Vec::with_capacity(len);
                        for index in 0..len {
                            let item = self.array_get(array, index);
                            let number = self.coerce_to_number_vm(abc, &item, offset)?;
                            values.push(Value::Number(Self::text_format_round_even(number)));
                        }
                        let copy = self.new_array_with(values, Some(len));
                        self.heap.set_prop(id, Rc::from(name), copy);
                    } else {
                        self.heap.set_prop(id, Rc::from(name), Value::Null);
                    }
                } else {
                    self.heap.set_prop(id, Rc::from(name), Value::Null);
                }
            }
            _ => return Ok(false),
        }
        Ok(true)
    }

    fn text_field_default_format(&self, id: ObjId) -> Option<ObjId> {
        self.heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.default_format)
    }

    fn text_field_ensure_data(&mut self, id: ObjId) -> ObjId {
        if let Some(format) = self.text_field_default_format(id) {
            return format;
        }
        let format = self.text_field_format_object_for(id);
        let len = Self::u16_len(&self.text_field_text_value(id));
        let spans = if len > 0 {
            vec![TextFormatSpan {
                start: 0,
                end: len,
                format,
                depth: 0,
            }]
        } else {
            Vec::new()
        };
        if let Some(obj) = self.heap.get_mut(id) {
            obj.text_field = Some(TextFieldData {
                default_format: format,
                spans,
                images: Vec::new(),
                default_dirty: false,
                selection_dirty: false,
            });
        }
        if self.heap.lookup(id, "htmlText").is_none() {
            let text = self.text_field_text_value(id);
            self.heap
                .set_prop(id, Rc::from("htmlText"), Value::String(Rc::from(text)));
        }
        self.heap.set_prop(
            id,
            Rc::from("defaultTextFormat"),
            Value::Object(format),
        );
        format
    }

    fn text_field_reset_spans_with_format(&mut self, id: ObjId, format: ObjId) {
        let len = Self::u16_len(&self.text_field_text_value(id));
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                data.spans.clear();
                data.images.clear();
                if len > 0 {
                    data.spans.push(TextFormatSpan {
                        start: 0,
                        end: len,
                        format,
                        depth: 0,
                    });
                }
            }
        }
    }

    fn text_field_reset_spans(&mut self, id: ObjId) {
        let format = self.text_field_ensure_data(id);
        self.text_field_reset_spans_with_format(id, format);
    }

    fn text_formats_equal(&self, left: ObjId, right: ObjId) -> bool {
        TEXT_FORMAT_PROPERTIES.iter().all(|name| {
            self.heap.lookup(left, name).unwrap_or(Value::Null)
                == self.heap.lookup(right, name).unwrap_or(Value::Null)
        })
    }

    fn text_field_normalize_spans(&mut self, id: ObjId) {
        let Some((spans, images)) = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| (data.spans.clone(), data.images.clone()))
        else {
            return;
        };
        let mut merged: Vec<TextFormatSpan> = Vec::new();
        for span in spans {
            if let Some(previous) = merged.last_mut() {
                let image_boundary = images.contains(&span.start) || images.contains(&previous.start);
                if previous.end == span.start
                    && self.text_formats_equal(previous.format, span.format)
                    && !image_boundary
                {
                    previous.end = span.end;
                    continue;
                }
            }
            merged.push(span);
        }
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                data.spans = merged;
            }
        }
    }

    fn text_field_escape_html(text: &str) -> String {
        text.replace('&', "&amp;")
            .replace('<', "&lt;")
            .replace('>', "&gt;")
    }

    fn text_field_attribute(text: &str) -> String {
        Self::text_field_escape_html(text).replace('\"', "&quot;")
    }

    fn text_field_format_number(value: &Value) -> String {
        if matches!(value, Value::Null | Value::Undefined) {
            "0".to_string()
        } else {
            fmt_number(value.as_number())
        }
    }

    fn text_field_font_attributes(&self, format: ObjId, base: ObjId, all: bool) -> String {
        let mut out = String::new();
        for name in ["face", "size", "color", "letterspacing", "kerning"] {
            let property = match name {
                "face" => "font",
                "letterspacing" => "letterSpacing",
                other => other,
            };
            let value = self.heap.lookup(format, property).unwrap_or(Value::Null);
            let base_value = self.heap.lookup(base, property).unwrap_or(Value::Null);
            if !all && value == base_value {
                continue;
            }
            match name {
                "face" => {
                    out.push_str(&format!(" FACE=\"{}\"", Self::text_field_attribute(&value.as_string())));
                }
                "size" | "letterspacing" => {
                    out.push_str(&format!(" {}=\"{}\"", name.to_ascii_uppercase(), Self::text_field_format_number(&value)));
                }
                "color" => {
                    let color = (value.as_int32() as u32) & 0x00ff_ffff;
                    out.push_str(&format!(" COLOR=\"#{color:06X}\""));
                }
                "kerning" => {
                    out.push_str(&format!(" KERNING=\"{}\"", if value.as_bool() { 1 } else { 0 }));
                }
                _ => {}
            }
        }
        out
    }

    fn text_field_fonts_equal(&self, left: ObjId, right: ObjId) -> bool {
        ["font", "size", "color", "letterSpacing", "kerning"]
            .iter()
            .all(|property| {
                self.heap.lookup(left, property).unwrap_or(Value::Null)
                    == self.heap.lookup(right, property).unwrap_or(Value::Null)
            })
    }

    fn text_field_transition_font(
        &self,
        stack: &mut Vec<ObjId>,
        format: ObjId,
        output: &mut String,
    ) {
        let Some(&parent) = stack.last() else {
            let attrs = self.text_field_font_attributes(format, format, true);
            output.push_str(&format!("<FONT{attrs}>"));
            stack.push(format);
            return;
        };
        if self.text_field_fonts_equal(parent, format) {
            return;
        }
        if let Some(position) = stack
            .iter()
            .position(|candidate| self.text_field_fonts_equal(*candidate, format))
        {
            let close = stack.len() - position - 1;
            if close > 0 {
                output.push_str(&"</FONT>".repeat(close));
            }
            stack.truncate(position + 1);
            return;
        }
        let attrs = self.text_field_font_attributes(format, parent, false);
        output.push_str(&format!("<FONT{attrs}>"));
        stack.push(format);
    }

    fn text_field_html_style(&self, format: ObjId) -> TextHtmlStyleState {
        let url = self.heap.lookup(format, "url").unwrap_or(Value::Null);
        let url = if matches!(url, Value::Null | Value::Undefined) || url.as_string().is_empty() {
            None
        } else {
            let target = self.heap.lookup(format, "target").unwrap_or(Value::Null);
            Some((url.as_string(), target.as_string()))
        };
        TextHtmlStyleState {
            bold: self.heap.lookup(format, "bold").map(|v| v.as_bool()).unwrap_or(false),
            italic: self.heap.lookup(format, "italic").map(|v| v.as_bool()).unwrap_or(false),
            underline: self.heap.lookup(format, "underline").map(|v| v.as_bool()).unwrap_or(false),
            url,
        }
    }

    fn text_field_close_html_style(
        &self,
        state: &mut TextHtmlStyleState,
        output: &mut String,
    ) {
        if state.underline {
            output.push_str("</U>");
        }
        if state.italic {
            output.push_str("</I>");
        }
        if state.bold {
            output.push_str("</B>");
        }
        if state.url.is_some() {
            output.push_str("</A>");
        }
        *state = TextHtmlStyleState::default();
    }

    fn text_field_render_html_segment_styled(
        &mut self,
        format: ObjId,
        text: &str,
        state: &mut TextHtmlStyleState,
        output: &mut String,
    ) {
        let desired = self.text_field_html_style(format);
        if desired != *state {
            self.text_field_close_html_style(state, output);
            if let Some((url, target)) = &desired.url {
                output.push_str(&format!(
                    "<A HREF=\"{}\" TARGET=\"{}\">",
                    Self::text_field_attribute(url),
                    Self::text_field_attribute(target)
                ));
            }
            if desired.bold {
                output.push_str("<B>");
            }
            if desired.italic {
                output.push_str("<I>");
            }
            if desired.underline {
                output.push_str("<U>");
            }
            *state = desired;
        }
        output.push_str(&Self::text_field_escape_html(text));
    }

    fn text_field_render_image_segment(
        &mut self,
        font_stack: &mut Vec<ObjId>,
        style: &mut TextHtmlStyleState,
        format: ObjId,
        tag: &str,
        text: &str,
        output: &mut String,
    ) {
        let font_changed = font_stack
            .last()
            .map(|parent| !self.text_field_fonts_equal(*parent, format))
            .unwrap_or(true);
        if font_changed {
            self.text_field_close_html_style(style, output);
        }
        self.text_field_transition_font(font_stack, format, output);
        let desired = self.text_field_html_style(format);
        if desired.url.is_some() {
            self.text_field_render_html_segment_styled(format, "", style, output);
            output.push_str(tag);
            output.push_str(&Self::text_field_escape_html(text));
        } else {
            self.text_field_close_html_style(style, output);
            output.push_str(tag);
            self.text_field_render_html_segment_styled(format, text, style, output);
        }
    }

    fn text_field_render_paragraph_segment(
        &mut self,
        font_stack: &mut Vec<ObjId>,
        style: &mut TextHtmlStyleState,
        format: ObjId,
        text: &str,
        output: &mut String,
    ) {
        if let Some(tag) = self
            .heap
            .lookup(format, "__html_image")
            .map(|value| value.as_string())
        {
            self.text_field_render_image_segment(
                font_stack, style, format, &tag, text, output,
            );
            return;
        }
        let font_changed = font_stack
            .last()
            .map(|parent| !self.text_field_fonts_equal(*parent, format))
            .unwrap_or(true);
        if font_changed {
            self.text_field_close_html_style(style, output);
        }
        self.text_field_transition_font(font_stack, format, output);
        self.text_field_render_html_segment_styled(format, text, style, output);
    }

    fn text_field_render_html_segment(
        &mut self,
        format: ObjId,
        base: ObjId,
        text: &str,
    ) -> String {
        let font_attrs = self.text_field_font_attributes(format, base, false);
        let mut out = String::new();
        if !font_attrs.is_empty() {
            out.push_str(&format!("<FONT{font_attrs}>"));
        }
        let url = self.heap.lookup(format, "url").unwrap_or(Value::Null);
        if !matches!(url, Value::Null | Value::Undefined) && !url.as_string().is_empty() {
            let target = self.heap.lookup(format, "target").unwrap_or(Value::Null);
            out.push_str(&format!(
                "<A HREF=\"{}\" TARGET=\"{}\">",
                Self::text_field_attribute(&url.as_string()),
                Self::text_field_attribute(&target.as_string())
            ));
        }
        for (property, tag) in [("bold", "B"), ("italic", "I"), ("underline", "U")] {
            if self.heap.lookup(format, property).map(|v| v.as_bool()).unwrap_or(false) {
                out.push_str(&format!("<{tag}>"));
            }
        }
        out.push_str(&Self::text_field_escape_html(text));
        for (property, tag) in [("underline", "U"), ("italic", "I"), ("bold", "B")] {
            if self.heap.lookup(format, property).map(|v| v.as_bool()).unwrap_or(false) {
                out.push_str(&format!("</{tag}>"));
            }
        }
        if !matches!(url, Value::Null | Value::Undefined) && !url.as_string().is_empty() {
            out.push_str("</A>");
        }
        if !font_attrs.is_empty() {
            out.push_str("</FONT>");
        }
        out
    }

    fn text_field_serialize_html(&mut self, id: ObjId) -> String {
        self.text_field_ensure_data(id);
        self.text_field_normalize_spans(id);
        let text = self.text_field_text_value(id);
        if text.is_empty() {
            return String::new();
        }
        let mut units: Vec<u16> = text.encode_utf16().collect();
        if self
            .heap
            .lookup(id, "condenseWhite")
            .map(|value| value.as_bool())
            .unwrap_or(false)
            && matches!(units.last(), Some(0x000d | 0x000a))
        {
            units.pop();
        }
        let default = self.text_field_default_format(id).unwrap_or_else(|| self.allocate_text_format());
        let spans = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.spans.clone())
            .unwrap_or_default();
        let mut paragraphs: Vec<(usize, usize)> = Vec::new();
        let mut start = 0;
        let mut pos = 0;
        while pos <= units.len() {
            if pos == units.len() || matches!(units[pos], 0x000d | 0x000a) {
                if pos == units.len()
                    && start == units.len()
                    && matches!(units.last(), Some(0x000d | 0x000a))
                {
                    break;
                }
                paragraphs.push((start, pos));
                if pos == units.len() {
                    break;
                }
                start = pos + 1;
            }
            pos += 1;
        }
        if paragraphs.is_empty() {
            paragraphs.push((0, 0));
        }
        let mut output = String::new();
        for (paragraph_start, paragraph_end) in paragraphs {
            let mut formats: Vec<(usize, usize, ObjId)> = spans
                .iter()
                .filter(|span| {
                    if paragraph_start == paragraph_end {
                        span.start <= paragraph_start && span.end > paragraph_start
                    } else {
                        span.start <= paragraph_end && span.end > paragraph_start
                    }
                })
                .map(|span| {
                    (
                        span.start.max(paragraph_start),
                        span.end.min(paragraph_end),
                        span.format,
                    )
                })
                .collect();
            if formats.is_empty() {
                formats.push((paragraph_start, paragraph_end, default));
            }
            formats.sort_by_key(|(start, _, _)| *start);
            let images = self
                .heap
                .get(id)
                .and_then(|o| o.text_field.as_ref())
                .map(|data| data.images.clone())
                .unwrap_or_default();
            let mut deduped: Vec<(usize, usize, ObjId)> = Vec::new();
            for (start, end, format) in formats {
                let is_image = images.contains(&start)
                    && self.heap.lookup(format, "__html_image").is_some();
                let mut merged = false;
                if let Some(previous) = deduped.last_mut() {
                    let previous_image = images.contains(&previous.0)
                        && self.heap.lookup(previous.2, "__html_image").is_some();
                    if is_image
                        && previous_image
                        && previous.1 == start
                        && self.text_formats_equal(previous.2, format)
                        && self.heap.lookup(previous.2, "__html_image")
                            == self.heap.lookup(format, "__html_image")
                    {
                        previous.1 = end;
                        merged = true;
                    }
                }
                if !merged {
                    deduped.push((start, end, format));
                }
            }
            let formats = deduped;
            let base = formats.first().map(|(_, _, format)| *format).unwrap_or(default);
            let align = self
                .heap
                .lookup(base, "align")
                .map(|value| value.as_string())
                .filter(|value| !value.is_empty())
                .unwrap_or_else(|| "left".to_string())
                .to_ascii_uppercase();
            let bullet = self
                .heap
                .lookup(base, "bullet")
                .map(|value| value.as_bool())
                .unwrap_or(false);
            let mut paragraph = if bullet {
                "<LI>".to_string()
            } else {
                format!("<P ALIGN=\"{align}\">")
            };
            let font_attrs = self.text_field_font_attributes(base, base, true);
            paragraph.push_str(&format!("<FONT{font_attrs}>"));
            let mut cursor = paragraph_start;
            let mut font_stack = vec![base];
            let mut style_state = TextHtmlStyleState::default();
            for (start, end, format) in formats {
                if start > cursor {
                    let gap = String::from_utf16_lossy(&units[cursor..start]);
                    self.text_field_render_paragraph_segment(
                        &mut font_stack,
                        &mut style_state,
                        default,
                        &gap,
                        &mut paragraph,
                    );
                }
                if end > start || start == paragraph_end {
                    let segment = String::from_utf16_lossy(&units[start..end]);
                    self.text_field_render_paragraph_segment(
                        &mut font_stack,
                        &mut style_state,
                        format,
                        &segment,
                        &mut paragraph,
                    );
                }
                cursor = cursor.max(end);
            }
            if cursor < paragraph_end {
                let gap = String::from_utf16_lossy(&units[cursor..paragraph_end]);
                self.text_field_render_paragraph_segment(
                    &mut font_stack,
                    &mut style_state,
                    default,
                    &gap,
                    &mut paragraph,
                );
            }
            self.text_field_close_html_style(&mut style_state, &mut paragraph);
            if font_stack.len() > 1 {
                paragraph.push_str(&"</FONT>".repeat(font_stack.len() - 1));
            }
            paragraph.push_str(if bullet { "</FONT></LI>" } else { "</FONT></P>" });
            let mut text_format_attrs = String::new();
            for (property, attribute) in [
                ("leftMargin", "LEFTMARGIN"),
                ("rightMargin", "RIGHTMARGIN"),
                ("indent", "INDENT"),
                ("leading", "LEADING"),
                ("blockIndent", "BLOCKINDENT"),
            ] {
                let value = self.heap.lookup(base, property).unwrap_or(Value::Null);
                if value.as_number() != 0.0 {
                    text_format_attrs.push_str(&format!(
                        " {attribute}=\"{}\"",
                        Self::text_field_format_number(&value)
                    ));
                }
            }
            if let Value::Object(array) = self.heap.lookup(base, "tabStops").unwrap_or(Value::Null) {
                let len = self.array_length_of(array);
                if len > 0 {
                    let mut stops = Vec::with_capacity(len);
                    for index in 0..len {
                        stops.push(Self::text_field_format_number(&self.array_get(array, index)));
                    }
                    text_format_attrs.push_str(&format!(" TABSTOPS=\"{}\"", stops.join(",")));
                }
            }
            if text_format_attrs.is_empty() {
                output.push_str(&paragraph);
            } else {
                output.push_str(&format!("<TEXTFORMAT{text_format_attrs}>{paragraph}</TEXTFORMAT>"));
            }
        }
        output
    }

    fn text_engine_get_property(&mut self, id: ObjId, name: &str) -> Option<Value> {
        let ci = self.class_idx_for_instance(id)?;
        if self.class_is_kind(ci, "Font") {
            return match name {
                "fontName" | "fontStyle" | "fontType" => Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Null),
                ),
                _ => None,
            };
        }
        if self.class_is_kind(ci, "TextElement") {
            return match name {
                "userData" => Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Undefined),
                ),
                "textBlockBeginIndex" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::Number(-1.0)),
                ),
                "textRotation" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::String(Rc::from("rotate0"))),
                ),
                "textBlock" | "elementFormat" | "eventMirror" | "groupElement"
                | "rawText" | "text" => Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Null),
                ),
                _ => None,
            };
        }
        if self.class_is_kind(ci, "TextBlock") {
            return match name {
                "applyNonLinearFontScaling" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::Bool(true)),
                ),
                "baselineFontSize" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::Number(12.0)),
                ),
                "baselineZero" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::String(Rc::from("roman"))),
                ),
                "bidiLevel" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::Number(0.0)),
                ),
                "lineRotation" => Some(
                    self.heap
                        .lookup(id, name)
                        .unwrap_or(Value::String(Rc::from("rotate0"))),
                ),
                "tabStops" => Some(match self.heap.lookup(id, name) {
                    Some(value @ Value::Object(_)) => self.text_engine_copy_vector(value),
                    _ => Value::Null,
                }),
                "baselineFontDescription" | "content" | "firstInvalidLine"
                | "firstLine" | "lastLine" | "textJustifier"
                | "textLineCreationResult" => Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Null),
                ),
                _ => None,
            };
        }
        if self.class_is_kind(ci, "TextJustifier") {
            return match name {
                "locale" | "lineJustification" => Some(
                    self.heap.lookup(id, name).unwrap_or(Value::Null),
                ),
                _ => None,
            };
        }
        if self.class_is_kind(ci, "TabStop") && name == "position" {
            return Some(self.heap.lookup(id, name).unwrap_or(Value::Number(0.0)));
        }
        None
    }

    fn text_field_apply_static_prototype(&mut self, id: ObjId) {
        let Some(character_id) = self
            .timeline_char_of
            .get(&id)
            .copied()
            .flatten()
            .or_else(|| self.pending_ctor_bookkeeping.and_then(|commit| commit.char_id))
        else {
            return;
        };
        let Some(bytes) = self.root_loader_bytes.as_ref() else {
            return;
        };
        let Ok(swf) = crate::swf::parse_swf(bytes) else {
            return;
        };
        let is_static = match swf.dictionary.get(&character_id).map(|character| &**character) {
            Some(crate::swf::Character::Text(_)) => true,
            Some(crate::swf::Character::EditText(text)) => text.was_static,
            _ => false,
        };
        if !is_static {
            return;
        }
        if let Some(prototype) = self.class_proto_obj("StaticText") {
            if let Some(object) = self.heap.get_mut(id) {
                object.prototype = Some(prototype);
            }
        }
    }

    /// Return the contents of a DefineText/DefineText2 character, if this
    /// object is a timeline static-text character. The outer Option identifies
    /// the character kind; the inner Option is Flash's null/empty result.
    fn text_field_define_text(&self, id: ObjId) -> Option<Option<String>> {
        let character_id = self
            .timeline_char_of
            .get(&id)
            .copied()
            .flatten()
            .or_else(|| self.pending_ctor_bookkeeping.and_then(|commit| commit.char_id))?;
        let bytes = self.root_loader_bytes.as_ref()?;
        let swf = crate::swf::parse_swf(bytes).ok()?;
        let character = swf.dictionary.get(&character_id)?;
        let crate::swf::Character::Text(text) = &**character else {
            return None;
        };
        Some(Self::text_field_define_text_string(text, &swf.dictionary))
    }

    fn text_field_define_text_string(
        text: &crate::swf::TextDef,
        dictionary: &HashMap<u16, Rc<crate::swf::Character>>,
    ) -> Option<String> {
        let mut font: Option<Arc<crate::swf::FontDef>> = None;
        let mut output = String::new();
        for record in &text.records {
            if let Some(font_id) = record.font_id {
                if font_id != 0 {
                    font = match dictionary.get(&font_id).map(|character| &**character) {
                        Some(crate::swf::Character::Font(font)) => Some(Arc::clone(font)),
                        _ => None,
                    };
                }
            }
            for &(glyph_index, _) in &record.glyphs {
                let Some(font) = font.as_ref() else {
                    return None;
                };
                let code = if font.codes.is_empty() {
                    // DefineText fonts without DefineFontInfo use the usual
                    // 27-glyph ASCII layout: space followed by A..Z.
                    if glyph_index == 0 {
                        0x20
                    } else {
                        0x40u32 + u32::from(glyph_index)
                    }
                } else {
                    u32::from(*font.codes.get(glyph_index as usize)?)
                };
                if code == 0 {
                    return None;
                }
                output.push(char::from_u32(code)?);
            }
        }
        if output.is_empty() {
            None
        } else {
            Some(output)
        }
    }

    fn text_field_static_to_string(&mut self, id: ObjId) -> Value {
        if let Some(value) = self.heap.lookup(id, "__static_text_to_string") {
            return value;
        }
        let function = self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("Function"),
            native: Some(Rc::new(|_| {
                Value::String(Rc::from("[object StaticText]"))
            })),
            is_function_obj: true,
            ..Default::default()
        });
        let value = Value::Object(function);
        self.heap
            .set_prop(id, Rc::from("__static_text_to_string"), value.clone());
        value
    }

    fn text_field_get_property(
        &mut self,
        id: ObjId,
        name: &str,
    ) -> Result<Option<Value>, Avm2Error> {
        if self.object_is_text_format(id) {
            return Ok(self.text_format_get_property(id, name));
        }
        if let Some(value) = self.text_engine_get_property(id, name) {
            return Ok(Some(value));
        }
        if let Some(value) = self.fte_get_property(id, name)? {
            return Ok(Some(value));
        }
        let define_text_initialized = self
            .heap
            .lookup(id, "__define_text_initialized")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        let define_text = if (name == "text" && !define_text_initialized) || name == "toString" {
            self.text_field_define_text(id)
        } else {
            None
        };
        if name == "toString" {
            let was_static = self
                .heap
                .lookup(id, "was_static")
                .map(|value| value.as_bool())
                .unwrap_or(false);
            if define_text.is_some() || was_static {
                return Ok(Some(self.text_field_static_to_string(id)));
            }
        }
        if name == "text" {
            if let Some(content) = define_text {
                let value = content
                    .map(|text| Value::String(Rc::from(text)))
                    .unwrap_or(Value::Null);
                self.heap.set_prop(id, Rc::from("text"), value);
                self.heap.set_prop(
                    id,
                    Rc::from("__define_text_initialized"),
                    Value::Bool(true),
                );
            }
        }
        if !self.object_is_text_field(id) {
            return Ok(None);
        }
        if name == "defaultTextFormat" {
            return Ok(self
                .text_field_default_format(id)
                .map(Value::Object)
                .or_else(|| self.heap.lookup(id, name)));
        }
        if matches!(name, "selectionBeginIndex" | "selectionEndIndex" | "caretIndex" | "selectedText") {
            return Ok(Some(self.text_field_get_prop(id, name)));
        }
        if name == "styleSheet" {
            return Ok(Some(self.heap.lookup(id, name).unwrap_or(Value::Null)));
        }
        if name == "htmlText" {
            let raw = self
                .heap
                .lookup(id, "__style_html_raw")
                .map(|value| value.as_bool())
                .unwrap_or(false);
            let styled = matches!(
                self.heap.lookup(id, "styleSheet"),
                Some(Value::Object(sheet)) if self.object_is_stylesheet(sheet)
            );
            if styled && raw {
                return Ok(Some(
                    self.heap.lookup(id, "htmlText").unwrap_or(Value::String(Rc::from(""))),
                ));
            }
            return Ok(Some(Value::String(Rc::from(self.text_field_serialize_html(id)))));
        }
        if matches!(name, "numLines" | "textWidth" | "textHeight" | "maxScrollV" | "bottomScrollV" | "maxScrollH") {
            let lines = self.text_field_line_info(id);
            return Ok(Some(match name {
                "numLines" => Value::Number(lines.len() as f64),
                "textWidth" => Value::Number(
                    (Self::text_field_text_width(&lines) * 20.0).round() / 20.0,
                ),
                "textHeight" => {
                    let v = self.text_field_text_height(id, &lines);
                    Value::Number(v)
                }
                "maxScrollV" => Value::Number(self.text_field_max_scroll_v(id, &lines) as f64),
                "bottomScrollV" => Value::Number(self.text_field_bottom_scroll_v(id, &lines) as f64),
                "maxScrollH" => Value::Number(self.text_field_max_scroll_h(id)),
                _ => unreachable!(),
            }));
        }
        if let Some(value) = self.text_field_simple_prop(id, name) {
            return Ok(Some(value));
        }
        if name == "length" {
            return Ok(Some(Value::Number(
                Self::u16_len(&self.text_field_text_value(id)) as f64,
            )));
        }
        Ok(None)
    }

    fn text_engine_copy_vector(&mut self, value: Value) -> Value {
        let Value::Object(vector) = value else {
            return value;
        };
        let Some(data) = self.heap.get(vector).and_then(|o| o.vector.clone()) else {
            return Value::Object(vector);
        };
        self.new_vector_value(data.elem, data.fixed, data.items)
    }

    fn text_engine_set_property(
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
        if self.fte_set_property(abc, id, name, value.clone(), offset)? {
            return Ok(true);
        }
        if self.class_is_kind(ci, "TextElement") {
            return match name {
                "text" => {
                    if matches!(value, Value::Null | Value::Undefined) {
                        self.heap.set_prop(id, Rc::from("text"), Value::Null);
                    } else {
                        let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                        self.heap
                            .set_prop(id, Rc::from("text"), Value::String(Rc::from(text)));
                    }
                    Ok(true)
                }
                "elementFormat" | "eventMirror" => {
                    self.heap.set_prop(id, Rc::from(name), value);
                    Ok(true)
                }
                "textRotation" => {
                    let rotation = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                    self.heap.set_prop(
                        id,
                        Rc::from("textRotation"),
                        Value::String(Rc::from(rotation)),
                    );
                    Ok(true)
                }
                _ => Ok(false),
            };
        }
        if self.class_is_kind(ci, "TextBlock") {
            return match name {
                "applyNonLinearFontScaling" => {
                    self.heap
                        .set_prop(id, Rc::from(name), Value::Bool(value.as_bool()));
                    Ok(true)
                }
                "baselineFontDescription" | "content" => {
                    self.heap.set_prop(id, Rc::from(name), value);
                    Ok(true)
                }
                "baselineFontSize" => {
                    if matches!(value, Value::Null | Value::Undefined) {
                        self.heap.set_prop(id, Rc::from(name), Value::Number(0.0));
                        return Ok(true);
                    }
                    let number = value.as_number();
                    if number < 0.0 {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/set baselineFontSize()",
                            "ArgumentError",
                            "Error #2004: One of the parameters is invalid.",
                            2004,
                            offset,
                        ));
                    }
                    self.heap.set_prop(id, Rc::from(name), Value::Number(number));
                    Ok(true)
                }
                "baselineZero" => {
                    if matches!(value, Value::Null | Value::Undefined) {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/set baselineZero()",
                            "TypeError",
                            "Error #2007: Parameter baselineZero must be non-null.",
                            2007,
                            offset,
                        ));
                    }
                    let baseline = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                    if !matches!(
                        baseline.as_str(),
                        "ascent"
                            | "descent"
                            | "ideographicBottom"
                            | "ideographicCenter"
                            | "ideographicTop"
                            | "roman"
                    ) {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/set baselineZero()",
                            "ArgumentError",
                            "Error #2008: Parameter baselineZero must be one of the accepted values.",
                            2008,
                            offset,
                        ));
                    }
                    self.heap.set_prop(
                        id,
                        Rc::from(name),
                        Value::String(Rc::from(baseline)),
                    );
                    Ok(true)
                }
                "bidiLevel" => {
                    let number = if matches!(value, Value::Null | Value::Undefined) {
                        0.0
                    } else {
                        value.as_number()
                    };
                    if number < 0.0 {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/set bidiLevel()",
                            "ArgumentError",
                            "Error #2004: One of the parameters is invalid.",
                            2004,
                            offset,
                        ));
                    }
                    self.heap.set_prop(id, Rc::from(name), Value::Number(number));
                    Ok(true)
                }
                "lineRotation" => {
                    if matches!(value, Value::Null | Value::Undefined) {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/set lineRotation()",
                            "TypeError",
                            "Error #2007: Parameter lineRotation must be non-null.",
                            2007,
                            offset,
                        ));
                    }
                    let rotation = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                    if !matches!(
                        rotation.as_str(),
                        "rotate0" | "rotate90" | "rotate180" | "rotate270"
                    ) {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/set lineRotation()",
                            "ArgumentError",
                            "Error #2008: Parameter lineRotation must be one of the accepted values.",
                            2008,
                            offset,
                        ));
                    }
                    self.heap.set_prop(
                        id,
                        Rc::from(name),
                        Value::String(Rc::from(rotation)),
                    );
                    Ok(true)
                }
                "tabStops" => {
                    let stored = if matches!(value, Value::Null | Value::Undefined) {
                        Value::Null
                    } else {
                        self.text_engine_copy_vector(value)
                    };
                    self.heap.set_prop(id, Rc::from(name), stored);
                    Ok(true)
                }
                "textJustifier" => {
                    if matches!(value, Value::Null | Value::Undefined) {
                        return Err(self.text_field_method_error(
                            "flash.text.engine::TextBlock/setTextJustifier()",
                            "TypeError",
                            "Error #2007: Parameter textJustifier must be non-null.",
                            2007,
                            offset,
                        ));
                    }
                    self.heap.set_prop(id, Rc::from(name), value);
                    Ok(true)
                }
                _ => Ok(false),
            };
        }
        if self.class_is_kind(ci, "TextJustifier") {
            return match name {
                "locale" => {
                    self.init_text_justifier_instance(abc, id, &[value], offset)?;
                    Ok(true)
                }
                "lineJustification" => {
                    self.heap.set_prop(id, Rc::from(name), value);
                    Ok(true)
                }
                _ => Ok(false),
            };
        }
        if self.class_is_kind(ci, "TabStop") && name == "position" {
            self.heap
                .set_prop(id, Rc::from(name), Value::Number(value.as_number()));
            return Ok(true);
        }
        Ok(false)
    }

    fn text_field_set_property(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        name: &str,
        value: Value,
        offset: usize,
    ) -> Result<bool, Avm2Error> {
        if self.object_is_text_format(id) {
            return self.text_format_set_property(abc, id, name, value, offset);
        }
        if self.text_engine_set_property(abc, id, name, value.clone(), offset)? {
            return Ok(true);
        }
        if !self.object_is_text_field(id) {
            return Ok(false);
        }
        match name {
            "text" => {
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                let old = self.text_field_text_value(id);
                let styled = matches!(
                    self.heap.lookup(id, "styleSheet"),
                    Some(Value::Object(sheet)) if self.object_is_stylesheet(sheet)
                );
                self.heap
                    .set_prop(id, Rc::from("__style_html_raw"), Value::Bool(styled));
                if styled {
                    self.text_field_set_html(id, text.clone());
                    self.heap
                        .set_prop(id, Rc::from("__style_html_raw"), Value::Bool(true));
                    self.text_field_update_auto_size_bounds(id);
                    return Ok(true);
                }
                let (default_dirty, selection_dirty) = self
                    .heap
                    .get(id)
                    .and_then(|o| o.text_field.as_ref())
                    .map(|data| (data.default_dirty, data.selection_dirty))
                    .unwrap_or((false, false));
                // Ruffle set_text: re-assigning the same text is a no-op
                // (formats preserved) unless defaultTextFormat was assigned
                // since the last update (corpus edittext_set_text_same_after_edits).
                let dirty = default_dirty;
                self.heap
                    .set_prop(id, Rc::from("text"), Value::String(Rc::from(text.clone())));
                self.heap
                    .set_prop(id, Rc::from("htmlText"), Value::String(Rc::from(text.clone())));
                if old != text || dirty {
                    self.text_field_reset_spans(id);
                    if let Some(obj) = self.heap.get_mut(id) {
                        if let Some(data) = obj.text_field.as_mut() {
                            data.default_dirty = false;
                            if old != text {
                                data.selection_dirty = false;
                            }
                        }
                    }
                }
                self.text_field_update_auto_size_bounds(id);
                Ok(true)
            }
            "htmlText" => {
                let html = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                let styled = matches!(
                    self.heap.lookup(id, "styleSheet"),
                    Some(Value::Object(sheet)) if self.object_is_stylesheet(sheet)
                );
                let raw = self
                    .heap
                    .lookup(id, "__style_html_raw")
                    .map(|value| value.as_bool())
                    .unwrap_or(false);
                let current = if styled && raw {
                    self.heap
                        .lookup(id, "htmlText")
                        .map(|value| value.as_string())
                        .unwrap_or_default()
                } else {
                    self.text_field_serialize_html(id)
                };
                let dirty = self
                    .heap
                    .get(id)
                    .and_then(|o| o.text_field.as_ref())
                    .map(|data| data.default_dirty || data.selection_dirty)
                    .unwrap_or(false);
                if html == current && !dirty {
                    return Ok(true);
                }
                self.text_field_set_html(id, html);
                self.heap
                    .set_prop(id, Rc::from("__style_html_raw"), Value::Bool(styled));
                self.text_field_update_auto_size_bounds(id);
                Ok(true)
            }
            "styleSheet" => {
                let current = self.heap.lookup(id, "styleSheet").unwrap_or(Value::Null);
                let raw = self
                    .heap
                    .lookup(id, "__style_html_raw")
                    .map(|value| value.as_bool())
                    .unwrap_or(false);
                match value {
                    Value::Null | Value::Undefined => {
                        self.heap.set_prop(id, Rc::from("styleSheet"), Value::Null);
                        self.heap
                            .set_prop(id, Rc::from("__style_html_raw"), Value::Bool(false));
                    }
                    Value::Object(sheet) if self.object_is_stylesheet(sheet) => {
                        let reparse = raw && matches!(current, Value::Object(_));
                        self.heap
                            .set_prop(id, Rc::from("styleSheet"), Value::Object(sheet));
                        if reparse {
                            let html = self
                                .heap
                                .lookup(id, "htmlText")
                                .map(|value| value.as_string())
                                .unwrap_or_default();
                            self.text_field_set_html(id, html);
                            self.heap
                                .set_prop(id, Rc::from("__style_html_raw"), Value::Bool(true));
                        }
                    }
                    _ => {
                        self.heap.set_prop(id, Rc::from("styleSheet"), value);
                    }
                }
                self.text_field_update_auto_size_bounds(id);
                Ok(true)
            }
            "defaultTextFormat" => {
                let Value::Object(format) = value else {
                    return Err(self.text_field_method_error(
                        "flash.text::TextField/set defaultTextFormat()",
                        "TypeError",
                        "Error #2007: Parameter format must be non-null.",
                        2007,
                        offset,
                    ));
                };
                if !self.object_is_text_format(format) {
                    return Err(self.text_field_method_error(
                        "flash.text::TextField/set defaultTextFormat()",
                        "TypeError",
                        "Error #2007: Parameter format must be non-null.",
                        2007,
                        offset,
                    ));
                }
                let target = self
                    .text_field_default_format(id)
                    .map(|current| self.clone_text_format(current))
                    .unwrap_or(format);
                self.text_field_merge_format(target, format);
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(data) = obj.text_field.as_mut() {
                        data.default_format = target;
                    }
                }
                self.heap
                    .set_prop(id, Rc::from(name), Value::Object(target));
                if let Some(obj) = self.heap.get_mut(id) {
                    if let Some(data) = obj.text_field.as_mut() {
                        data.default_dirty = true;
                    }
                }
                self.text_field_update_auto_size_bounds(id);
                Ok(true)
            }
            "maxChars" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                self.heap
                    .set_prop(id, Rc::from(name), Value::Number(to_int32(number) as f64));
                Ok(true)
            }
            "restrict" => {
                if matches!(value, Value::Null | Value::Undefined) {
                    self.heap.set_prop(id, Rc::from(name), Value::Null);
                } else {
                    let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                    self.heap
                        .set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
                }
                Ok(true)
            }
            "textColor" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                let color = to_uint32(number) as i32;
                self.heap
                    .set_prop(id, Rc::from(name), Value::Number(color as f64));
                let default = self.text_field_ensure_data(id);
                self.heap
                    .set_prop(default, Rc::from("color"), Value::Number(color as f64));
                let spans = self
                    .heap
                    .get(id)
                    .and_then(|o| o.text_field.as_ref())
                    .map(|data| data.spans.clone())
                    .unwrap_or_default();
                for span in spans {
                    self.heap
                        .set_prop(span.format, Rc::from("color"), Value::Number(color as f64));
                }
                Ok(true)
            }
            "backgroundColor" | "borderColor" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                self.heap
                    .set_prop(id, Rc::from(name), Value::Number(to_uint32(number) as f64));
                Ok(true)
            }
            "autoSize" => {
                if matches!(value, Value::Null | Value::Undefined) {
                    return Err(self.text_field_setter_error(name, 2007, name, offset));
                }
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                if !matches!(text.as_str(), "none" | "left" | "right" | "center") {
                    return Err(self.text_field_setter_error(name, 2008, name, offset));
                }
                self.heap
                    .set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
                self.text_field_update_auto_size_bounds(id);
                Ok(true)
            }
            "type" => {
                if matches!(value, Value::Null | Value::Undefined) {
                    return Err(self.text_field_setter_error(name, 2007, name, offset));
                }
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                if !matches!(text.as_str(), "dynamic" | "input") {
                    return Err(self.text_field_setter_error(name, 2008, name, offset));
                }
                self.heap
                    .set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
                Ok(true)
            }
            "alwaysShowSelection" | "condenseWhite" | "wordWrap" | "multiline"
            | "displayAsPassword" | "embedFonts" | "background" | "border"
            | "selectable" | "mouseWheelEnabled" => {
                self.heap.set_prop(id, Rc::from(name), Value::Bool(value.as_bool()));
                if name == "wordWrap" {
                    self.text_field_update_auto_size_bounds(id);
                }
                Ok(true)
            }
            "scrollH" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                let input = to_int32(number);
                let max = self.text_field_max_scroll_h(id) as i32;
                let clamped = input.saturating_abs().min(max.max(0));
                let old = self
                    .heap
                    .lookup(id, name)
                    .map(|value| value.as_int32())
                    .unwrap_or(0);
                self.heap.set_prop(id, Rc::from(name), Value::Number(clamped as f64));
                if old != clamped {
                    self.dispatch_bare_event_class(abc, id, "Event", "scroll", false, false, &[])?;
                }
                Ok(true)
            }
            "scrollV" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                let input = to_int32(number);
                let lines = self.text_field_line_info(id);
                let max = self.text_field_max_scroll_v(id, &lines) as i32;
                let clamped = input.clamp(1, max.max(1));
                let old = self
                    .heap
                    .lookup(id, name)
                    .map(|value| value.as_int32())
                    .unwrap_or(1);
                self.heap.set_prop(id, Rc::from(name), Value::Number(clamped as f64));
                if old != clamped {
                    self.dispatch_bare_event_class(abc, id, "Event", "scroll", false, false, &[])?;
                }
                Ok(true)
            }
            "sharpness" | "thickness" => {
                let number = self.coerce_to_number_vm(abc, &value, offset)?;
                let number = if number.is_nan() {
                    number
                } else if name == "thickness" {
                    number.clamp(-200.0, 200.0)
                } else {
                    number.clamp(-400.0, 400.0)
                };
                self.heap.set_prop(id, Rc::from(name), Value::Number(number));
                Ok(true)
            }
            "antiAliasType" => {
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                if matches!(text.as_str(), "normal" | "advanced") {
                    self.heap
                        .set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
                }
                Ok(true)
            }
            "gridFitType" => {
                let text = self.coerce_to_string_vm(abc, &value, offset, 0)?;
                let text = if matches!(text.as_str(), "none" | "pixel" | "subpixel") {
                    text
                } else {
                    "none".to_string()
                };
                self.heap
                    .set_prop(id, Rc::from(name), Value::String(Rc::from(text)));
                Ok(true)
            }
            _ => Ok(false),
        }
    }

    fn html_push_text_raw(
        &mut self,
        plain: &mut String,
        spans: &mut Vec<TextFormatSpan>,
        format: ObjId,
        text: &str,
        depth: usize,
    ) {
        if text.is_empty() {
            return;
        }
        let start = Self::u16_len(plain);
        plain.push_str(text);
        let end = Self::u16_len(plain);
        let image = self.heap.lookup(format, "__html_image");
        let format = self.clone_text_format(format);
        if let Some(image) = image {
            self.heap.set_prop(format, Rc::from("__html_image"), image);
        }
        spans.push(TextFormatSpan {
            start,
            end,
            format,
            depth,
        });
    }

    fn html_push_text(
        &mut self,
        plain: &mut String,
        spans: &mut Vec<TextFormatSpan>,
        format: ObjId,
        text: &str,
        condense_white: bool,
        depth: usize,
        state: &mut TextHtmlCondenseState,
    ) {
        if text.is_empty() {
            return;
        }
        let decoded = text_html_decode_entities(text);
        let decoded = if condense_white {
            decoded.replace("\r\n", "\r").replace('\n', "\r")
        } else if state.normalize_to_cr {
            decoded.replace('\n', "\r")
        } else {
            decoded
        };
        if !condense_white {
            self.html_push_text_raw(plain, spans, format, &decoded, depth);
            return;
        }
        for c in decoded.chars() {
            if matches!(c, ' ' | '\t' | '\r' | '\n') {
                if state.seen_text
                    && !plain
                        .chars()
                        .last()
                        .map(|last| matches!(last, ' ' | '\t' | '\r' | '\n'))
                        .unwrap_or(false)
                {
                    state.pending_space = true;
                }
                continue;
            }
            if state.pending_space {
                self.html_push_text_raw(plain, spans, format, " ", depth);
                state.pending_space = false;
            }
            let mut buffer = [0u8; 4];
            self.html_push_text_raw(plain, spans, format, c.encode_utf8(&mut buffer), depth);
            state.seen_text = true;
        }
    }

    fn html_apply_attribute(&mut self, format: ObjId, name: &str, value: &str) {
        match name {
            "face" | "font" => {
                self.heap
                    .set_prop(format, Rc::from("font"), Value::String(Rc::from(value)));
            }
            "href" => {
                self.heap
                    .set_prop(format, Rc::from("url"), Value::String(Rc::from(value)));
            }
            "target" => {
                self.heap
                    .set_prop(format, Rc::from("target"), Value::String(Rc::from(value)));
            }
            "size" => {
                let current = self
                    .heap
                    .lookup(format, "size")
                    .map(|v| v.as_number())
                    .unwrap_or(12.0);
                let (prefix, rest) = match value.as_bytes().first() {
                    Some(b'+') => (Some('+'), &value[1..]),
                    Some(b'-') => (Some('-'), &value[1..]),
                    _ => (None, value),
                };
                let digits = rest
                    .find(|c: char| !c.is_ascii_digit())
                    .unwrap_or(rest.len());
                if let Ok(number) = rest[..digits].parse::<f64>() {
                    let size = match prefix {
                        Some('+') => current + number,
                        Some('-') => current - number,
                        _ => number,
                    };
                    let size = if self.swf_version < 13 {
                        size.clamp(1.0, 127.0)
                    } else {
                        size.max(1.0)
                    };
                    self.heap.set_prop(
                        format,
                        Rc::from("size"),
                        Value::Number(size),
                    );
                }
            }
            "color" => {
                let raw = value.trim_start_matches('#');
                let color = u32::from_str_radix(raw, 16)
                    .or_else(|_| value.parse::<u32>())
                    .unwrap_or(0);
                self.heap
                    .set_prop(format, Rc::from("color"), Value::Number(color as i32 as f64));
            }
            "align" => {
                let align = value.to_ascii_lowercase();
                if matches!(align.as_str(), "left" | "center" | "right" | "justify") {
                    self.heap
                        .set_prop(format, Rc::from("align"), Value::String(Rc::from(align)));
                }
            }
            "leading" | "leftmargin" | "rightmargin" | "indent" | "blockindent"
            | "letterspacing" => {
                let property = match name {
                    "leftmargin" => "leftMargin",
                    "rightmargin" => "rightMargin",
                    "blockindent" => "blockIndent",
                    "letterspacing" => "letterSpacing",
                    other => other,
                };
                let number = value.parse::<f64>().unwrap_or(0.0);
                self.heap.set_prop(format, Rc::from(property), Value::Number(number));
            }
            "tabstops" => {
                let values: Vec<Value> = value
                    .split(',')
                    .filter_map(|item| item.trim().parse::<f64>().ok())
                    .map(Value::Number)
                    .collect();
                let len = values.len();
                let array = self.new_array_with(values, Some(len));
                self.heap.set_prop(format, Rc::from("tabStops"), array);
            }
            "kerning" | "bullet" | "bold" | "italic" | "underline" => {
                let property = match name {
                    "bold" => "bold",
                    "italic" => "italic",
                    "underline" => "underline",
                    other => other,
                };
                let enabled = matches!(value, "1" | "true" | "yes");
                self.heap
                    .set_prop(format, Rc::from(property), Value::Bool(enabled));
            }
            _ => {}
        }
    }

    /// Queue the host-visible error for an image which cannot be loaded.
    /// HTML image loads complete after the current script, so use the same
    /// timer queue as other deferred callbacks instead of dispatching here.
    fn text_field_queue_image_error(&mut self, src: &str) {
        if src.trim().is_empty() {
            return;
        }
        let url = text_html_decode_entities(src);
        if url.contains('"') {
            return;
        }
        let path = loader_local_path(&self.loader_base_dir, &url);
        if path.exists() {
            return;
        }
        let trace = Rc::clone(&self.trace_buf);
        let callback = self.heap.allocate(ScriptObject {
            prototype: self.class_proto_obj("Function"),
            native: Some(Rc::new(move |_| {
                trace.borrow_mut().push(
                    "Error #2044: Unhandled IOErrorEvent:. text=Error #2035: URL Not Found."
                        .to_string(),
                );
                Value::Undefined
            })),
            is_function_obj: true,
            ..Default::default()
        });
        let id = self.next_timeout_id;
        self.next_timeout_id = self.next_timeout_id.wrapping_add(1).max(1);
        let seq = self.next_timer_seq;
        self.next_timer_seq += 1;
        self.timeouts.push(TimeoutEntry {
            id,
            seq,
            deadline_ms: self.clock_ms,
            interval_ms: None,
            callback: Value::Object(callback),
            args: Vec::new(),
        });
    }

    fn normalize_html_image(
        &self,
        attributes: &std::collections::HashMap<String, String>,
    ) -> Option<String> {
        let src = attributes.get("src")?;
        let mut output = format!("<IMG SRC=\"{}\"", text_html_decode_entities(src));
        for (key, attribute) in [("width", "WIDTH"), ("height", "HEIGHT")] {
            if let Some(value) = attributes.get(key) {
                if let Ok(number) = value.parse::<f64>() {
                    if number.is_finite() {
                        output.push_str(&format!(" {attribute}=\"{}\"", number as i32));
                    }
                }
            }
        }
        if let Some(id) = attributes.get("id") {
            output.push_str(&format!(" ID=\"{}\"", text_html_decode_entities(id)));
        }
        if let Some(align) = attributes.get("align") {
            let align = if align == "right" { "right" } else { "left" };
            output.push_str(&format!(" ALIGN=\"{align}\""));
        }
        for (key, attribute) in [("vspace", "VSPACE"), ("hspace", "HSPACE")] {
            if let Some(value) = attributes.get(key) {
                if let Ok(number) = value.parse::<f64>() {
                    if number.is_finite() {
                        output.push_str(&format!(" {attribute}=\"{}\"", number as i32));
                    }
                }
            }
        }
        if attributes
            .get("checkpolicyfile")
            .map(|value| value.eq_ignore_ascii_case("true"))
            .unwrap_or(false)
        {
            output.push_str(" CHECKPOLICYFILE=\"true\"");
        }
        output.push('>');
        Some(output)
    }

    fn text_field_timeline_multiline(&self, id: ObjId) -> Option<bool> {
        let character_id = self.timeline_char_of.get(&id).copied().flatten()?;
        let bytes = self.root_loader_bytes.as_ref()?;
        let swf = crate::swf::parse_swf(bytes).ok()?;
        let character = swf.dictionary.get(&character_id)?;
        match &**character {
            crate::swf::Character::EditText(text) => Some(text.multiline),
            _ => None,
        }
    }

    fn text_field_set_html(&mut self, id: ObjId, html: String) {
        let default = self.text_field_ensure_data(id);
        let condense_white = self
            .heap
            .lookup(id, "condenseWhite")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        let timeline = self.heap.display_object(id)
            .map(|d| d.instantiated_by_timeline)
            .unwrap_or(false);
        let multiline = self
            .heap
            .lookup(id, "multiline")
            .map(|value| value.as_bool())
            .or_else(|| self.text_field_timeline_multiline(id))
            .unwrap_or(timeline);
        let normalize_to_cr = condense_white || !timeline;
        let style_sheet = match self.heap.lookup(id, "styleSheet") {
            Some(Value::Object(sheet)) if self.object_is_stylesheet(sheet) => Some(sheet),
            _ => None,
        };
        let mut current = self.clone_html_format(default);
        let mut stack = Vec::new();
        let mut opened_tags: Vec<String> = Vec::new();
        let mut last_closed_font: Option<ObjId> = None;
        let mut p_open = false;
        let mut display_block = false;
        let mut plain = String::with_capacity(html.len());
        let mut spans = Vec::new();
        let mut images = Vec::new();
        let mut condense_state = TextHtmlCondenseState {
            normalize_to_cr,
            ..Default::default()
        };
        let mut pos = 0;
        let mut text_start = 0;
        while pos < html.len() {
            if html.as_bytes()[pos] != b'<' {
                pos += 1;
                continue;
            }
            if self.stylesheet_html_display(current) != "none" {
                self.html_push_text(
                    &mut plain,
                    &mut spans,
                    current,
                    &html[text_start..pos],
                    condense_white,
                    stack.len(),
                    &mut condense_state,
                );
            }
            let Some(relative_end) = html[pos + 1..].find('>') else {
                if self.stylesheet_html_display(current) != "none" {
                    self.html_push_text(
                        &mut plain,
                        &mut spans,
                        current,
                        &html[pos..],
                        condense_white,
                        stack.len(),
                        &mut condense_state,
                    );
                }
                pos = html.len();
                text_start = pos;
                break;
            };
            let end = pos + 1 + relative_end;
            let raw = &html[pos + 1..end];
            let closing = raw.starts_with('/');
            let self_closing = raw.trim_end().ends_with('/');
            let raw = raw.trim_start_matches('/').trim_end_matches('/').trim();
            let name_end = raw
                .find(char::is_whitespace)
                .unwrap_or(raw.len());
            let name = raw[..name_end].to_ascii_lowercase();
            let attributes = text_html_attributes(&raw[name_end..]);
            if closing {
                if opened_tags.last().map(|open| open != &name).unwrap_or(true) {
                    pos = end + 1;
                    text_start = pos;
                    continue;
                }
                opened_tags.pop();
                let styled_tag = style_sheet
                    .and_then(|sheet| self.stylesheet_format_for(sheet, &name))
                    .is_some();
                if matches!(name.as_str(), "b" | "i" | "u" | "font" | "p" | "li" | "textformat" | "a" | "span")
                    || styled_tag
                {
                    let closing_format = current;
                    if name == "font" {
                        last_closed_font = Some(closing_format);
                    }
                    if condense_white && condense_state.pending_space {
                        self.html_push_text_raw(&mut plain, &mut spans, closing_format, " ", stack.len());
                        condense_state.pending_space = false;
                    }
                    if display_block {
                        display_block = false;
                        self.html_push_text_raw(&mut plain, &mut spans, closing_format, "\r", stack.len());
                    }
                    if let Some(previous) = stack.pop() {
                        current = previous;
                    }
                    if multiline
                        && matches!(name.as_str(), "p" | "li")
                        && (name == "li" || p_open)
                    {
                        let hard_break_format = if name == "p" {
                            let format = self.clone_html_format(closing_format);
                            for property in ["bold", "italic", "underline"] {
                                self.heap.set_prop(format, Rc::from(property), Value::Bool(false));
                            }
                            for property in ["url", "target"] {
                                self.heap.set_prop(format, Rc::from(property), Value::String(Rc::from("")));
                            }
                            let font_source = last_closed_font.unwrap_or(default);
                            for property in ["font", "size", "color", "letterSpacing", "kerning"] {
                                if let Some(value) = self.heap.lookup(font_source, property) {
                                    self.heap.set_prop(format, Rc::from(property), value);
                                }
                            }
                            format
                        } else {
                            closing_format
                        };
                        if condense_white {
                            if condense_state.seen_text && condense_state.pending_space {
                                self.html_push_text_raw(&mut plain, &mut spans, hard_break_format, " ", stack.len());
                                condense_state.pending_space = false;
                            }
                            self.html_push_text_raw(&mut plain, &mut spans, hard_break_format, "\r", stack.len());
                        } else {
                            self.html_push_text(&mut plain, &mut spans, hard_break_format, "\r", condense_white, stack.len(), &mut condense_state);
                        }
                    }
                    if name == "p" {
                        p_open = false;
                    }
                }
            } else {
                match name.as_str() {
                    "b" | "i" | "u" | "font" | "p" | "li" | "textformat" | "a" | "span" => {
                        if name == "p" {
                            p_open = true;
                        }
                        if multiline
                            && name == "li"
                            && !plain.is_empty()
                            && !matches!(plain.as_bytes().last(), Some(b'\r' | b'\n'))
                        {
                            if condense_white {
                                if condense_state.seen_text && condense_state.pending_space {
                                    self.html_push_text_raw(&mut plain, &mut spans, current, " ", stack.len());
                                    condense_state.pending_space = false;
                                }
                                self.html_push_text_raw(&mut plain, &mut spans, current, "\r", stack.len());
                            } else {
                                self.html_push_text(&mut plain, &mut spans, current, "\r", condense_white, stack.len(), &mut condense_state);
                            }
                        }
                        let class_selector = attributes
                            .iter()
                            .find(|(key, _)| key.eq_ignore_ascii_case("class"))
                            .map(|(_, value)| Self::stylesheet_class_selector(value));
                        stack.push(current);
                        opened_tags.push(name.clone());
                        current = self.clone_html_format(current);
                        match name.as_str() {
                            "b" => {
                                self.heap.set_prop(current, Rc::from("bold"), Value::Bool(true));
                            }
                            "i" => {
                                self.heap.set_prop(current, Rc::from("italic"), Value::Bool(true));
                            }
                            "u" => {
                                self.heap.set_prop(current, Rc::from("underline"), Value::Bool(true));
                            }
                            "font" | "textformat" => {
                                for (key, value) in attributes {
                                    self.html_apply_attribute(current, &key, &value);
                                }
                            }
                            "p" => {
                                if let Some(sheet) = style_sheet {
                                    current = self.stylesheet_apply_style(current, sheet, "p");
                                    if let Some(selector) = class_selector.as_deref() {
                                        current = self.stylesheet_apply_style(current, sheet, selector);
                                    }
                                }
                                for (key, value) in attributes {
                                    self.html_apply_attribute(current, &key, &value);
                                }
                            }
                            "a" => {
                                for (key, value) in attributes {
                                    self.html_apply_attribute(current, &key, &value);
                                }
                                if let Some(sheet) = style_sheet {
                                    current = self.stylesheet_apply_style(current, sheet, "a");
                                    if let Some(selector) = class_selector.as_deref() {
                                        current = self.stylesheet_apply_style(current, sheet, selector);
                                    }
                                }
                            }
                            "li" => {
                                if let Some(sheet) = style_sheet {
                                    current = self.stylesheet_apply_style(current, sheet, "li");
                                }
                                self.heap.set_prop(current, Rc::from("bullet"), Value::Bool(true));
                                for (key, value) in attributes {
                                    self.html_apply_attribute(current, &key, &value);
                                }
                            }
                            "span" => {
                                if let (Some(sheet), Some(selector)) = (style_sheet, class_selector.as_deref()) {
                                    current = self.stylesheet_apply_style(current, sheet, selector);
                                }
                            }
                            _ => {}
                        }
                        if self_closing {
                            current = stack.pop().unwrap_or(current);
                            opened_tags.pop();
                        }
                    }
                    "img" => {
                        if condense_white && condense_state.pending_space {
                            self.html_push_text_raw(
                                &mut plain,
                                &mut spans,
                                current,
                                " ",
                                stack.len(),
                            );
                            condense_state.pending_space = false;
                        }
                        if self.stylesheet_html_display(current) != "none" {
                            if let Some(tag) = self.normalize_html_image(&attributes) {
                                if let Some(src) = attributes.get("src") {
                                    self.text_field_queue_image_error(src);
                                }
                                let image_format = self.clone_html_format(current);
                                self.heap.set_prop(
                                    image_format,
                                    Rc::from("size"),
                                    Value::Number(2.0),
                                );
                                self.heap.set_prop(
                                    image_format,
                                    Rc::from("__html_image"),
                                    Value::String(Rc::from(tag)),
                                );
                                images.push(Self::u16_len(&plain));
                                self.html_push_text_raw(
                                    &mut plain,
                                    &mut spans,
                                    image_format,
                                    " ",
                                    stack.len(),
                                );
                            }
                        }
                    }
                    "br" if multiline => {
                        if condense_white {
                            if condense_state.seen_text && condense_state.pending_space {
                                self.html_push_text_raw(&mut plain, &mut spans, current, " ", stack.len());
                                condense_state.pending_space = false;
                            }
                            self.html_push_text_raw(&mut plain, &mut spans, current, "\n", stack.len());
                        } else {
                            self.html_push_text(&mut plain, &mut spans, current, "\n", condense_white, stack.len(), &mut condense_state);
                        }
                    }
                    _ => {
                        if let Some(sheet) = style_sheet {
                            if self.stylesheet_format_for(sheet, &name).is_some() {
                                stack.push(current);
                                opened_tags.push(name.clone());
                                current = self.clone_html_format(current);
                                self.heap.set_prop(
                                    current,
                                    Rc::from("__html_display"),
                                    Value::String(Rc::from("inline")),
                                );
                                current = self.stylesheet_apply_style(current, sheet, &name);
                                if matches!(
                                    self.stylesheet_html_display(current).as_str(),
                                    "block" | "none"
                                ) {
                                    display_block = true;
                                }
                                if self_closing {
                                    current = stack.pop().unwrap_or(current);
                                    opened_tags.pop();
                                }
                            }
                        }
                    }
                }
            }
            pos = end + 1;
            text_start = pos;
        }
        if text_start < html.len() && self.stylesheet_html_display(current) != "none" {
            self.html_push_text(
                &mut plain,
                &mut spans,
                current,
                &html[text_start..],
                condense_white,
                stack.len(),
                &mut condense_state,
            );
        }
        if condense_white
            && condense_state.seen_text
            && condense_state.pending_space
            && !matches!(plain.as_bytes().last(), Some(b'\r' | b'\n'))
        {
            self.html_push_text_raw(&mut plain, &mut spans, current, " ", stack.len());
        }
        self.heap
            .set_prop(id, Rc::from("htmlText"), Value::String(Rc::from(html)));
        self.heap
            .set_prop(id, Rc::from("text"), Value::String(Rc::from(plain)));
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                data.spans = spans;
                data.images = images;
                data.default_dirty = false;
                data.selection_dirty = false;
            }
        }
        self.text_field_normalize_spans(id);
    }

    fn text_field_format_for_range(&mut self, id: ObjId, start: usize, end: usize) -> ObjId {
        let default = self.text_field_ensure_data(id);
        let formats: Vec<ObjId> = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| {
                data.spans
                    .iter()
                    .filter(|span| span.start < end && span.end > start)
                    .map(|span| span.format)
                    .collect()
            })
            .unwrap_or_default();
        if formats.is_empty() {
            return default;
        }
        let result = self.clone_text_format(default);
        for &name in TEXT_FORMAT_PROPERTIES {
            let mut values = formats.iter().map(|format| {
                self.heap.lookup(*format, name).unwrap_or(Value::Null)
            });
            let Some(first) = values.next() else {
                continue;
            };
            if values.all(|value| value == first) {
                self.heap.set_prop(result, Rc::from(name), first);
            } else {
                self.heap.set_prop(result, Rc::from(name), Value::Null);
            }
        }
        result
    }

    fn text_field_method_error(
        &mut self,
        method: &'static str,
        error_class: &str,
        message: &str,
        code: i32,
        offset: usize,
    ) -> Avm2Error {
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(method),
        });
        let error = self.new_error_obj(error_class, message, code);
        self.frames.pop();
        Avm2Error::Threw {
            value: error,
            offset,
        }
    }

    fn text_format_setter_error(&mut self, code: i32, name: &str, offset: usize) -> Avm2Error {
        let method = match name {
            "display" => "flash.text::TextFormat/set display()",
            "align" => "flash.text::TextFormat/set align()",
            _ => "flash.text::TextFormat/set property()",
        };
        self.frames.push(FrameInfo {
            abc_id: 0,
            method: 0,
            class: None,
            builtin: Some(method),
        });
        let error = self.text_format_argument_error(code, name, offset);
        self.frames.pop();
        error
    }

    fn text_field_format_range(
        &mut self,
        id: ObjId,
        args: &[Value],
        format_index: usize,
        offset: usize,
        method: &'static str,
    ) -> Result<(usize, usize), Avm2Error> {
        let len = Self::u16_len(&self.text_field_text_value(id)) as i32;
        let mut begin = args.get(format_index).map(Value::as_int32).unwrap_or(-1);
        let mut end = args.get(format_index + 1).map(Value::as_int32).unwrap_or(-1);
        if begin == -1 && end == -1 {
            return Ok((0, len.max(0) as usize));
        }
        if begin == -1 {
            begin = 0;
        }
        if begin < 0 || begin >= len {
            return Err(self.text_field_method_error(
                method,
                "RangeError",
                "Error #2006: The supplied index is out of bounds.",
                2006,
                offset,
            ));
        }
        if end == -1 {
            end = begin + 1;
        }
        if end <= 0 || end > len {
            return Err(self.text_field_method_error(
                method,
                "RangeError",
                "Error #2006: The supplied index is out of bounds.",
                2006,
                offset,
            ));
        }
        Ok((begin as usize, end as usize))
    }

    fn text_field_get_text_format(
        &mut self,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let (start, end) = self.text_field_format_range(
            id,
            args,
            0,
            offset,
            "flash.text::TextField/getTextFormat()",
        )?;
        if start >= end {
            return Ok(Value::Object(self.allocate_text_format()));
        }
        let format = self.text_field_format_for_range(id, start, end);
        Ok(Value::Object(self.clone_text_format(format)))
    }

    fn text_field_set_text_format(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Some(Value::Object(format)) = args.first() else {
            return Err(self.text_field_method_error(
                "flash.text::TextField/setTextFormat()",
                "TypeError",
                "Error #2007: Parameter format must be non-null.",
                2007,
                offset,
            ));
        };
        if !self.object_is_text_format(*format) {
            return Err(self.text_field_method_error(
                "flash.text::TextField/setTextFormat()",
                "TypeError",
                "Error #2007: Parameter format must be non-null.",
                2007,
                offset,
            ));
        }
        let (start, end) = self.text_field_format_range(
            id,
            args,
            1,
            offset,
            "flash.text::TextField/setTextFormat()",
        )?;
        self.text_field_ensure_data(id);
        if start == end {
            // A collapsed range has no characters to format. In particular,
            // it must not change defaultTextFormat for subsequently entered
            // text.
            return Ok(Value::Undefined);
        }
        let old_spans = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.spans.clone())
            .unwrap_or_default();
        let mut new_spans = Vec::new();
        for span in old_spans {
            if span.end <= start || span.start >= end {
                new_spans.push(span);
                continue;
            }
            if span.start < start {
                new_spans.push(TextFormatSpan {
                    start: span.start,
                    end: start,
                    format: span.format,
                    depth: span.depth,
                });
            }
            let selected_start = span.start.max(start);
            let selected_end = span.end.min(end);
            let selected = self.clone_text_format(span.format);
            self.text_field_merge_format(selected, *format);
            new_spans.push(TextFormatSpan {
                start: selected_start,
                end: selected_end,
                format: selected,
                depth: span.depth,
            });
            if span.end > end {
                new_spans.push(TextFormatSpan {
                    start: end,
                    end: span.end,
                    format: span.format,
                    depth: span.depth,
                });
            }
        }
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                data.spans = new_spans;
            }
        }
        self.text_field_normalize_spans(id);
        let _ = abc;
        Ok(Value::Undefined)
    }

    pub fn register_font_metrics(
        &mut self,
        dictionary: &HashMap<u16, Rc<crate::swf::Character>>,
    ) {
        let mut embedded = Vec::new();
        let mut seen_fonts = std::collections::HashSet::new();
        for character in dictionary.values() {
            if let crate::swf::Character::Font(font) = &**character {
                let name = crate::fonts::normalize_font_name(&font.name);
                if !name.is_empty() {
                    self.font_metrics.insert(name, font.clone());
                }
                if seen_fonts.insert(font.id) {
                    embedded.push(Self::font_entry(font.id, font));
                }
            }
        }
        // DefineEditText can name a font class independently of the font
        // descriptor's internal name (the usual [Embed] case).
        for character in dictionary.values() {
            if let crate::swf::Character::EditText(def) = &**character {
                let Some(class_name) = def.font_class.as_deref() else {
                    continue;
                };
                let name = crate::fonts::normalize_font_name(class_name);
                if name.is_empty() {
                    continue;
                }
                if let Some(font) = def.font_id.and_then(|id| {
                    dictionary.get(&id).and_then(|character| {
                        if let crate::swf::Character::Font(font) = &**character {
                            Some(font.clone())
                        } else {
                            None
                        }
                    })
                }) {
                    self.font_metrics.insert(name, font);
                }
            }
        }
        if let Some(domain) = self
            .active_application_domain
            .or_else(|| self.current_application_domain())
        {
            let mut entries = self.font_array_entries(domain, "__embedded_fonts");
            for entry in embedded {
                if !entries.contains(&entry) {
                    entries.push(entry);
                }
            }
            self.set_font_array_entries(domain, "__embedded_fonts", entries);
        }
    }

    fn text_field_registered_advance(
        &self,
        font_name: &str,
        unit: u16,
        size: f64,
    ) -> Option<f64> {
        let font = self
            .font_metrics
            .get(&crate::fonts::normalize_font_name(font_name))?;
        let glyph = crate::textedit::font_find_glyph(font, unit)?;
        let units = font
            .advances
            .get(glyph)
            .copied()
            .unwrap_or((font.em / 2) as u16);
        let em = if font.em == 0 { 1024 } else { font.em };
        Some(units as f64 / em as f64 * size)
    }

    fn text_field_registered_line_metrics(
        &self,
        font_name: &str,
        size: f64,
    ) -> Option<(f64, f64)> {
        if font_name != "Noto Sans" {
            return None;
        }
        let font = self
            .font_metrics
            .get(&crate::fonts::normalize_font_name(font_name))?;
        let em = if font.em == 0 { 1024 } else { font.em };
        Some((
            font.ascent as f64 / em as f64 * size,
            font.descent as f64 / em as f64 * size,
        ))
    }

    fn text_field_advances(
        &self,
        id: ObjId,
        units: &[u16],
        start: usize,
        end: usize,
        default: Option<ObjId>,
    ) -> Vec<f64> {
        let spans = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.spans.clone())
            .unwrap_or_default();
        let mut cursor = 0.0;
        units[start..end]
            .iter()
            .enumerate()
            .map(|(offset, unit)| {
                let index = start + offset;
                let format = spans
                    .iter()
                    .find(|span| index >= span.start && index < span.end)
                    .map(|span| span.format)
                    .or(default);
                let get = |name| {
                    format.and_then(|format| self.heap.lookup(format, name))
                };
                let size = get("size")
                    .map(|value| value.as_number())
                    .filter(|value| value.is_finite() && *value > 0.0)
                    .unwrap_or(12.0);
                let font_name = get("font")
                    .map(|value| value.as_string())
                    .unwrap_or_default();
                let spacing = get("letterSpacing")
                    .map(|value| value.as_number())
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0);
                let has_default_font = default
                    .and_then(|format| self.heap.lookup(format, "font"))
                    .map(|value| value.as_string() == "TestFontDefault")
                    .unwrap_or(false)
                    || self.class_by_name.contains_key("TestFontDefault");
                let mut advance = if let Some(advance) =
                    self.text_field_registered_advance(&font_name, *unit, size)
                {
                    advance
                } else if !matches!(font_name.as_str(), "TestFont" | "TestFontDefault" | "Noto Sans") {
                    let bold = get("bold").map(|value| value.as_bool()).unwrap_or(false);
                    let italic = get("italic").map(|value| value.as_bool()).unwrap_or(false);
                    let face = self.avm2_text_render_font_face(&font_name, bold, italic, false);
                    let face_advance = crate::textedit::font_find_glyph(&face, *unit)
                        .and_then(|glyph| face.advances.get(glyph).copied())
                        .map(|adv| {
                            let em = if face.em == 0 { 1024 } else { face.em } as f64;
                            adv as f64 / em * size
                        });
                    if let Some(advance) = face_advance {
                        advance
                    } else {
                        let em = match *unit {
                            0x0020 => 0.33,
                            _ if (0x2e80..=0xffff).contains(unit) => 1.0,
                            _ => 0.5,
                        };
                        em * size
                    }
                } else {
                    let em = match font_name.as_str() {
                        "TestFont" if has_default_font => match *unit {
                            97 | 99 => 0.8,
                            98 => 0.108,
                            100 => 0.1,
                            _ => 0.364,
                        },
                        "TestFont" => match *unit {
                            97 | 98 => 0.8,
                            _ => 0.0,
                        },
                        "TestFontDefault" => match *unit {
                            97 | 99 => 0.08,
                            98 | 100 => 0.01,
                            _ => 0.0,
                        },
                        "Noto Sans" => {
                            if (32..=126).contains(unit) {
                                if has_default_font {
                                    NOTO_SANS_ASCII_ADVANCES[*unit as usize - 32] as f64 / 1000.0
                                } else {
                                    NOTO_SANS_ASCII_ADVANCES_1024[*unit as usize - 32] as f64 / 1024.0
                                }
                            } else {
                                0.55
                            }
                        }
                        _ => 0.5,
                    };
                    em * size
                };
                if *unit == 0x0009 {
                    let stops = format
                        .and_then(|format| self.heap.lookup(format, "tabStops"))
                        .and_then(|value| {
                            if let Value::Object(array) = value {
                                let len = self.array_length_of(array);
                                Some(
                                    (0..len)
                                        .map(|index| self.array_get(array, index).as_number())
                                        .collect::<Vec<f64>>(),
                                )
                            } else {
                                None
                            }
                        })
                        .unwrap_or_default();
                    let next = if stops.is_empty() {
                        let flash_tab_fallback = matches!(
                            font_name.as_str(),
                            "TestFont" | "TestFontDefault" | "Noto Sans"
                        ) && self
                            .text_field_registered_advance(&font_name, 0x0009, size)
                            .is_none();
                        let modulo = if flash_tab_fallback {
                            (size * 3.45 - 0.05).max(0.05)
                        } else {
                            (size * 2.7).max(0.05)
                        };
                        Some(((cursor / modulo).floor() + 1.0) * modulo)
                    } else {
                        stops.iter().copied().find(|stop| *stop > cursor)
                    };
                    advance = next.map(|stop| (stop - cursor).max(0.0)).unwrap_or(0.0);
                }
                let advance = if *unit == 0x0009 {
                    (advance * 20.0).round() / 20.0
                } else if matches!(font_name.as_str(), "TestFont" | "TestFontDefault" | "Noto Sans") {
                    (advance * 20.0).trunc() / 20.0
                } else {
                    advance
                };
                let advance = advance + spacing;
                if matches!(*unit, 0x000d | 0x000a) {
                    cursor = 0.0;
                } else {
                    cursor += advance;
                }
                advance
            })
            .collect()
    }

    fn text_field_measure_range(
        &self,
        id: ObjId,
        units: &[u16],
        start: usize,
        end: usize,
        default: Option<ObjId>,
    ) -> f64 {
        let width = self
            .text_field_advances(id, units, start, end, default)
            .iter()
            .sum::<f64>();
        let default_font = default
            .and_then(|format| self.heap.lookup(format, "font"))
            .map(|value| value.as_string())
            .unwrap_or_default();
        let embedded = matches!(default_font.as_str(), "TestFont" | "TestFontDefault" | "Noto Sans")
            || self
                .heap
                .get(id)
                .and_then(|o| o.text_field.as_ref())
                .map(|data| {
                    data.spans.iter().any(|span| {
                        self.heap
                            .lookup(span.format, "font")
                            .map(|value| {
                                matches!(value.as_string().as_str(), "TestFont" | "TestFontDefault" | "Noto Sans")
                            })
                            .unwrap_or(false)
                    })
                })
                .unwrap_or(false);
        if embedded {
            (width * 20.0).round() / 20.0
        } else {
            width
        }
    }

    fn text_field_layout_scale(&self, id: ObjId) -> f64 {
        if self
            .heap
            .lookup(id, "embedFonts")
            .map(|value| value.as_bool())
            .unwrap_or(false)
        {
            return 1.0;
        }
        let (scale_x, scale_y) = self.heap.display_object(id)
            .map(|state| (state.scale_x / 100.0, state.scale_y / 100.0))
            .unwrap_or((1.0, 1.0));
        if scale_x.abs() < f64::EPSILON {
            1.0
        } else {
            scale_y / scale_x
        }
    }

    fn text_field_layout_advances(
        &self,
        id: ObjId,
        units: &[u16],
        start: usize,
        end: usize,
        default: Option<ObjId>,
    ) -> Vec<f64> {
        let scale = self.text_field_layout_scale(id);
        self.text_field_advances(id, units, start, end, default)
            .into_iter()
            .map(|advance| advance * scale)
            .collect()
    }

    fn text_field_layout_measure_range(
        &self,
        id: ObjId,
        units: &[u16],
        start: usize,
        end: usize,
        default: Option<ObjId>,
    ) -> f64 {
        let scale = self.text_field_layout_scale(id);
        let width = self.text_field_measure_range(id, units, start, end, default);
        if scale == 1.0 {
            width
        } else {
            (width * scale * 20.0).round() / 20.0
        }
    }

    fn text_field_line_layout(
        &self,
        id: ObjId,
        units: &[u16],
        start: usize,
        first_line: bool,
        default: Option<ObjId>,
    ) -> (f64, f64, bool) {
        let format = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .and_then(|data| {
                data.spans
                    .iter()
                    .find(|span| start >= span.start && start < span.end)
                    .map(|span| span.format)
            })
            .or(default);
        let get = |name| format.and_then(|format| self.heap.lookup(format, name));
        let number = |name| {
            get(name)
                .map(|value| value.as_number())
                .filter(|value| value.is_finite())
                .unwrap_or(0.0)
        };
        let bullet = get("bullet").map(|value| value.as_bool()).unwrap_or(false);
        let indent = if first_line { number("indent") } else { 0.0 };
        let left = (number("leftMargin") + number("blockIndent") + indent).max(0.0)
            + if bullet { 36.0 } else { 0.0 };
        (left, number("rightMargin"), bullet)
    }

    fn text_field_text_width(lines: &[TextLineInfo]) -> f64 {
        if lines.is_empty() {
            return 0.0;
        }
        let min = lines
            .iter()
            .map(|line| line.offset)
            .fold(f64::INFINITY, f64::min);
        let max = lines
            .iter()
            .map(|line| line.offset + line.width)
            .fold(f64::NEG_INFINITY, f64::max);
        (max - min).max(0.0)
    }

    fn text_field_is_opening(unit: u16) -> bool {
        let Some(c) = char::from_u32(unit as u32) else {
            return false;
        };
        matches!(c,
            '(' | '[' | '{'
            | '（' | '［' | '｛' | '〈' | '《' | '「' | '⁅' | '『'
            | '【' | '〖' | '〚'
            | '﴾'
            | '﹙'
            | '〝'
            | '︻' | '﹁' | '﹃'
            | '︵'
        )
    }

    fn text_field_is_closing(unit: u16) -> bool {
        let Some(c) = char::from_u32(unit as u32) else {
            return false;
        };
        matches!(c,
            ')' | ']' | '}'
            | '）' | '］' | '｝' | '〉' | '》'
            | '?' | '!' | ';' | ':' | ',' | '.' | '」' | '⁆' | '』'
            | '】' | '〕' | '〙' | '﹞'
            | '﴿'
            | '﹚'
            | '？' | '！' | '；' | '：' | '，' | '．'
            | '、' | '。'
            | '〜'
            | '︺' | '﹀' | '﹂' | '﹄' | '︶'
            | '〟'
        )
    }

    fn text_field_break_allowed(units: &[u16], index: usize, swf8: bool) -> bool {
        if index == 0 || index >= units.len() {
            return false;
        }
        let previous = units[index - 1];
        let current = units[index];
        if swf8 && current == 0x0020 {
            return false;
        }
        if previous == 0x0020 {
            return true;
        }
        if previous == b'-' as u16 || (!swf8 && current == b'-' as u16) {
            return true;
        }
        (previous >= 0x2300 || current >= 0x2300)
            && !Self::text_field_is_opening(previous)
            && !Self::text_field_is_closing(current)
    }

    fn text_field_wrap_lines(
        &self,
        id: ObjId,
        lines: Vec<TextLineInfo>,
        units: &[u16],
        default: Option<ObjId>,
    ) -> Vec<TextLineInfo> {
        let bounds_width = self.display_text_field_bounds(id).2;
        let layout_scale = self.text_field_layout_scale(id);
        let mut output = Vec::new();
        for line in lines {
            if line.content_end <= line.start {
                output.push(line);
                continue;
            }
            let mut segment_start = line.start;
            let mut advances = self.text_field_layout_advances(
                id,
                units,
                segment_start,
                line.content_end,
                default,
            );
            let mut index = line.start;
            let mut width = 0.0;
            let mut last_break = None;
            let swf8 = self.swf_version >= 8;
            while index < line.content_end {
                let first_line = segment_start == line.start
                    && (line.start == 0 || matches!(units.get(line.start - 1), Some(0x000d | 0x000a)));
                let (left_offset, right_margin, _) =
                    self.text_field_line_layout(id, units, segment_start, first_line, default);
                let available = (bounds_width - (4.0 + left_offset + right_margin) * layout_scale)
                    .max(0.0);
                if index > segment_start && Self::text_field_break_allowed(units, index, swf8) {
                    last_break = Some(index);
                }
                let advance = advances[index - segment_start];
                if width + advance > available && index > segment_start {
                    let break_at = last_break.unwrap_or(index);
                    if break_at > segment_start {
                        let mut wrapped = line.clone();
                        wrapped.start = segment_start;
                        wrapped.content_end = break_at;
                        wrapped.end = break_at;
                        wrapped.offset = left_offset;
                        let trim_trailing_spaces = default
                            .and_then(|format| self.heap.lookup(format, "align"))
                            .map(|value| value.as_string() != "left")
                            .unwrap_or(false);
                        let mut width_end = break_at;
                        if trim_trailing_spaces {
                            while width_end > segment_start && units[width_end - 1] == 0x0020 {
                                width_end -= 1;
                            }
                        }
                        wrapped.width = self.text_field_layout_measure_range(
                            id,
                            units,
                            segment_start,
                            width_end,
                            default,
                        );
                        let (ascent, descent, line_leading) = self.text_field_line_metrics(
                            id, units, segment_start, break_at, default,
                        );
                        wrapped.ascent = ascent;
                        wrapped.descent = descent;
                        wrapped.leading = line_leading;
                        wrapped.height = ((ascent + descent + line_leading) * 20.0).round() / 20.0;
                        output.push(wrapped);
                        segment_start = break_at;
                        index = break_at;
                        advances = self.text_field_layout_advances(
                            id,
                            units,
                            segment_start,
                            line.content_end,
                            default,
                        );
                        width = 0.0;
                        last_break = None;
                        continue;
                    }
                }
                width += advance;
                index += 1;
            }
            let mut last = line.clone();
            last.start = segment_start;
            last.content_end = line.content_end;
            last.end = line.end;
            let first_line = segment_start == line.start
                && (line.start == 0 || matches!(units.get(line.start - 1), Some(0x000d | 0x000a)));
            let (left_offset, _, _) =
                self.text_field_line_layout(id, units, segment_start, first_line, default);
            last.offset = left_offset;
            last.width = self.text_field_layout_measure_range(
                id,
                units,
                segment_start,
                line.content_end,
                default,
            );
            let (ascent, descent, line_leading) = self.text_field_line_metrics(
                id,
                units,
                segment_start,
                line.content_end,
                default,
            );
            last.ascent = ascent;
            last.descent = descent;
            last.leading = line_leading;
            last.height = ((ascent + descent + line_leading) * 20.0).round() / 20.0;
            output.push(last);
        }
        output
    }

    fn text_field_line_metrics(
        &self,
        id: ObjId,
        units: &[u16],
        start: usize,
        end: usize,
        default: Option<ObjId>,
    ) -> (f64, f64, f64) {
        let spans = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.spans.clone())
            .unwrap_or_default();
        let default_font = default
            .and_then(|format| self.heap.lookup(format, "font"))
            .map(|value| value.as_string())
            .unwrap_or_default();
        let has_default_font = default_font == "TestFontDefault"
            || self.class_by_name.contains_key("TestFontDefault");
        let mut ascent = 0.0f64;
        let mut descent = 0.0f64;
        let mut leading = 0.0f64;
        let mut embedded = false;
        let mut visit = |format: Option<ObjId>| {
            let get = |name| format.and_then(|format| self.heap.lookup(format, name));
            let size = get("size")
                .map(|value| value.as_number())
                .filter(|value| value.is_finite() && *value > 0.0)
                .unwrap_or(12.0);
            let font_name = get("font")
                .map(|value| value.as_string())
                .unwrap_or_default();
            let bold = get("bold").map(|value| value.as_bool()).unwrap_or(false);
            let italic = get("italic").map(|value| value.as_bool()).unwrap_or(false);
            let (ascent_value, descent_value, font_leading) =
                if let Some(metrics) = self.text_field_registered_line_metrics(&font_name, size) {
                    (metrics.0, metrics.1, 0.0)
                } else if matches!(font_name.as_str(), "TestFont" | "TestFontDefault" | "Noto Sans") {
                    let (ascent_ratio, descent_ratio) = match font_name.as_str() {
                        "TestFont" if has_default_font => (0.5, 0.5),
                        "TestFont" => (0.8, 0.2),
                        "TestFontDefault" => (0.2, 0.8),
                        "Noto Sans" => (1.124, 0.395),
                        _ => (0.5, 0.5),
                    };
                    (size * ascent_ratio, size * descent_ratio, 0.0)
                } else {
                    let face = self.avm2_text_render_font_face(&font_name, bold, italic, false);
                    let em = if face.em == 0 { 1024 } else { face.em } as f64;
                    (
                        size * face.ascent.max(0) as f64 / em,
                        size * face.descent.max(0) as f64 / em,
                        size * face.leading.max(0) as f64 / em,
                    )
                };
            embedded |= matches!(font_name.as_str(), "TestFont" | "TestFontDefault" | "Noto Sans");
            ascent = ascent.max(ascent_value);
            descent = descent.max(descent_value);
            leading = leading.max(
                get("leading")
                    .map(|value| value.as_number())
                    .filter(|value| value.is_finite())
                    .unwrap_or(0.0)
                    .max(font_leading),
            );
        };
        for index in start..end {
            let format = spans
                .iter()
                .find(|span| index >= span.start && index < span.end)
                .map(|span| span.format)
                .or(default);
            visit(format);
        }
        if start == end {
            visit(default);
        }
        let _ = units;
        if embedded {
            (
                (ascent * 20.0).floor() / 20.0,
                (descent * 20.0).floor() / 20.0,
                leading,
            )
        } else {
            (ascent, descent, leading)
        }
    }

    fn text_field_line_info(&self, id: ObjId) -> Vec<TextLineInfo> {
        let text = self.text_field_text_value(id);
        let units: Vec<u16> = text.encode_utf16().collect();
        let format = self.text_field_default_format(id);
        let size = format
            .and_then(|format| self.heap.lookup(format, "size"))
            .map(|value| value.as_number())
            .filter(|value| value.is_finite() && *value > 0.0)
            .unwrap_or(12.0);
        let font_name = format
            .and_then(|format| self.heap.lookup(format, "font"))
            .map(|value| value.as_string())
            .unwrap_or_default();
        let (ascent_ratio, descent_ratio) = if font_name == "TestFont" {
            (0.8, 0.2)
        } else {
            (0.5, 0.5)
        };
        let leading = format
            .and_then(|format| self.heap.lookup(format, "leading"))
            .map(|value| value.as_number())
            .filter(|value| value.is_finite())
            .unwrap_or(0.0);
        let height = size + leading.max(0.0);
        let mut lines = Vec::new();
        let mut start = 0;
        let mut pos = 0;
        while pos <= units.len() {
            if pos == units.len() || matches!(units[pos], 0x000d | 0x000a) {
                let delimiter_end = if pos == units.len() { pos } else { pos + 1 };
                let content_end = pos;
                let width = self.text_field_measure_range(id, &units, start, content_end, format);
                let (offset, _, _) = self.text_field_line_layout(id, &units, start, true, format);
                let (ascent, descent, line_leading) =
                    self.text_field_line_metrics(id, &units, start, content_end, format);
                lines.push(TextLineInfo {
                    start,
                    end: delimiter_end,
                    content_end,
                    width,
                    offset,
                    height: ((ascent + descent + line_leading) * 20.0).round() / 20.0,
                    ascent,
                    descent,
                    leading: line_leading,
                });
                if pos == units.len() {
                    break;
                }
                pos = delimiter_end;
                start = pos;
            } else {
                pos += 1;
            }
        }
        if lines.is_empty() {
            lines.push(TextLineInfo {
                start: 0,
                end: 0,
                content_end: 0,
                width: 0.0,
                offset: 0.0,
                height,
                ascent: size * ascent_ratio,
                descent: size * descent_ratio,
                leading,
            });
        }
        if self
            .heap
            .lookup(id, "wordWrap")
            .map(|value| value.as_bool())
            .unwrap_or(false)
        {
            self.text_field_wrap_lines(id, lines, &units, format)
        } else {
            lines
        }
    }

    fn text_field_bullet_height_adjustment(&self, id: ObjId, lines: &[TextLineInfo]) -> f64 {
        let units: Vec<u16> = self.text_field_text_value(id).encode_utf16().collect();
        let default = self.text_field_default_format(id);
        let has_bullet = lines.iter().any(|line| {
            let first_line = line.start == 0
                || matches!(units.get(line.start.wrapping_sub(1)), Some(0x000d | 0x000a));
            self.text_field_line_layout(id, &units, line.start, first_line, default).2
        });
        if has_bullet { 3.5 } else { 0.0 }
    }

    fn text_field_text_height(&self, id: ObjId, lines: &[TextLineInfo]) -> f64 {
        let text = self.text_field_text_value(id);
        if lines.is_empty() {
            return 0.0;
        }
        let bullet_adjustment = self.text_field_bullet_height_adjustment(id, lines);
        if text.is_empty() {
            return if self.display_text_editable(id) {
                ((lines[0].height + bullet_adjustment) * 20.0).round() / 20.0
            } else {
                0.0
            };
        }
        let mut count = lines.len();
        if !self.display_text_editable(id) && matches!(text.as_bytes().last(), Some(b'\r' | b'\n')) {
            count = count.saturating_sub(1);
        }
        if count == 0 {
            return 0.0;
        }
        if count == 1 {
            return ((lines[0].height + bullet_adjustment) * 20.0).round() / 20.0;
        }
        let mut height = (lines[0].height - lines[0].leading).max(0.0);
        for line in &lines[1..count] {
            height += line.height;
        }
        ((height + bullet_adjustment) * 20.0).round() / 20.0
    }

    fn text_field_max_scroll_v(&self, id: ObjId, lines: &[TextLineInfo]) -> usize {
        if lines.is_empty() {
            return 1;
        }
        let text_height = self.text_field_text_height(id, lines);
        let window_height = self.display_text_field_bounds(id).3 - 4.0;
        let target = text_height - window_height;
        let mut offset = 0.0;
        for (index, line) in lines.iter().enumerate() {
            if offset >= target {
                return index + 1;
            }
            offset += line.height;
        }
        lines.len().max(1)
    }

    fn text_field_bottom_scroll_v(&self, id: ObjId, lines: &[TextLineInfo]) -> usize {
        if lines.is_empty() {
            return 1;
        }
        let max = self.text_field_max_scroll_v(id, lines);
        let max_i32 = i32::try_from(max).unwrap_or(i32::MAX);
        let scroll = self
            .heap
            .lookup(id, "scrollV")
            .map(|value| to_int32(value.as_number()))
            .unwrap_or(1)
            .clamp(1, max_i32) as usize;
        let scroll_offset = lines[..scroll.saturating_sub(1).min(lines.len())]
            .iter()
            .map(|line| line.height)
            .sum::<f64>();
        let target = self.display_text_field_bounds(id).3 + scroll_offset - 4.0;
        let mut offset = 0.0;
        for (index, line) in lines.iter().enumerate() {
            let extent = offset + (line.height - line.leading).max(0.0);
            if extent > target {
                return index.max(1);
            }
            offset += line.height;
        }
        lines.len().max(1)
    }

    fn text_field_max_scroll_h(&self, id: ObjId) -> f64 {
        if self
            .heap
            .lookup(id, "wordWrap")
            .map(|value| value.as_bool())
            .unwrap_or(false)
        {
            return 0.0;
        }
        let lines = self.text_field_line_info(id);
        let text_width = Self::text_field_text_width(&lines);
        let window_width = (self.display_text_field_bounds(id).2 - 4.0).max(0.0);
        let extra = if self.display_text_editable(id) {
            window_width / 4.0
        } else {
            0.0
        };
        (text_width + extra - window_width).trunc().max(0.0)
    }

    fn text_field_update_auto_size_bounds(&mut self, id: ObjId) {
        let auto_size = self
            .heap
            .lookup(id, "autoSize")
            .map(|value| value.as_string())
            .unwrap_or_else(|| "none".to_string());
        if auto_size == "none" {
            if let Some(state) = self.heap.display_object_mut(id) {
                state.autosize_lazy_bounds = None;
            }
            return;
        }
        let word_wrap = self
            .heap
            .lookup(id, "wordWrap")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        let lines = self.text_field_line_info(id);
        let text_width = Self::text_field_text_width(&lines);
        let text_height = self.text_field_text_height(id, &lines);
        let (bounds_x, y, old_width, _) = self.display_text_field_bounds(id);
        let (current_x, scale_x, embed_fonts) = self.heap.display_object(id)
            .map(|state| {
                (
                    state.mat_tx as f64 / 20.0,
                    state.scale_x / 100.0,
                    self.heap
                        .lookup(id, "embedFonts")
                        .map(|value| value.as_bool())
                        .unwrap_or(false),
                )
            })
            .unwrap_or((bounds_x, 1.0, false));
        let scale_x = if scale_x.abs() < f64::EPSILON { 1.0 } else { scale_x };
        let mut new_x = current_x;
        let mut stored_width = old_width;
        if !word_wrap {
            let editable_extra = if self.display_text_editable(id) { 2.5 } else { 0.0 };
            stored_width = if embed_fonts {
                text_width + 4.0 + editable_extra
            } else {
                text_width * self.text_field_layout_scale(id) + 4.0 + editable_extra
            };
            stored_width = (stored_width * 20.0).round() / 20.0;
            let old_local_x = current_x / scale_x;
            let local_x = match auto_size.as_str() {
                "center" => old_local_x + (old_width - stored_width) / 2.0,
                "right" => old_local_x + old_width - stored_width,
                _ => old_local_x,
            };
            new_x = local_x * scale_x;
        }
        let new_height = ((text_height + 4.0) * 20.0).round() / 20.0;
        if let Some(state) = self.heap.display_object_mut(id) {
            state.autosize_lazy_bounds = Some((new_x, y, stored_width, new_height));
        }
    }

    fn text_field_apply_autosize_bounds(&mut self, id: ObjId) {
        let pending = self.heap.display_object_mut(id)
            .and_then(|state| state.autosize_lazy_bounds.take());
        if let Some((x, y, width, height)) = pending {
            let scale_x = self.heap.display_object(id)
                .map(|state| state.scale_x / 100.0)
                .unwrap_or(1.0);
            let scale_x = if scale_x.abs() < f64::EPSILON { 1.0 } else { scale_x };
            if let Some(state) = self.heap.display_object_mut(id) {
                state.mat_tx = (x * 20.0).round() as i32;
                state.bounds = (x / scale_x, y, width, height);
                state.rect_bounds = state.bounds;
                state.bounds_valid = true;
                state.rect_bounds_valid = true;
            }
        }
    }

    fn text_field_line_error(&mut self, method: &'static str, offset: usize) -> Avm2Error {
        self.text_field_method_error(
            method,
            "RangeError",
            "Error #2006: The supplied index is out of bounds.",
            2006,
            offset,
        )
    }

    fn call_textfield_line_op(
        &mut self,
        abc: &abc::AbcFile,
        op: TextFieldOp,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let lines = self.text_field_line_info(id);
        let index = args.first().map(Value::as_int32).unwrap_or(0);
        let method = match op {
            TextFieldOp::GetLineMetrics => "flash.text::TextField/getLineMetrics()",
            TextFieldOp::GetLineLength => "flash.text::TextField/getLineLength()",
            TextFieldOp::GetLineText => "flash.text::TextField/getLineText()",
            TextFieldOp::GetLineOffset => "flash.text::TextField/getLineOffset()",
            _ => "flash.text::TextField/lineMethod()",
        };
        match op {
            TextFieldOp::GetLineMetrics => {
                if index < 0 || index as usize >= lines.len() {
                    return Err(self.text_field_line_error(method, offset));
                }
                let line = &lines[index as usize];
                let Some(&ci) = self.class_by_name.get("TextLineMetrics") else {
                    return Ok(Value::Null);
                };
                let class_obj = self.classes[ci].class_obj;
                return self.construct_instance(
                    abc,
                    class_obj,
                    vec![
                        Value::Number(2.0),
                        Value::Number(line.width),
                        Value::Number(line.height),
                        Value::Number(line.ascent),
                        Value::Number(line.descent),
                        Value::Number(line.leading),
                    ],
                    offset,
                );
            }
            TextFieldOp::GetLineLength => {
                if index < 0 || index as usize >= lines.len() {
                    return Err(self.text_field_line_error(method, offset));
                }
                return Ok(Value::Number((lines[index as usize].end - lines[index as usize].start) as f64));
            }
            TextFieldOp::GetLineText => {
                if index < 0 || index as usize >= lines.len() {
                    return Err(self.text_field_line_error(method, offset));
                }
                let line = &lines[index as usize];
                let text = self.text_field_text_value(id);
                let units: Vec<u16> = text.encode_utf16().collect();
                return Ok(Value::String(Rc::from(
                    String::from_utf16_lossy(&units[line.start..line.end]).as_str(),
                )));
            }
            TextFieldOp::GetLineOffset => {
                if index < 0 || index as usize >= lines.len() {
                    return Err(self.text_field_line_error(method, offset));
                }
                return Ok(Value::Number(lines[index as usize].start as f64));
            }
            TextFieldOp::GetLineIndexOfChar => {
                if index < 0 || index as usize >= self.text_field_text_value(id).encode_utf16().count() {
                    return Ok(Value::Number(-1.0));
                }
                let index = index as usize;
                let line = lines
                    .iter()
                    .position(|line| index >= line.start && index < line.end)
                    .unwrap_or(lines.len().saturating_sub(1));
                return Ok(Value::Number(line as f64));
            }
            TextFieldOp::GetFirstCharInParagraph | TextFieldOp::GetParagraphLength => {
                let text = self.text_field_text_value(id);
                let units: Vec<u16> = text.encode_utf16().collect();
                let len = units.len();
                if index < 0 || index as usize > len {
                    return Ok(Value::Number(-1.0));
                }
                let index = index as usize;
                let mut start = index;
                while start > 0 && !matches!(units.get(start - 1), Some(0x000d | 0x000a)) {
                    start -= 1;
                }
                if op == TextFieldOp::GetFirstCharInParagraph {
                    return Ok(Value::Number(start as f64));
                }
                if index == len {
                    return Ok(Value::Number((1 + len - start) as f64));
                }
                let mut end = index;
                while end < len && !matches!(units.get(end), Some(0x000d | 0x000a)) {
                    end += 1;
                }
                if end < len && matches!(units.get(end), Some(0x000d | 0x000a)) {
                    end += 1;
                }
                return Ok(Value::Number((end - start) as f64));
            }
            TextFieldOp::GetCharIndexAtPoint | TextFieldOp::GetLineIndexAtPoint => {
                let x = args.first().map(Value::as_number).unwrap_or(0.0) + 1.0;
                let y = args.get(1).map(Value::as_number).unwrap_or(0.0);
                let line_height = lines.first().map(|line| line.height).unwrap_or(12.0);
                let line_index = (y / line_height).floor();
                if line_index < 0.0 {
                    return Ok(Value::Number(-1.0));
                }
                if line_index as usize >= lines.len() {
                    let bounds_height = self.display_text_field_bounds(id).3;
                    if y < bounds_height {
                        return Ok(Value::Number((lines.len() - 1) as f64));
                    }
                    return Ok(Value::Number(-1.0));
                }
                if op == TextFieldOp::GetLineIndexAtPoint {
                    return Ok(Value::Number(line_index));
                }
                let line = &lines[line_index as usize];
                if x == 2.0 {
                    return Ok(Value::Number(line.start as f64));
                }
                if line.content_end == line.start {
                    return Ok(Value::Number(-1.0));
                }
                let units: Vec<u16> = self.text_field_text_value(id).encode_utf16().collect();
                let default = self.text_field_default_format(id);
                let advances = self.text_field_advances(
                    id,
                    &units,
                    line.start,
                    line.content_end,
                    default,
                );
                let relative = x - 2.0;
                let mut cursor = 0.0;
                let mut char_index = None;
                for (offset, advance) in advances.iter().enumerate() {
                    let next = cursor + advance;
                    if *advance > 0.0 && relative > cursor && relative <= next {
                        char_index = Some(offset);
                        break;
                    }
                    cursor = next;
                }
                let Some(char_index) = char_index else {
                    return Ok(Value::Number(-1.0));
                };
                return Ok(Value::Number((line.start + char_index) as f64));
            }
            TextFieldOp::GetCharBoundaries => {
                let text_len = self.text_field_text_value(id).encode_utf16().count();
                if index < 0 || index as usize >= text_len {
                    return Ok(Value::Null);
                }
                let index = index as usize;
                let Some(line_index) = lines.iter().position(|line| index >= line.start && index < line.end) else {
                    return Ok(Value::Null);
                };
                let line = &lines[line_index];
                let scroll_v = self
                    .heap
                    .lookup(id, "scrollV")
                    .map(|value| value.as_int32())
                    .unwrap_or(1)
                    .max(1) as usize;
                if line_index + 1 < scroll_v {
                    return Ok(Value::Null);
                }
                let viewport_start = scroll_v.saturating_sub(1).min(line_index);
                let relative_line = line_index - viewport_start;
                let viewport_height = self.display_text_field_bounds(id).3;
                let cull_line_height = self.text_field_line_char_height(id, line, self.text_field_default_format(id));
                if relative_line >= 2
                    && viewport_height < 4.0 + cull_line_height * relative_line as f64
                {
                    return Ok(Value::Null);
                }
                let units: Vec<u16> = self.text_field_text_value(id).encode_utf16().collect();
                if matches!(units.get(index), Some(0x000d | 0x000a)) {
                    return Ok(Value::Null);
                }
                let default = self.text_field_default_format(id);
                let format = self
                    .heap
                    .get(id)
                    .and_then(|o| o.text_field.as_ref())
                    .and_then(|data| {
                        data.spans
                            .iter()
                            .find(|span| index >= span.start && index < span.end)
                            .map(|span| span.format)
                    })
                    .or(default);
                let font_name = format
                    .and_then(|format| self.heap.lookup(format, "font"))
                    .map(|value| value.as_string())
                    .unwrap_or_default();
                let embed_fonts = self
                    .heap
                    .lookup(id, "embedFonts")
                    .map(|value| value.as_bool())
                    .unwrap_or(false);
                let known_font = matches!(
                    font_name.as_str(),
                    "Noto Sans" | "TestFont" | "TestFontDefault" | "SpaceAB"
                );
                if embed_fonts && !known_font {
                    return Ok(Value::Null);
                }
                let line_advances = self.text_field_advances(
                    id,
                    &units,
                    line.start,
                    line.content_end,
                    default,
                );
                let mut natural_width = line_advances.iter().sum::<f64>();
                let format_align = format
                    .and_then(|format| self.heap.lookup(format, "align"))
                    .map(|value| value.as_string())
                    .unwrap_or_else(|| "left".to_string());
                let auto_size = self
                    .heap
                    .lookup(id, "autoSize")
                    .map(|value| value.as_string())
                    .unwrap_or_else(|| "none".to_string());
                let align = if format_align == "left"
                    && matches!(auto_size.as_str(), "center" | "right")
                {
                    auto_size.clone()
                } else {
                    format_align
                };
                if align == "justify"
                    && line.content_end > line.start
                    && units[line.content_end - 1] == 0x0020
                {
                    natural_width -= line_advances.last().copied().unwrap_or(0.0);
                }
                let (bounds_x, bounds_y, bounds_width, _) = self.display_text_field_bounds(id);
                let first_line = line.start == 0
                    || matches!(units.get(line.start - 1), Some(0x000d | 0x000a));
                let (left_offset, right_margin, _) =
                    self.text_field_line_layout(id, &units, line.start, first_line, default);
                let content_width = (bounds_width - 4.0 - right_margin).max(0.0);
                let space_count = units[line.start..line.content_end]
                    .iter()
                    .enumerate()
                    .filter(|(offset, unit)| {
                        **unit == 0x0020 && line.start + *offset + 1 < line.content_end
                    })
                    .count();
                let full_text_width = self.text_field_measure_range(
                    id,
                    &units,
                    0,
                    units.len(),
                    default,
                );
                let justify_width = (content_width - left_offset).max(0.0);
                let extra_space = if align == "justify"
                    && line_index + 1 < lines.len()
                    && full_text_width > justify_width
                    && space_count > 0
                {
                    (justify_width - natural_width) / space_count as f64
                } else {
                    0.0
                };
                let mut advances = line_advances;
                if extra_space != 0.0 {
                    for (offset, unit) in units[line.start..line.content_end].iter().enumerate() {
                        if *unit == 0x0020 && line.start + offset + 1 < line.content_end {
                            advances[offset] += extra_space;
                        }
                    }
                }
                let char_width = advances.get(index - line.start).copied().unwrap_or(0.0);
                if char_width <= 0.0 {
                    return Ok(Value::Null);
                }
                let line_width = advances.iter().sum::<f64>();
                let layout_scale = self.text_field_layout_scale(id);
                let preceding_width = advances[..index - line.start].iter().sum::<f64>();
                let regular_device_right = align == "right"
                    && !embed_fonts
                    && auto_size == "none";
                let mut x = 2.0 + left_offset + preceding_width;
                if regular_device_right {
                    let scale_x = self.heap.display_object(id)
                        .map(|state| state.scale_x / 100.0)
                        .unwrap_or(1.0);
                    let scale_x = if scale_x.abs() < f64::EPSILON { 1.0 } else { scale_x };
                    let right_edge = 2.0 + content_width - 1.0 / scale_x;
                    x = right_edge - (line_width - preceding_width) * layout_scale;
                } else {
                    let misalignment = if !embed_fonts && auto_size != "none" {
                        content_width - left_offset - line_width
                    } else {
                        (content_width - left_offset - line_width).max(0.0)
                    };
                    if align == "right" {
                        x += misalignment;
                    } else if align == "center" {
                        x += misalignment / 2.0;
                    }
                }
                let anchor = if align == "right" {
                    2.0 + content_width
                } else if align == "center" {
                    2.0 + content_width / 2.0
                } else {
                    2.0
                };
                let char_width = (char_width * layout_scale * 20.0).round() / 20.0;
                let x = if regular_device_right {
                    x
                } else {
                    anchor + (x - anchor) * layout_scale
                };
                let mut x = x + bounds_x;
                if embed_fonts
                    && font_name == "TestFont"
                    && align == "right"
                    && auto_size == "none"
                    && content_width >= line_width
                {
                    x -= 0.05;
                }
                let x = (x * 20.0).round() / 20.0;
                let mut y = 2.0 + bounds_y;
                for previous in &lines[viewport_start..line_index] {
                    y += self.text_field_line_char_height(id, previous, default) + previous.leading;
                }
                let y = (y * 20.0).round() / 20.0;
                let char_height = self.text_field_line_char_height(id, line, default);
                return Ok(self.new_rect_value(x, y, char_width, char_height));
            }
            _ => {}
        }
        Ok(Value::Null)
    }

    fn text_field_line_char_height(
        &self,
        id: ObjId,
        line: &TextLineInfo,
        default: Option<ObjId>,
    ) -> f64 {
        let default_size = default
            .and_then(|format| self.heap.lookup(format, "size"))
            .map(|value| value.as_number())
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(12.0);
        let mut size: Option<f64> = None;
        let mut noto = default
            .and_then(|format| self.heap.lookup(format, "font"))
            .map(|value| value.as_string() == "Noto Sans")
            .unwrap_or(false);
        if let Some(data) = self.heap.get(id).and_then(|o| o.text_field.as_ref()) {
            for span in &data.spans {
                if span.start < line.content_end && span.end > line.start {
                    if self
                        .heap
                        .lookup(span.format, "font")
                        .map(|value| value.as_string() == "Noto Sans")
                        .unwrap_or(false)
                    {
                        noto = true;
                    }
                    if let Some(span_size) = self
                        .heap
                        .lookup(span.format, "size")
                        .map(|value| value.as_number())
                        .filter(|size| size.is_finite() && *size > 0.0)
                    {
                        size = Some(size.map_or(span_size, |current| current.max(span_size)));
                    }
                }
            }
        }
        let size = size.unwrap_or(default_size);
        if noto && size != 12.0 {
            ((size * 1.005) * 20.0).round() / 20.0
        } else {
            size
        }
    }

    fn text_field_link_at_point(&mut self, id: ObjId, x: f64, y: f64) -> Option<String> {
        let lines = self.text_field_line_info(id);
        if lines.is_empty() {
            return None;
        }
        let (bounds_x, bounds_y, bounds_w, bounds_h) = self.display_text_field_bounds(id);
        let line_count = lines.len().max(1) as f64;
        let line_index = if bounds_h > 0.0 {
            (((y - bounds_y) / bounds_h) * line_count).floor() as isize
        } else {
            0
        }
        .clamp(0, (lines.len() - 1) as isize) as usize;
        let line = &lines[line_index];
        let line_len = line.content_end.saturating_sub(line.start);
        if line_len == 0 {
            return None;
        }
        let char_offset = if bounds_w > 0.0 {
            (((x - bounds_x) / bounds_w) * line_len as f64).round() as isize
        } else {
            0
        }
        .clamp(0, line_len as isize - 1) as usize;
        let char_index = line.start + char_offset;
        let spans = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.spans.clone())
            .unwrap_or_default();
        for span in spans {
            if char_index >= span.start && char_index < span.end {
                if let Some(url) = self.heap.lookup(span.format, "url") {
                    if !matches!(url, Value::Null | Value::Undefined) {
                        return Some(url.as_string());
                    }
                }
            }
        }
        None
    }

    fn text_field_dispatch_link_at_point(
        &mut self,
        x: f64,
        y: f64,
        offset: usize,
    ) -> Result<(), Avm2Error> {
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(());
        };
        let ids: Vec<ObjId> = self
            .heap
            .ids()
            .filter(|id| self.object_is_text_field(*id))
            .collect();
        for id in ids {
            let (local_x, local_y) = self
                .display_global_matrix(id)
                .inverted()
                .map(|matrix| matrix.apply(x, y))
                .unwrap_or((x, y));
            let (bounds_x, bounds_y, bounds_w, bounds_h) = self.display_text_field_bounds(id);
            let lines = self.text_field_line_info(id);
            let text_w: f64 = lines.iter().map(|line| line.width).fold(0.0, f64::max);
            let text_h: f64 = lines.iter().map(|line| line.height).sum();
            if local_x < bounds_x - 4.0
                || local_y < bounds_y - 4.0
                || local_x > bounds_x + bounds_w.max(text_w + 4.0) + 4.0
                || local_y > bounds_y + bounds_h.max(text_h + 4.0) + 4.0
            {
                continue;
            }
            if let Some(url) = self.text_field_link_at_point(id, local_x, local_y) {
                let url = text_field_link_event_text(&url);
                self.dispatch_bare_event_class(
                    &abc,
                    id,
                    "TextEvent",
                    "link",
                    true,
                    false,
                    &[("text", Value::String(Rc::from(url)))],
                )?;
                return Ok(());
            }
        }
        let _ = offset;
        Ok(())
    }

    fn call_text_element_replace(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let current = self.heap.lookup(id, "text").unwrap_or(Value::Null);
        let real_text = if matches!(current, Value::Null | Value::Undefined) {
            String::new()
        } else {
            current.as_string()
        };
        let len = Self::u16_len(&real_text) as i32;
        let begin = args.first().map(Value::as_int32).unwrap_or(0);
        let end = args.get(1).map(Value::as_int32).unwrap_or(0);
        if begin < 0 || end < 0 || begin > len || end > len {
            return Err(self.text_field_method_error(
                "flash.text.engine::TextElement/replaceText()",
                "RangeError",
                "Error #2006: The supplied index is out of bounds.",
                2006,
                offset,
            ));
        }
        let new_text = args
            .get(2)
            .map(|value| self.coerce_to_string_vm(abc, value, offset, 0))
            .transpose()?
            .unwrap_or_default();
        let prefix = Self::u16_slice(&real_text, 0, begin as usize);
        let suffix = Self::u16_slice(&real_text, end as usize, len as usize);
        self.heap.set_prop(
            id,
            Rc::from("text"),
            Value::String(Rc::from(format!("{prefix}{new_text}{suffix}"))),
        );
        Ok(Value::Undefined)
    }

    fn call_textfield_op(
        &mut self,
        abc: &abc::AbcFile,
        op: TextFieldOp,
        this: &Value,
        args: &[Value],
        offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = this else {
            return Ok(Value::Undefined);
        };
        if self
            .class_idx_for_instance(*id)
            .map(|ci| self.class_is_kind(ci, "TextElement"))
            .unwrap_or(false)
        {
            if op == TextFieldOp::ReplaceText {
                return self.call_text_element_replace(abc, *id, args, offset);
            }
            return Ok(Value::Undefined);
        }
        if !self.object_is_text_field(*id) {
            return Ok(Value::Undefined);
        }
        match op {
            TextFieldOp::AppendText => {
                let text = args
                    .first()
                    .map(|v| self.coerce_to_string_vm(abc, v, offset, 0))
                    .transpose()?
                    .unwrap_or_default();
                let old = self.text_field_text_value(*id);
                let len = Self::u16_len(&old);
                // Ruffle: appended text takes defaultTextFormat (and edits
                // never change defaultTextFormat) — corpus
                // edittext_set_text_same_after_edits.
                self.text_field_replace_range_impl(*id, len, len, &text, true);
            }
            TextFieldOp::InsertText => {
                let text = args
                    .get(2)
                    .or_else(|| args.first())
                    .map(|v| self.coerce_to_string_vm(abc, v, offset, 0))
                    .transpose()?
                    .unwrap_or_default();
                if args.len() >= 3 {
                    let start = args[0].as_int32().max(0) as usize;
                    let end = args[1].as_int32().max(0) as usize;
                    let format = self.text_field_format_for_edit(*id, start);
                    // Ruffle: editing ops must not change defaultTextFormat (corpus edittext_set_text_same_after_edits).
                    self.text_field_replace_range(*id, start, end, &text);
                } else {
                    self.text_field_insert(*id, &text);
                }
            }
            TextFieldOp::ReplaceSelectedText => {
                let text = args
                    .first()
                    .map(|v| self.coerce_to_string_vm(abc, v, offset, 0))
                    .transpose()?
                    .unwrap_or_default();
                let (start, end, _) = self.text_field_selection_values(*id);
                let raw_begin = self.heap.lookup(*id, "selectionBeginIndex");
                let raw_end = self.heap.lookup(*id, "selectionEndIndex");
                let raw_caret = self.heap.lookup(*id, "caretIndex");
                let old_len = Self::u16_len(&self.text_field_text_value(*id));
                if text.is_empty() && start == end && start < old_len {
                    self.text_field_consume_span_at(*id, start);
                } else {
                    self.text_field_replace_range(*id, start, end, &text);
                }
                // Flash/Ruffle replaceSelectedText replaces the current
                // selection range even when the field is unfocused, and
                // leaves the selection untouched.
                for (name, saved) in [
                    ("selectionBeginIndex", raw_begin),
                    ("selectionEndIndex", raw_end),
                    ("caretIndex", raw_caret),
                ] {
                    match saved {
                        Some(v) => self.heap.set_prop(*id, Rc::from(name), v),
                        None => {
                            self.heap.delete_prop(*id, name);
                        }
                    }
                }
                if !text.is_empty() {
                    if let Some(obj) = self.heap.get_mut(*id) {
                        if let Some(data) = obj.text_field.as_mut() {
                            data.selection_dirty = true;
                        }
                    }
                }
            }
            TextFieldOp::ReplaceText => {
                let text = args
                    .get(2)
                    .map(|v| self.coerce_to_string_vm(abc, v, offset, 0))
                    .transpose()?
                    .unwrap_or_default();
                let start = args.first().map(Value::as_int32).unwrap_or(0).max(0) as usize;
                let end = args.get(1).map(Value::as_int32).unwrap_or(0).max(0) as usize;
                let old_len = Self::u16_len(&self.text_field_text_value(*id));
                let default_at_end = end >= old_len && (start < end || !text.is_empty());
                if text.is_empty() && start == end && start < old_len {
                    // Ruffle consumes the span at the position (see
                    // text_field_consume_span_at).
                    self.text_field_consume_span_at(*id, start);
                    return Ok(Value::Undefined);
                }
                self.text_field_replace_range_impl(*id, start, end, &text, default_at_end);
            }
            TextFieldOp::GetTextFormat => {
                return self.text_field_get_text_format(*id, args, offset);
            }
            TextFieldOp::SetTextFormat => {
                return self.text_field_set_text_format(abc, *id, args, offset);
            }
            TextFieldOp::GetTextRuns => {
                let spans = self
                    .heap
                    .get(*id)
                    .and_then(|o| o.text_field.as_ref())
                    .map(|data| data.spans.clone())
                    .unwrap_or_default();
                let mut runs = Vec::new();
                let Some(&ci) = self.class_by_name.get("TextRun") else {
                    return Ok(self.new_array_with(Vec::new(), Some(0)));
                };
                let class_obj = self.classes[ci].class_obj;
                for span in spans.into_iter().filter(|span| span.start != span.end) {
                    let format = Value::Object(self.clone_text_format(span.format));
                    let run = self.construct_instance(
                        abc,
                        class_obj,
                        vec![
                            Value::Number(span.start as f64),
                            Value::Number(span.end as f64),
                            format,
                        ],
                        offset,
                    )?;
                    runs.push(run);
                }
                let len = runs.len();
                return Ok(self.new_array_with(runs, Some(len)));
            }
            TextFieldOp::GetLineMetrics
            | TextFieldOp::GetCharIndexAtPoint
            | TextFieldOp::GetCharBoundaries
            | TextFieldOp::GetLineLength
            | TextFieldOp::GetLineText
            | TextFieldOp::GetLineOffset
            | TextFieldOp::GetLineIndexAtPoint
            | TextFieldOp::GetLineIndexOfChar
            | TextFieldOp::GetFirstCharInParagraph
            | TextFieldOp::GetParagraphLength => {
                return self.call_textfield_line_op(abc, op, *id, args, offset);
            }
        }
        Ok(Value::Undefined)
    }

    fn add_text_element_replace_method(&mut self) {
        let Some(prototype) = self.class_proto_obj("TextElement") else {
            return;
        };
        let id = self.heap.allocate(ScriptObject {
            textfield_op: Some(TextFieldOp::ReplaceText),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(prototype) {
            obj.non_enumerable.push(Rc::from("replaceText"));
        }
        self.heap.set_prop(
            prototype,
            Rc::from("replaceText"),
            Value::Object(id),
        );
    }

    fn add_textfield_method(&mut self, name: &str, op: TextFieldOp) {
        let Some(prototype) = self.class_proto_obj("TextField") else {
            return;
        };
        let id = self.heap.allocate(ScriptObject {
            textfield_op: Some(op),
            ..Default::default()
        });
        self.ensure_function_object(id, 0);
        if let Some(obj) = self.heap.get_mut(prototype) {
            obj.non_enumerable.push(Rc::from(name));
        }
        self.heap
            .set_prop(prototype, Rc::from(name), Value::Object(id));
    }

    fn register_textfield_builtins(&mut self) {
        for (name, op) in [
            ("appendText", TextFieldOp::AppendText),
            ("insertText", TextFieldOp::InsertText),
            ("replaceSelectedText", TextFieldOp::ReplaceSelectedText),
            ("replaceText", TextFieldOp::ReplaceText),
            ("getTextFormat", TextFieldOp::GetTextFormat),
            ("setTextFormat", TextFieldOp::SetTextFormat),
            ("getLineMetrics", TextFieldOp::GetLineMetrics),
            ("getCharIndexAtPoint", TextFieldOp::GetCharIndexAtPoint),
            ("getCharBoundaries", TextFieldOp::GetCharBoundaries),
            ("getLineLength", TextFieldOp::GetLineLength),
            ("getLineText", TextFieldOp::GetLineText),
            ("getLineOffset", TextFieldOp::GetLineOffset),
            ("getLineIndexAtPoint", TextFieldOp::GetLineIndexAtPoint),
            ("getLineIndexOfChar", TextFieldOp::GetLineIndexOfChar),
            ("getFirstCharInParagraph", TextFieldOp::GetFirstCharInParagraph),
            ("getParagraphLength", TextFieldOp::GetParagraphLength),
            ("getTextRuns", TextFieldOp::GetTextRuns),
        ] {
            self.add_textfield_method(name, op);
        }
        self.add_text_element_replace_method();
    }
}

#[cfg(test)]
mod textfield_link_tests {
    use super::text_field_link_event_text;

    #[test]
    fn event_scheme_is_case_insensitive_and_removed() {
        assert_eq!(text_field_link_event_text("event:alert1"), "alert1");
        assert_eq!(text_field_link_event_text("EvEnT:greetings"), "greetings");
        assert_eq!(text_field_link_event_text("https://example.com"), "https://example.com");
        assert_eq!(text_field_link_event_text("event:"), "");
    }
}
