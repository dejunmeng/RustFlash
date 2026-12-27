impl Avm2 {
    fn text_field_text_value(&self, id: ObjId) -> String {
        self.heap
            .lookup(id, "text")
            .map(|v| v.as_string())
            .unwrap_or_default()
    }

    /// Return `(selection start, selection end, caret)` in UTF-16 code units.
    /// The public begin/end properties are ordered, while caretIndex retains
    /// the direction of the last selection endpoint.
    fn text_field_selection_values(&self, id: ObjId) -> (usize, usize, usize) {
        let len = Self::u16_len(&self.text_field_text_value(id));
        let read = |name: &str| {
            self.heap
                .lookup(id, name)
                .map(|v| v.as_number())
                .unwrap_or(0.0)
        };
        let clamp = |value: f64| {
            if !value.is_finite() || value <= 0.0 {
                0
            } else {
                (value as usize).min(len)
            }
        };
        let first = clamp(read("selectionBeginIndex"));
        let second = clamp(read("selectionEndIndex"));
        let caret = clamp(read("caretIndex"));
        (first.min(second), first.max(second), caret)
    }

    fn text_field_simple_prop(&self, id: ObjId, name: &str) -> Option<Value> {
        if !self.object_is_text_field(id) {
            return None;
        }
        let timeline = self.heap.display_object(id)
            .map(|d| d.instantiated_by_timeline)
            .unwrap_or(false);
        let was_static = self
            .heap
            .lookup(id, "was_static")
            .map(|value| value.as_bool())
            .unwrap_or(false);
        let default = match name {
            "antiAliasType" => Value::String(Rc::from(if timeline { "advanced" } else { "normal" })),
            "gridFitType" => Value::String(Rc::from("pixel")),
            "autoSize" => Value::String(Rc::from("none")),
            "type" => Value::String(Rc::from(if timeline && !was_static {
                "input"
            } else {
                "dynamic"
            })),
            "alwaysShowSelection" | "condenseWhite" | "wordWrap" | "multiline"
            | "displayAsPassword" | "embedFonts" | "background" | "border" => {
                Value::Bool(false)
            }
            "bottomScrollV" | "maxScrollV" => Value::Number(1.0),
            "textHeight" | "textWidth" | "scrollH" | "maxScrollH" | "maxScrollHDiff"
            | "sharpness" | "thickness" | "borderColor" => Value::Number(0.0),
            "backgroundColor" => Value::Number(0xFF_FFFF as f64),
            "textColor" => Value::Number(0.0),
            "accessibilityImplementation" | "accessibilityProperties" => Value::Null,
            "textInteractionMode" => Value::String(Rc::from("normal")),
            "useRichTextClipboard" => Value::Bool(false),
            "cacheAsBitmap" | "needsSoftKeyboard" => Value::Bool(false),
            "contextMenu" | "focusRect" | "loaderInfo" | "metaData"
            | "opaqueBackground" | "scale9Grid" | "scrollRect"
            | "softKeyboardInputAreaOfInterest" => Value::Null,
            "rotationX" | "rotationY" | "rotationZ" => Value::Number(0.0),
            "scaleZ" => Value::Number(1.0),
            _ => return None,
        };
        Some(self.heap.lookup(id, name).unwrap_or(default))
    }

    fn text_field_get_prop(&self, id: ObjId, name: &str) -> Value {
        let (start, end, caret) = self.text_field_selection_values(id);
        match name {
            "selectionBeginIndex" => Value::Number(start as f64),
            "selectionEndIndex" => Value::Number(end as f64),
            "caretIndex" => Value::Number(caret as f64),
            "selectedText" => {
                let text = self.text_field_text_value(id);
                Value::String(Rc::from(Self::u16_slice(&text, start, end)))
            }
            _ => Value::Undefined,
        }
    }

    fn text_field_set_range(&mut self, id: ObjId, from: usize, to: usize) {
        let len = Self::u16_len(&self.text_field_text_value(id));
        let from = from.min(len);
        let to = to.min(len);
        self.heap.set_prop(
            id,
            Rc::from("selectionBeginIndex"),
            Value::Number(from.min(to) as f64),
        );
        self.heap.set_prop(
            id,
            Rc::from("selectionEndIndex"),
            Value::Number(from.max(to) as f64),
        );
        self.heap
            .set_prop(id, Rc::from("caretIndex"), Value::Number(to as f64));
    }

    fn text_field_mouse_char_index(&self, id: ObjId, x: f64, y: f64) -> Option<usize> {
        let (x, y) = self
            .display_global_matrix(id)
            .inverted()
            .map(|matrix| matrix.apply(x, y))
            .unwrap_or((x, y));
        let lines = self.text_field_line_info(id);
        if lines.is_empty() {
            return None;
        }
        if y < 0.0 {
            return None;
        }
        let mut line_index = None;
        let mut top = 0.0;
        for (index, line) in lines.iter().enumerate() {
            if y < top + line.height {
                line_index = Some(index);
                break;
            }
            top += line.height;
        }
        let line_index = match line_index {
            Some(index) => index,
            None => {
                if y < self.display_text_field_bounds(id).3 {
                    lines.len() - 1
                } else {
                    return None;
                }
            }
        };
        let line = &lines[line_index];
        if line.content_end == line.start {
            return Some(line.start);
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
        let relative = x - line.offset;
        let mut result = 0usize;
        let mut cursor = 0.0;
        for (offset, advance) in advances.iter().enumerate() {
            if relative >= cursor {
                result = if relative > cursor + advance / 2.0 {
                    offset + 1
                } else {
                    offset
                };
            } else {
                break;
            }
            cursor += advance;
        }
        Some(line.start + result.min(line.content_end - line.start))
    }

    fn text_field_mouse_word_range(&self, id: ObjId, index: usize) -> (usize, usize) {
        let text = self.text_field_text_value(id);
        let units: Vec<u16> = text.encode_utf16().collect();
        let index = index.min(units.len());
        let is_word = |unit: u16| {
            unit == b'_' as u16
                || unit >= 0x80
                || (unit < 0x80 && (unit as u8 as char).is_alphanumeric())
        };
        let mut start = index;
        let mut end = index;
        while start > 0 && is_word(units[start - 1]) {
            start -= 1;
        }
        while end < units.len() && is_word(units[end]) {
            end += 1;
        }
        (start, end)
    }

    fn text_field_mouse_select_word(&mut self, id: ObjId, index: usize) {
        let (start, end) = self.text_field_mouse_word_range(id, index);
        self.text_field_set_range(id, start, end);
    }

    fn text_field_mouse_line_range(&self, id: ObjId, index: usize) -> Option<(usize, usize)> {
        let text = self.text_field_text_value(id);
        let units: Vec<u16> = text.encode_utf16().collect();
        if units.is_empty() {
            return Some((0, 0));
        }
        let index = index.min(units.len());
        let is_newline = |unit: u16| matches!(unit, 0x000d | 0x000a);
        let mut start = index;
        while start > 0 && !is_newline(units[start - 1]) {
            start -= 1;
        }
        let mut end = index;
        while end < units.len() && !is_newline(units[end]) {
            end += 1;
        }
        Some((start, end))
    }

    fn text_field_mouse_select_line(&mut self, id: ObjId, index: usize) {
        if let Some((start, end)) = self.text_field_mouse_line_range(id, index) {
            self.text_field_set_range(id, start, end);
        }
    }

    fn text_field_mouse_down(&mut self, id: ObjId, x: f64, y: f64, click_index: Option<u32>) {
        if !self
            .heap
            .lookup(id, "selectable")
            .map(|value| value.as_bool())
            .unwrap_or(true)
        {
            return;
        }
        let Some(index) = self.text_field_mouse_char_index(id, x, y) else {
            self.text_selection_anchor = None;
            return;
        };
        self.text_selection_anchor = Some((id, index));
        match click_index {
            Some(click) if click >= 2 => self.text_field_mouse_select_line(id, index),
            Some(click) if click % 2 == 1 => self.text_field_mouse_select_word(id, index),
            _ => self.text_field_set_range(id, index, index),
        }
    }

    fn text_field_mouse_drag(&mut self, id: ObjId, x: f64, y: f64) {
        let Some((target, anchor)) = self.text_selection_anchor else {
            return;
        };
        if target != id {
            return;
        }
        let Some(index) = self.text_field_mouse_char_index(id, x, y) else {
            return;
        };
        match self.mouse_down_click_index {
            Some(click) if click >= 2 => {
                let first = self.text_field_mouse_line_range(id, anchor);
                let current = self.text_field_mouse_line_range(id, index);
                if let (Some((first_start, first_end)), Some((current_start, current_end))) =
                    (first, current)
                {
                    self.text_field_set_range(
                        id,
                        first_start.min(current_start),
                        first_end.max(current_end),
                    );
                }
            }
            Some(click) if click % 2 == 1 => {
                let (first_start, first_end) = self.text_field_mouse_word_range(id, anchor);
                let (current_start, current_end) = self.text_field_mouse_word_range(id, index);
                self.text_field_set_range(
                    id,
                    first_start.min(current_start),
                    first_end.max(current_end),
                );
            }
            _ => self.text_field_set_range(id, anchor, index),
        }
    }

    fn call_textfield_set_selection(
        &mut self,
        receiver: &Value,
        args: &[Value],
        _offset: usize,
    ) -> Result<Value, Avm2Error> {
        let Value::Object(id) = receiver else {
            return Ok(Value::Undefined);
        };
        if !self.object_is_text_field(*id) {
            return Ok(Value::Undefined);
        }
        let arg = |index: usize| args.get(index).map(Value::as_int32).unwrap_or(0);
        // Ruffle clamps each endpoint independently. In particular, a
        // negative endpoint is converted to usize and therefore clamps to the
        // end of the text rather than being treated as a range error.
        self.text_field_set_range(*id, arg(0) as usize, arg(1) as usize);
        Ok(Value::Undefined)
    }

    /// Replace a UTF-16 range and collapse the selection after the inserted
    /// text. Returns whether the text actually changed.
    fn text_field_replace_range(
        &mut self,
        id: ObjId,
        start: usize,
        end: usize,
        replacement: &str,
    ) -> bool {
        self.text_field_replace_range_impl(id, start, end, replacement, false)
    }

    fn text_field_replace_range_impl(
        &mut self,
        id: ObjId,
        start: usize,
        end: usize,
        replacement: &str,
        default_at_end: bool,
    ) -> bool {
        let old = self.text_field_text_value(id);
        let units: Vec<u16> = old.encode_utf16().collect();
        let from = start.min(end);
        let to = start.max(end);
        let start = from.min(units.len());
        let end = to.min(units.len());
        let inserted: Vec<u16> = replacement.encode_utf16().collect();
        let mut updated = Vec::with_capacity(start + inserted.len() + units.len() - end);
        updated.extend_from_slice(&units[..start]);
        updated.extend_from_slice(&inserted);
        updated.extend_from_slice(&units[end..]);
        let new_text = String::from_utf16_lossy(&updated);
        let edit_format = if units.is_empty() || (default_at_end && end >= units.len()) {
            self.text_field_ensure_data(id)
        } else {
            let format_index = start.min(units.len() - 1);
            self.text_field_format_for_range(id, format_index, format_index + 1)
        };
        if new_text == old {
            return false;
        }
        let caret = (start + inserted.len()).min(updated.len());
        self.heap
            .set_prop(id, Rc::from("text"), Value::String(Rc::from(new_text.clone())));
        self.heap
            .set_prop(id, Rc::from("htmlText"), Value::String(Rc::from(new_text)));
        self.text_field_replace_spans(id, start, end, inserted.len(), edit_format);
        self.heap.set_prop(
            id,
            Rc::from("selectionBeginIndex"),
            Value::Number(caret as f64),
        );
        self.heap.set_prop(
            id,
            Rc::from("selectionEndIndex"),
            Value::Number(caret as f64),
        );
        self.heap
            .set_prop(id, Rc::from("caretIndex"), Value::Number(caret as f64));
        true
    }

    fn text_field_replace_spans(
        &mut self,
        id: ObjId,
        start: usize,
        end: usize,
        inserted_len: usize,
        format: ObjId,
    ) {
        let old_spans = self
            .heap
            .get(id)
            .and_then(|o| o.text_field.as_ref())
            .map(|data| data.spans.clone())
            .unwrap_or_default();
        let delta = inserted_len as isize - (end - start) as isize;
        let depth = old_spans
            .iter()
            .find(|span| start >= span.start && start < span.end)
            .map(|span| span.depth)
            .unwrap_or(0);
        let mut spans = Vec::new();
        for span in old_spans {
            if span.end <= start {
                spans.push(span);
                continue;
            }
            if span.start >= end {
                spans.push(TextFormatSpan {
                    start: (span.start as isize + delta) as usize,
                    end: (span.end as isize + delta) as usize,
                    ..span
                });
                continue;
            }
            if span.start < start {
                spans.push(TextFormatSpan {
                    start: span.start,
                    end: start,
                    format: span.format,
                    depth: span.depth,
                });
            }
            if span.end > end {
                spans.push(TextFormatSpan {
                    start: (end as isize + delta) as usize,
                    end: (span.end as isize + delta) as usize,
                    ..span
                });
            }
        }
        if inserted_len > 0 {
            spans.push(TextFormatSpan {
                start,
                end: start + inserted_len,
                format,
                depth,
            });
        }
        spans.sort_by_key(|span| span.start);
        if let Some(obj) = self.heap.get_mut(id) {
            if let Some(data) = obj.text_field.as_mut() {
                data.spans = spans;
            }
        }
        self.text_field_normalize_spans(id);
    }

    fn text_field_insert(&mut self, id: ObjId, text: &str) -> bool {
        let (start, end, caret) = self.text_field_selection_values(id);
        if start == end {
            let at = caret.min(Self::u16_len(&self.text_field_text_value(id)));
            self.text_field_replace_range(id, at, at, text)
        } else {
            self.text_field_replace_range(id, start, end, text)
        }
    }

    fn text_field_available_chars(&self, id: ObjId) -> usize {
        let max_chars = self
            .heap
            .lookup(id, "maxChars")
            .map(|v| v.as_int32())
            .unwrap_or(0);
        if max_chars == 0 {
            return usize::MAX;
        }
        let text_len = Self::u16_len(&self.text_field_text_value(id)) as i32;
        let (start, end, _) = self.text_field_selection_values(id);
        let selection_len = (end - start) as i32;
        (max_chars.max(0) - (text_len - selection_len)).max(0) as usize
    }

    fn text_field_restrict(&self, id: ObjId) -> TextRestrict {
        match self.heap.lookup(id, "restrict") {
            Some(Value::String(pattern)) => TextRestrict::from_pattern(Some(&pattern)),
            Some(Value::Null) | Some(Value::Undefined) | None => TextRestrict::allow_all(),
            Some(value) => TextRestrict::from_pattern(Some(&self.value_to_string(&value))),
        }
    }

    fn text_field_preprocess_input(&self, id: ObjId, text: &str) -> String {
        let multiline = self
            .heap
            .lookup(id, "multiline")
            .map(|v| v.as_bool())
            .unwrap_or(false);
        text.chars()
            .filter(|c| {
                if !multiline && matches!(c, '\r' | '\n') {
                    return false;
                }
                !c.is_control() || matches!(c, '\r' | '\n')
            })
            .collect()
    }

    fn text_field_text_input(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
        text: &str,
    ) -> Result<bool, Avm2Error> {
        if !self.display_text_editable(id) {
            return Ok(false);
        }
        let available = self.text_field_available_chars(id);
        if available == 0 {
            return Ok(false);
        }
        let processed = self.text_field_preprocess_input(id, text);
        if processed.is_empty() {
            return Ok(false);
        }
        // The event carries the normalized input before `restrict` and
        // maxChars filtering, with carriage returns normalized to newlines.
        let event_text = processed.replace('\r', "\n");
        let extra = [("text", Value::String(Rc::from(event_text)))];
        let result = self.dispatch_bare_event_class(
            abc,
            id,
            "TextEvent",
            "textInput",
            true,
            true,
            &extra,
        )?;
        if !result {
            return Ok(result);
        }
        let filtered = self.text_field_restrict(id).filter(&processed);
        let filtered = Self::u16_slice(&filtered, 0, available);
        self.text_field_insert(id, &filtered);
        // Ruffle emits change after every accepted text-input attempt, even
        // when restrict removes every character or the resulting text is equal.
        self.text_field_change_event(abc, id)?;
        Ok(result)
    }

    fn text_field_change_event(
        &mut self,
        abc: &abc::AbcFile,
        id: ObjId,
    ) -> Result<(), Avm2Error> {
        self.dispatch_bare_event_class(abc, id, "Event", "change", false, false, &[])
            .map(|_| ())
    }

    fn text_field_delete(&mut self, id: ObjId, backward: bool) -> bool {
        let (start, end, caret) = self.text_field_selection_values(id);
        if start != end {
            return self.text_field_replace_range(id, start, end, "");
        }
        let len = Self::u16_len(&self.text_field_text_value(id));
        let at = caret.min(len);
        let (from, to) = if backward {
            (at.saturating_sub(1), at)
        } else {
            (at, (at + 1).min(len))
        };
        if from == to {
            return false;
        }
        self.text_field_replace_range(id, from, to, "")
    }

    fn text_field_prev_boundary(text: &str, pos: usize) -> usize {
        let units: Vec<u16> = text.encode_utf16().collect();
        let pos = pos.min(units.len());
        if pos == 0 {
            return 0;
        }
        if pos >= 2
            && (0xDC00..0xE000).contains(&units[pos - 1])
            && (0xD800..0xDC00).contains(&units[pos - 2])
        {
            pos - 2
        } else {
            pos - 1
        }
    }

    fn text_field_next_boundary(text: &str, pos: usize) -> usize {
        let units: Vec<u16> = text.encode_utf16().collect();
        let pos = pos.min(units.len());
        if pos >= units.len() {
            return units.len();
        }
        if pos + 1 < units.len()
            && (0xD800..0xDC00).contains(&units[pos])
            && (0xDC00..0xE000).contains(&units[pos + 1])
        {
            pos + 2
        } else {
            pos + 1
        }
    }

    /// Apply an automated text-control action to the focused AVM2 TextField.
    /// Selection endpoints retain their direction through `caretIndex`, which
    /// lets SelectLeft/SelectRight preserve the original anchor.
    pub fn handle_text_control(
        &mut self,
        code: &str,
        clipboard: &mut String,
    ) -> Result<bool, Avm2Error> {
        let Some(target) = self.focus_target.filter(|id| self.display_text_editable(*id)) else {
            return Ok(false);
        };
        let Some(abc) = self.abcs.first().cloned() else {
            return Ok(false);
        };
        let text = self.text_field_text_value(target);
        let len = Self::u16_len(&text);
        let (start, end, caret) = self.text_field_selection_values(target);
        let anchor = if start != end && caret == start { end } else { start };
        let mut changed = false;
        match code {
            "SelectAll" => self.text_field_set_range(target, 0, len),
            "MoveLeft" => {
                let pos = if start != end {
                    start
                } else {
                    Self::text_field_prev_boundary(&text, caret)
                };
                self.text_field_set_range(target, pos, pos);
            }
            "MoveRight" => {
                let pos = if start != end || caret >= len {
                    end
                } else {
                    Self::text_field_next_boundary(&text, caret)
                };
                self.text_field_set_range(target, pos, pos);
            }
            "MoveLeftDocument" => {
                let pos = if start != end { start } else { 0 };
                self.text_field_set_range(target, pos, pos);
            }
            "MoveRightDocument" => {
                let pos = if start != end { end } else { len };
                self.text_field_set_range(target, pos, pos);
            }
            "SelectLeft" => {
                if caret > 0 {
                    let pos = Self::text_field_prev_boundary(&text, caret);
                    self.text_field_set_range(target, anchor, pos);
                }
            }
            "SelectRight" => {
                if caret < len {
                    let pos = Self::text_field_next_boundary(&text, caret);
                    self.text_field_set_range(target, anchor, pos);
                }
            }
            "SelectLeftDocument" => {
                if caret > 0 {
                    self.text_field_set_range(target, anchor, 0);
                }
            }
            "SelectRightDocument" => {
                if caret < len {
                    self.text_field_set_range(target, anchor, len);
                }
            }
            "Copy" => {
                if start != end {
                    *clipboard = Self::u16_slice(&text, start, end);
                }
            }
            "Cut" => {
                if start != end {
                    *clipboard = Self::u16_slice(&text, start, end);
                    changed = self.text_field_replace_range(target, start, end, "");
                }
            }
            "Paste" => {
                if !clipboard.is_empty() {
                    let paste = clipboard.clone();
                    let _ = self.text_field_text_input(&abc, target, &paste)?;
                }
            }
            "Backspace" => changed = self.text_field_delete(target, true),
            "Delete" => changed = self.text_field_delete(target, false),
            "Enter" => {
                let multiline = self
                    .heap
                    .lookup(target, "multiline")
                    .map(|v| v.as_bool())
                    .unwrap_or(false);
                if multiline {
                    let _ = self.text_field_text_input(&abc, target, "\r")?;
                }
            }
            _ => return Ok(false),
        }
        if changed {
            self.text_field_change_event(&abc, target)?;
        }
        Ok(true)
    }
}
