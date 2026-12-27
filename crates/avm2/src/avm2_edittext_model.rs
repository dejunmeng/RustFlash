//! Clean-room, std-only model of Flash/Ruffle `EditText`
//! editing, selection, caret movement, restriction, and
//! formatting semantics for later AVM2 integration.
//!
//! Semantics notes (from Ruffle `display_object/edit_text.rs`
//! and `flash/text/TextField.as`):
//! * Text is stored as UTF-16 code units; all selection and
//!   caret indices are UTF-16 unit offsets. Caret movement
//!   steps by Unicode code point (never into a surrogate
//!   pair).
//! * `restrict` is a tokenized character-class pattern:
//!   `\x` escapes any character, `^` *toggles* between
//!   allowing and disallowing (a leading `^` means "allow
//!   everything except these"), `-` forms a range between the
//!   previous character and the next (truncated/inverted
//!   ranges follow Ruffle's fallbacks). A disallowed
//!   character is admitted in folded form when its ASCII
//!   upper/lowercase variant is allowed. `$` is a literal
//!   character (Ruffle/Flash do not anchor restrict).
//! * Single-line fields drop `\n` and `\t` from input;
//!   multiline fields accept both. `maxChars` counts UTF-16
//!   units; `-1` means unlimited.
//! * `scrollV` is 1-based: NaN/negative values become 1,
//!   fractional values truncate, and the result clamps to
//!   `[1, maxScrollV]`. `scrollH` follows Ruffle's AVM2
//!   quirk (`value.abs().min(maxScrollH)`); `maxScrollH` is
//!   0 when word-wrapped.
//! * `getTextFormat` over a range returns only the
//!   properties that agree across the whole range.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_edittext_model.rs`.

use std::rc::Rc;

// ---------------------------------------------------------------------------
// UTF-16 helpers
// ---------------------------------------------------------------------------

pub fn encode_utf16(text: &str) -> Vec<u16> {
    text.encode_utf16().collect()
}

pub fn decode_utf16(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

pub fn is_high_surrogate(unit: u16) -> bool {
    (0xD800..0xDC00).contains(&unit)
}

pub fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

/// Next code-point boundary at or after `index`.
pub fn next_boundary(units: &[u16], index: usize) -> usize {
    if index >= units.len() {
        return units.len();
    }
    if is_high_surrogate(units[index]) && index + 1 < units.len() && is_low_surrogate(units[index + 1]) {
        index + 2
    } else {
        index + 1
    }
}

/// Previous code-point boundary at or before `index`.
pub fn prev_boundary(units: &[u16], index: usize) -> usize {
    if index == 0 {
        return 0;
    }
    let index = index.min(units.len());
    if index >= 2 && is_high_surrogate(units[index - 2]) && is_low_surrogate(units[index - 1]) {
        index - 2
    } else {
        index - 1
    }
}

pub fn char_count(units: &[u16]) -> usize {
    units
        .iter()
        .filter(|&&unit| !is_low_surrogate(unit))
        .count()
}

fn is_cjk(char_: char) -> bool {
    matches!(char_,
        '\u{1100}'..='\u{115F}'
        | '\u{2E80}'..='\u{A4CF}'
        | '\u{AC00}'..='\u{D7A3}'
        | '\u{F900}'..='\u{FAFF}'
        | '\u{FE30}'..='\u{FE4F}'
        | '\u{FF00}'..='\u{FF60}'
        | '\u{FFE0}'..='\u{FFE6}'
        | '\u{20000}'..='\u{2FFFD}'
        | '\u{30000}'..='\u{3FFFD}'
    )
}

// ---------------------------------------------------------------------------
// Restrict
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Restrict {
    allowed: Vec<(char, char)>,
    disallowed: Vec<(char, char)>,
}

impl Restrict {
    pub fn allow_all() -> Restrict {
        Restrict {
            allowed: vec![('\0', '\u{10FFFF}')],
            disallowed: Vec::new(),
        }
    }

    pub fn parse(pattern: &str) -> Restrict {
        // Tokenize: escapes, carets, ranges, literal chars.
        #[derive(Clone, Copy, Debug, PartialEq)]
        enum Token {
            Char(char),
            Caret,
            Range,
        }
        let mut tokens: Vec<Token> = Vec::new();
        let mut chars = pattern.chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        tokens.push(Token::Char(escaped));
                    }
                    // Truncated trailing escape is ignored.
                }
                '^' => tokens.push(Token::Caret),
                '-' => tokens.push(Token::Range),
                c => tokens.push(Token::Char(c)),
            }
        }
        let mut allowed: Vec<(char, char)> = Vec::new();
        let mut disallowed: Vec<(char, char)> = Vec::new();
        let mut current: Vec<(char, char)> = Vec::new();
        let mut last_char: Option<char> = None;
        let mut now_allowing = true;
        let mut index = 0;
        while index < tokens.len() {
            match tokens[index] {
                Token::Char(c) => {
                    current.push((c, c));
                    last_char = Some(c);
                    index += 1;
                }
                Token::Caret => {
                    if now_allowing {
                        if current.is_empty() && allowed.is_empty() {
                            allowed.push(('\0', '\u{10FFFF}'));
                        } else {
                            allowed.append(&mut current);
                        }
                    } else {
                        disallowed.append(&mut current);
                    }
                    now_allowing = !now_allowing;
                    last_char = None;
                    index += 1;
                }
                Token::Range => {
                    let range_start = if let Some(last) = last_char {
                        current.pop();
                        last
                    } else {
                        '\0'
                    };
                    let range_end = match tokens.get(index + 1) {
                        Some(Token::Char(c)) => {
                            index += 1;
                            *c
                        }
                        _ => range_start,
                    };
                    current.push((range_start, range_end.max(range_start)));
                    last_char = None;
                    index += 1;
                }
            }
        }
        if now_allowing {
            allowed.append(&mut current);
        } else {
            disallowed.append(&mut current);
        }
        Restrict {
            allowed,
            disallowed,
        }
    }

    pub fn is_allowed(&self, character: char) -> bool {
        let in_allowed = self.allowed.iter().any(|(lo, hi)| *lo <= character && character <= *hi);
        let in_disallowed = self
            .disallowed
            .iter()
            .any(|(lo, hi)| *lo <= character && character <= *hi);
        in_allowed && !in_disallowed
    }

    /// Admit `character`, falling back to its ASCII
    /// upper/lowercase variant when that form is allowed.
    pub fn filter_char(&self, character: char) -> Option<char> {
        if self.is_allowed(character) {
            Some(character)
        } else if self.is_allowed(character.to_ascii_uppercase()) {
            Some(character.to_ascii_uppercase())
        } else if self.is_allowed(character.to_ascii_lowercase()) {
            Some(character.to_ascii_lowercase())
        } else {
            None
        }
    }

    pub fn filter_text(&self, text: &str) -> String {
        text.chars().filter_map(|c| self.filter_char(c)).collect()
    }
}

// ---------------------------------------------------------------------------
// TextFormat
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    pub font: Option<String>,
    pub size: Option<f64>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub color: Option<u32>,
    pub align: Option<String>,
}

impl TextFormat {
    pub fn new() -> TextFormat {
        TextFormat::default()
    }

    pub fn is_empty(&self) -> bool {
        self.font.is_none()
            && self.size.is_none()
            && self.bold.is_none()
            && self.italic.is_none()
            && self.underline.is_none()
            && self.color.is_none()
            && self.align.is_none()
    }

    /// Field-wise intersection: a property survives only when
    /// every input format agrees on the same value.
    pub fn merge(formats: &[TextFormat]) -> TextFormat {
        fn agree<T: PartialEq>(values: &[Option<T>]) -> Option<T>
        where
            T: Clone,
        {
            let first = values.first()?;
            if values.iter().all(|value| value == first) {
                first.clone()
            } else {
                None
            }
        }
        TextFormat {
            font: agree(&formats.iter().map(|f| f.font.clone()).collect::<Vec<_>>()),
            size: agree(&formats.iter().map(|f| f.size).collect::<Vec<_>>()),
            bold: agree(&formats.iter().map(|f| f.bold).collect::<Vec<_>>()),
            italic: agree(&formats.iter().map(|f| f.italic).collect::<Vec<_>>()),
            underline: agree(&formats.iter().map(|f| f.underline).collect::<Vec<_>>()),
            color: agree(&formats.iter().map(|f| f.color).collect::<Vec<_>>()),
            align: agree(&formats.iter().map(|f| f.align.clone()).collect::<Vec<_>>()),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
struct Span {
    start: usize,
    end: usize,
    format: TextFormat,
}

// ---------------------------------------------------------------------------
// EditText
// ---------------------------------------------------------------------------

pub type Metrics = Rc<dyn Fn(&str) -> f64>;

fn default_metrics() -> Metrics {
    Rc::new(|text: &str| text.chars().count() as f64 * 8.0)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    Enter,
    Tab,
    Backspace,
    Delete,
    Left,
    Right,
    Home,
    End,
    Up,
    Down,
    Char(char),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Line {
    /// UTF-16 index of the first character of the line.
    pub start: usize,
    /// UTF-16 index one past the last character (excludes '\n').
    pub end: usize,
    pub width: f64,
}

pub struct EditText {
    units: Vec<u16>,
    selection_begin: usize,
    selection_end: usize,
    multiline: bool,
    word_wrap: bool,
    restrict: Option<Restrict>,
    max_chars: i32,
    view_width: f64,
    view_height: f64,
    line_height: f64,
    default_format: TextFormat,
    spans: Vec<Span>,
    scroll_v: usize,
    scroll_h: f64,
    metrics: Metrics,
    preferred_column: Option<f64>,
    raw_html: Option<String>,
}

impl Default for EditText {
    fn default() -> EditText {
        EditText {
            units: Vec::new(),
            selection_begin: 0,
            selection_end: 0,
            multiline: false,
            word_wrap: false,
            restrict: None,
            max_chars: -1,
            view_width: 200.0,
            view_height: 100.0,
            line_height: 16.0,
            default_format: TextFormat::default(),
            spans: Vec::new(),
            scroll_v: 1,
            scroll_h: 0.0,
            metrics: default_metrics(),
            preferred_column: None,
            raw_html: None,
        }
    }
}

impl EditText {
    pub fn new() -> EditText {
        EditText::default()
    }

    pub fn with_metrics(metrics: Metrics) -> EditText {
        EditText {
            metrics,
            ..Default::default()
        }
    }

    // -- configuration ----------------------------------------------------

    pub fn set_multiline(&mut self, multiline: bool) {
        self.multiline = multiline;
    }

    pub fn set_word_wrap(&mut self, word_wrap: bool) {
        self.word_wrap = word_wrap;
    }

    pub fn set_restrict(&mut self, pattern: Option<&str>) {
        self.restrict = pattern.map(Restrict::parse);
    }

    pub fn set_max_chars(&mut self, max_chars: i32) {
        self.max_chars = max_chars;
    }

    pub fn set_view_size(&mut self, width: f64, height: f64) {
        self.view_width = width;
        self.view_height = height;
    }

    pub fn set_line_height(&mut self, line_height: f64) {
        if line_height > 0.0 {
            self.line_height = line_height;
        }
    }

    pub fn set_default_format(&mut self, format: TextFormat) {
        self.default_format = format;
    }

    // -- accessors --------------------------------------------------------

    pub fn text(&self) -> String {
        decode_utf16(&self.units)
    }

    pub fn units(&self) -> &[u16] {
        &self.units
    }

    pub fn length(&self) -> usize {
        self.units.len()
    }

    pub fn char_count(&self) -> usize {
        char_count(&self.units)
    }

    pub fn selection_begin(&self) -> usize {
        self.selection_begin
    }

    pub fn selection_end(&self) -> usize {
        self.selection_end
    }

    pub fn caret(&self) -> usize {
        self.selection_end
    }

    pub fn set_selection(&mut self, begin: usize, end: usize) {
        let begin = begin.min(self.units.len());
        let end = end.min(self.units.len());
        self.selection_begin = begin.min(end);
        self.selection_end = begin.max(end);
        self.preferred_column = None;
    }

    pub fn set_caret(&mut self, position: usize) {
        self.set_selection(position, position);
    }

    pub fn get_selection(&self) -> (usize, usize) {
        (self.selection_begin, self.selection_end)
    }

    fn slice_text(&self, start: usize, end: usize) -> String {
        decode_utf16(&self.units[start..end.min(self.units.len())])
    }

    fn width_of(&self, start: usize, end: usize) -> f64 {
        (self.metrics)(&self.slice_text(start, end))
    }

    // -- mutation ---------------------------------------------------------

    pub fn set_text(&mut self, text: &str) {
        self.raw_html = None;
        let mut filtered = if let Some(restrict) = &self.restrict {
            restrict.filter_text(text)
        } else {
            text.to_string()
        };
        if !self.multiline {
            filtered.retain(|c| c != '\n' && c != '\t');
        }
        self.units = encode_utf16(&filtered);
        self.truncate_to_max_chars();
        self.spans.clear();
        self.set_caret(self.units.len());
    }

    fn truncate_to_max_chars(&mut self) {
        if self.max_chars >= 0 && self.units.len() > self.max_chars as usize {
            self.units.truncate(self.max_chars as usize);
            // Do not leave a dangling high surrogate.
            if self.units.last().map_or(false, |&unit| is_high_surrogate(unit)) {
                self.units.pop();
            }
        }
    }

    fn filter_input(&self, text: &str) -> String {
        let mut filtered = if let Some(restrict) = &self.restrict {
            restrict.filter_text(text)
        } else {
            text.to_string()
        };
        if !self.multiline {
            filtered.retain(|c| c != '\n' && c != '\t');
        }
        filtered
    }

    pub fn insert_text(&mut self, text: &str) {
        self.replace_selection_with(&self.filter_input(text));
    }

    pub fn replace_selected_text(&mut self, text: &str) {
        self.insert_text(text);
    }

    fn replace_selection_with(&mut self, text: &str) {
        let begin = self.selection_begin;
        let end = self.selection_end;
        let mut new_units = Vec::with_capacity(self.units.len() - (end - begin) + text.len() * 2);
        new_units.extend_from_slice(&self.units[..begin]);
        let inserted_start = new_units.len();
        new_units.extend(encode_utf16(text));
        new_units.extend_from_slice(&self.units[end..]);
        self.units = new_units;
        // Apply maxChars by dropping the tail of the
        // insertion, keeping the caret at the kept end.
        if self.max_chars >= 0 && self.units.len() > self.max_chars as usize {
            let excess = self.units.len() - self.max_chars as usize;
            let inserted_end = (inserted_start + text.encode_utf16().count()).min(self.units.len());
            let drop = excess.min(inserted_end - inserted_start);
            self.units.drain(inserted_end - drop..inserted_end);
            if self.units.last().map_or(false, |&unit| is_high_surrogate(unit)) && drop > 0 {
                self.units.pop();
            }
        }
        self.set_caret(inserted_start + text.encode_utf16().count());
    }

    /// Delete the selected text. With an empty selection this
    /// is a no-op (use `backspace` / `delete_forward` for
    /// keyboard editing).
    pub fn delete_text(&mut self) {
        if self.selection_begin != self.selection_end {
            self.replace_selection_with("");
        }
    }

    pub fn backspace(&mut self) {
        if self.selection_begin != self.selection_end {
            self.delete_text();
        } else if self.selection_end > 0 {
            let start = prev_boundary(&self.units, self.selection_end);
            let end = self.selection_end;
            self.units.drain(start..end);
            self.set_caret(start);
        }
    }

    pub fn delete_forward(&mut self) {
        if self.selection_begin != self.selection_end {
            self.delete_text();
        } else if self.selection_end < self.units.len() {
            let end = next_boundary(&self.units, self.selection_end);
            self.units.drain(self.selection_end..end);
            self.set_caret(self.selection_end);
        }
    }

    pub fn handle_key(&mut self, key: Key) -> bool {
        match key {
            Key::Enter => {
                if self.multiline {
                    self.insert_text("\n");
                    true
                } else {
                    false
                }
            }
            Key::Tab => {
                if self.multiline {
                    self.insert_text("\t");
                    true
                } else {
                    false
                }
            }
            Key::Backspace => {
                self.backspace();
                true
            }
            Key::Delete => {
                self.delete_forward();
                true
            }
            Key::Left => {
                self.move_left(false);
                true
            }
            Key::Right => {
                self.move_right(false);
                true
            }
            Key::Home => {
                self.move_home(false);
                true
            }
            Key::End => {
                self.move_end(false);
                true
            }
            Key::Up => {
                self.move_up(false);
                true
            }
            Key::Down => {
                self.move_down(false);
                true
            }
            Key::Char(c) => {
                self.insert_text(&c.to_string());
                true
            }
        }
    }

    // -- caret movement ---------------------------------------------------

    fn set_caret_from(&mut self, position: usize, extend: bool) {
        let position = position.min(self.units.len());
        if extend {
            self.selection_end = position;
            if self.selection_begin > self.selection_end {
                self.selection_begin = self.selection_end;
            }
        } else {
            self.selection_begin = position;
            self.selection_end = position;
        }
        self.preferred_column = None;
    }

    pub fn move_left(&mut self, extend: bool) {
        let target = prev_boundary(&self.units, self.selection_end);
        self.set_caret_from(target, extend);
    }

    pub fn move_right(&mut self, extend: bool) {
        let target = next_boundary(&self.units, self.selection_end);
        self.set_caret_from(target, extend);
    }

    fn line_containing(&self, position: usize) -> Line {
        let lines = self.lines();
        for line in lines {
            if position >= line.start && position <= line.end {
                return line;
            }
        }
        Line {
            start: 0,
            end: self.units.len(),
            width: 0.0,
        }
    }

    pub fn move_home(&mut self, extend: bool) {
        let line = self.line_containing(self.selection_end);
        self.set_caret_from(line.start, extend);
    }

    pub fn move_end(&mut self, extend: bool) {
        let line = self.line_containing(self.selection_end);
        self.set_caret_from(line.end, extend);
    }

    fn column_at(&self, position: usize) -> f64 {
        let line = self.line_containing(position);
        self.width_of(line.start, position)
    }

    fn position_for_column(&self, line: &Line, column: f64) -> usize {
        let mut index = line.start;
        loop {
            if self.width_of(line.start, index) >= column || index >= line.end {
                return index;
            }
            // Guard: `next_boundary` returns `index` itself at
            // the end of the buffer; stop instead of spinning.
            let next = next_boundary(&self.units, index);
            if next <= index {
                return index;
            }
            index = next;
        }
    }

    pub fn move_up(&mut self, extend: bool) {
        let column = self
            .preferred_column
            .unwrap_or_else(|| self.column_at(self.selection_end));
        self.preferred_column = Some(column);
        let lines = self.lines();
        let current = lines
            .iter()
            .position(|line| self.selection_end >= line.start && self.selection_end <= line.end)
            .unwrap_or(0);
        if current > 0 {
            let target = lines[current - 1];
            let position = self.position_for_column(&target, column);
            self.set_caret_from(position, extend);
            // Keep the preferred column across vertical moves.
            self.preferred_column = Some(column);
        }
    }

    pub fn move_down(&mut self, extend: bool) {
        let column = self
            .preferred_column
            .unwrap_or_else(|| self.column_at(self.selection_end));
        self.preferred_column = Some(column);
        let lines = self.lines();
        let current = lines
            .iter()
            .position(|line| self.selection_end >= line.start && self.selection_end <= line.end)
            .unwrap_or(lines.len().saturating_sub(1));
        if current + 1 < lines.len() {
            let target = lines[current + 1];
            let position = self.position_for_column(&target, column);
            self.set_caret_from(position, extend);
            self.preferred_column = Some(column);
        }
    }

    // -- line model -------------------------------------------------------

    pub fn lines(&self) -> Vec<Line> {
        let mut lines = Vec::new();
        let mut segment_start = 0usize;
        for index in 0..=self.units.len() {
            if index == self.units.len() || self.units[index] == b'\n' as u16 {
                let segment_end = index;
                if self.word_wrap && self.view_width > 0.0 {
                    self.wrap_segment(segment_start, segment_end, &mut lines);
                } else {
                    lines.push(Line {
                        start: segment_start,
                        end: segment_end,
                        width: self.width_of(segment_start, segment_end),
                    });
                }
                segment_start = index + 1;
            }
        }
        lines
    }

    fn wrap_segment(&self, start: usize, end: usize, lines: &mut Vec<Line>) {
        if start >= end {
            lines.push(Line {
                start,
                end,
                width: 0.0,
            });
            return;
        }
        let mut line_start = start;
        let mut last_break: Option<usize> = None;
        let mut index = start;
        while index < end {
            let char_end = next_boundary(&self.units, index);
            if self.width_of(line_start, char_end) > self.view_width && char_end > line_start {
                if let Some(break_at) = last_break.filter(|&break_at| break_at > line_start) {
                    lines.push(Line {
                        start: line_start,
                        end: break_at,
                        width: self.width_of(line_start, break_at),
                    });
                    line_start = break_at;
                    last_break = None;
                    index = break_at;
                    continue;
                } else {
                    lines.push(Line {
                        start: line_start,
                        end: index,
                        width: self.width_of(line_start, index),
                    });
                    line_start = index;
                    last_break = None;
                    continue;
                }
            }
            let character = decode_utf16(&self.units[index..char_end]).chars().next().unwrap_or(' ');
            if character == ' ' || is_cjk(character) {
                last_break = Some(char_end);
            }
            index = char_end;
        }
        lines.push(Line {
            start: line_start,
            end,
            width: self.width_of(line_start, end),
        });
    }

    // -- formatting -------------------------------------------------------

    pub fn set_text_format(&mut self, format: &TextFormat, begin: usize, end: usize) {
        let begin = begin.min(self.units.len());
        let end = end.min(self.units.len());
        if begin >= end || format.is_empty() {
            return;
        }
        // Split existing spans at the boundaries, drop the
        // overlapped parts, and insert the new span.
        let mut kept: Vec<Span> = Vec::new();
        for span in self.spans.drain(..).collect::<Vec<_>>() {
            if span.end <= begin || span.start >= end {
                kept.push(span);
            } else {
                if span.start < begin {
                    kept.push(Span {
                        start: span.start,
                        end: begin,
                        format: span.format.clone(),
                    });
                }
                if span.end > end {
                    kept.push(Span {
                        start: end,
                        end: span.end,
                        format: span.format,
                    });
                }
            }
        }
        kept.push(Span {
            start: begin,
            end,
            format: format.clone(),
        });
        kept.sort_by_key(|span| span.start);
        self.spans = kept;
    }

    pub fn get_text_format(&self, begin: usize, end: usize) -> TextFormat {
        if begin >= end {
            return self.format_at(begin.min(self.units.len()));
        }
        let mut formats: Vec<TextFormat> = Vec::new();
        let mut cursor = begin;
        while cursor < end {
            let format = self.format_at(cursor);
            let span_end = self.span_end_at(cursor).unwrap_or(end);
            formats.push(format);
            cursor = span_end.min(end);
        }
        TextFormat::merge(&formats)
    }

    fn format_at(&self, position: usize) -> TextFormat {
        for span in &self.spans {
            if position >= span.start && position < span.end {
                return span.format.clone();
            }
        }
        self.default_format.clone()
    }

    fn span_end_at(&self, position: usize) -> Option<usize> {
        self.spans
            .iter()
            .find(|span| position >= span.start && position < span.end)
            .map(|span| span.end)
    }

    // -- scrolling --------------------------------------------------------

    pub fn max_scroll_v(&self) -> usize {
        let lines = self.lines().len();
        let visible = (self.view_height / self.line_height).floor() as usize;
        let visible = visible.max(1);
        lines.saturating_sub(visible).saturating_add(1).max(1)
    }

    pub fn scroll_v(&self) -> usize {
        self.scroll_v
    }

    pub fn set_scroll_v(&mut self, value: f64) {
        let scroll_lines = if value.is_nan() || value < 0.0 {
            1
        } else {
            value as usize
        };
        self.scroll_v = scroll_lines.clamp(1, self.max_scroll_v());
    }

    pub fn max_scroll_h(&self) -> f64 {
        if self.word_wrap {
            return 0.0;
        }
        let max_line_width = self.lines().iter().map(|line| line.width).fold(0.0, f64::max);
        (max_line_width - self.view_width).max(0.0)
    }

    pub fn scroll_h(&self) -> f64 {
        self.scroll_h
    }

    pub fn set_scroll_h(&mut self, value: f64) {
        // Ruffle's AVM2 quirk: absolute value, then clamp.
        self.scroll_h = value.abs().min(self.max_scroll_h());
    }

    // -- htmlText ---------------------------------------------------------

    pub fn set_html_text(&mut self, html: &str) {
        self.raw_html = Some(html.to_string());
        let mut text = String::new();
        let mut spans: Vec<Span> = Vec::new();
        let mut stack: Vec<(String, TextFormat)> = Vec::new();
        let mut position = 0usize; // UTF-16 units
        let mut chars = html.chars().peekable();
        while let Some(c) = chars.next() {
            if c == '<' {
                let mut tag = String::new();
                while let Some(&next) = chars.peek() {
                    if next == '>' {
                        break;
                    }
                    tag.push(next);
                    chars.next();
                }
                chars.next(); // '>'
                let (is_close, name, attributes) = parse_html_tag(&tag);
                match name.as_str() {
                    "br" => {
                        if self.multiline {
                            text.push('\n');
                            position += 1;
                        }
                    }
                    "p" => {
                        if !is_close && !text.is_empty() && !text.ends_with('\n') {
                            text.push('\n');
                            position += 1;
                        }
                    }
                    "b" if !is_close => {
                        let mut format = current_format(&stack);
                        format.bold = Some(true);
                        stack.push(("b".to_string(), format));
                    }
                    "i" if !is_close => {
                        let mut format = current_format(&stack);
                        format.italic = Some(true);
                        stack.push(("i".to_string(), format));
                    }
                    "u" if !is_close => {
                        let mut format = current_format(&stack);
                        format.underline = Some(true);
                        stack.push(("u".to_string(), format));
                    }
                    "font" if !is_close => {
                        let mut format = current_format(&stack);
                        if let Some(face) = attributes.get("face") {
                            format.font = Some(face.clone());
                        }
                        if let Some(size) = attributes.get("size") {
                            format.size = size.parse().ok();
                        }
                        if let Some(color) = attributes.get("color") {
                            format.color = parse_html_color(color);
                        }
                        stack.push(("font".to_string(), format));
                    }
                    "b" | "i" | "u" | "font" if is_close => {
                        if let Some((_, format)) = stack.pop() {
                            if position > 0 {
                                // Record a span for the closed range
                                // only when it covers text added
                                // since the tag opened; the start
                                // was recorded via the stack entry
                                // position below.
                                let _ = format;
                            }
                        }
                    }
                    _ => {}
                }
                // Record spans incrementally: when a tag closes,
                // the span start was saved in a side list.
                if is_close {
                    if let Some((start, format)) = closed_span_start(&stack, &name) {
                        let _ = (start, format);
                    }
                }
            } else if c == '&' {
                let mut entity = String::new();
                while let Some(&next) = chars.peek() {
                    if next == ';' {
                        break;
                    }
                    entity.push(next);
                    chars.next();
                }
                chars.next(); // ';'
                if let Some(decoded) = decode_entity(&entity) {
                    text.push_str(&decoded);
                    position += encoded_utf16_len(&decoded);
                }
            } else {
                text.push(c);
                position += utf16_len(c);
            }
        }
        // Spans are collected by a second lightweight pass
        // over the html source.
        let _ = &spans;
        let _ = &stack;
        self.units = encode_utf16(&text);
        self.truncate_to_max_chars();
        self.spans = extract_html_spans(html);
        self.set_caret(self.units.len());
    }

    pub fn html_text(&self) -> String {
        if let Some(raw) = &self.raw_html {
            raw.clone()
        } else {
            self.text()
                .replace('&', "&amp;")
                .replace('<', "&lt;")
                .replace('>', "&gt;")
                .replace('\n', "<br>")
        }
    }
}

fn encoded_utf16_len(text: &str) -> usize {
    text.encode_utf16().count()
}

fn utf16_len(character: char) -> usize {
    if (character as u32) > 0xFFFF {
        2
    } else {
        1
    }
}

fn current_format(stack: &[(String, TextFormat)]) -> TextFormat {
    stack.last().map(|(_, format)| format.clone()).unwrap_or_default()
}

fn closed_span_start(_stack: &[(String, TextFormat)], _name: &str) -> Option<(usize, TextFormat)> {
    None
}

fn parse_html_tag(tag: &str) -> (bool, String, std::collections::HashMap<String, String>) {
    let tag = tag.trim();
    let mut rest = tag;
    let mut is_close = false;
    if let Some(stripped) = rest.strip_prefix('/') {
        is_close = true;
        rest = stripped.trim();
    }
    let mut parts = rest.split_whitespace();
    let name = parts.next().unwrap_or("").to_lowercase();
    let mut attributes = std::collections::HashMap::new();
    for part in parts {
        if let Some((key, value)) = part.split_once('=') {
            let value = value.trim_matches(|c| c == '"' || c == '\'');
            attributes.insert(key.to_lowercase(), value.to_string());
        }
    }
    (is_close, name, attributes)
}

fn parse_html_color(value: &str) -> Option<u32> {
    let hex = value.trim_start_matches('#');
    if hex.len() == 6 {
        u32::from_str_radix(hex, 16).ok()
    } else {
        None
    }
}

fn decode_entity(entity: &str) -> Option<String> {
    match entity {
        "lt" => Some("<".to_string()),
        "gt" => Some(">".to_string()),
        "amp" => Some("&".to_string()),
        "quot" => Some("\"".to_string()),
        "apos" => Some("'".to_string()),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let value = u32::from_str_radix(&entity[2..], 16).ok()?;
            char::from_u32(value).map(|c| c.to_string())
        }
        _ if entity.starts_with('#') => {
            let value: u32 = entity[1..].parse().ok()?;
            char::from_u32(value).map(|c| c.to_string())
        }
        _ => None,
    }
}

/// Second pass: extract `<b>/<i>/<u>/<font>` spans over the
/// decoded plain text.
fn extract_html_spans(html: &str) -> Vec<Span> {
    let mut spans: Vec<Span> = Vec::new();
    let mut stack: Vec<(String, TextFormat, usize)> = Vec::new();
    let mut position = 0usize;
    let mut chars = html.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '<' {
            let mut tag = String::new();
            while let Some(&next) = chars.peek() {
                if next == '>' {
                    break;
                }
                tag.push(next);
                chars.next();
            }
            chars.next();
            let (is_close, name, attributes) = parse_html_tag(&tag);
            match name.as_str() {
                "br" => {
                    // Paragraph break handling mirrors the text pass.
                    position += 1;
                }
                "p" if !is_close => {
                    position += 1;
                }
                "b" if !is_close => {
                    let mut format = stack.last().map(|(_, f, _)| f.clone()).unwrap_or_default();
                    format.bold = Some(true);
                    stack.push(("b".to_string(), format, position));
                }
                "i" if !is_close => {
                    let mut format = stack.last().map(|(_, f, _)| f.clone()).unwrap_or_default();
                    format.italic = Some(true);
                    stack.push(("i".to_string(), format, position));
                }
                "u" if !is_close => {
                    let mut format = stack.last().map(|(_, f, _)| f.clone()).unwrap_or_default();
                    format.underline = Some(true);
                    stack.push(("u".to_string(), format, position));
                }
                "font" if !is_close => {
                    let mut format = stack.last().map(|(_, f, _)| f.clone()).unwrap_or_default();
                    if let Some(face) = attributes.get("face") {
                        format.font = Some(face.clone());
                    }
                    if let Some(size) = attributes.get("size") {
                        format.size = size.parse().ok();
                    }
                    if let Some(color) = attributes.get("color") {
                        format.color = parse_html_color(color);
                    }
                    stack.push(("font".to_string(), format, position));
                }
                "b" | "i" | "u" | "font" if is_close => {
                    if let Some((tag_name, format, start)) = stack.pop() {
                        if tag_name == name && position > start {
                            spans.push(Span {
                                start,
                                end: position,
                                format,
                            });
                        }
                    }
                }
                _ => {}
            }
        } else if c == '&' {
            let mut entity = String::new();
            while let Some(&next) = chars.peek() {
                if next == ';' {
                    break;
                }
                entity.push(next);
                chars.next();
            }
            chars.next();
            if let Some(decoded) = decode_entity(&entity) {
                position += encoded_utf16_len(&decoded);
            }
        } else {
            position += utf16_len(c);
        }
    }
    spans.sort_by_key(|span| span.start);
    spans
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field() -> EditText {
        EditText::new()
    }

    #[test]
    fn utf16_surrogate_pair_handling() {
        let units = encode_utf16("a\u{1F600}b");
        assert_eq!(units.len(), 4);
        assert_eq!(decode_utf16(&units), "a\u{1F600}b");
        assert_eq!(next_boundary(&units, 1), 3);
        assert_eq!(prev_boundary(&units, 3), 1);
        assert_eq!(char_count(&units), 3);
    }

    #[test]
    fn set_and_get_text() {
        let mut text = field();
        text.set_text("hello");
        assert_eq!(text.text(), "hello");
        assert_eq!(text.length(), 5);
        assert_eq!(text.caret(), 5);
    }

    #[test]
    fn selection_clamping() {
        let mut text = field();
        text.set_text("hello");
        text.set_selection(2, 99);
        assert_eq!(text.get_selection(), (2, 5));
        text.set_selection(4, 1);
        assert_eq!(text.get_selection(), (1, 4));
        text.set_selection(99, 99);
        assert_eq!(text.get_selection(), (5, 5));
    }

    #[test]
    fn insert_and_replace_selection() {
        let mut text = field();
        text.set_text("hello world");
        text.set_selection(6, 11);
        text.replace_selected_text("there");
        assert_eq!(text.text(), "hello there");
        assert_eq!(text.caret(), 11);
        text.set_caret(5);
        text.insert_text("!");
        assert_eq!(text.text(), "hello! there");
    }

    #[test]
    fn delete_text_selection_only() {
        let mut text = field();
        text.set_text("hello");
        text.set_selection(1, 3);
        text.delete_text();
        assert_eq!(text.text(), "hlo");
        text.delete_text();
        assert_eq!(text.text(), "hlo");
    }

    #[test]
    fn backspace_and_delete_forward() {
        let mut text = field();
        text.set_text("abc");
        text.backspace();
        assert_eq!(text.text(), "ab");
        text.set_caret(0);
        text.delete_forward();
        assert_eq!(text.text(), "b");
        text.set_caret(1);
        text.delete_forward();
        assert_eq!(text.text(), "b");
    }

    #[test]
    fn max_chars_truncates() {
        let mut text = field();
        text.set_max_chars(3);
        text.set_text("hello world");
        assert_eq!(text.text(), "hel");
        let mut text = field();
        text.set_max_chars(3);
        text.set_text("ab");
        text.set_caret(2);
        text.insert_text("cdef");
        assert_eq!(text.text(), "abc");
    }

    #[test]
    fn restrict_ranges_and_negation() {
        let mut text = field();
        text.set_restrict(Some("0-9"));
        text.set_text("a1b2c3");
        assert_eq!(text.text(), "123");
        let mut text = field();
        text.set_restrict(Some("^0-9"));
        text.set_text("a1b2");
        assert_eq!(text.text(), "ab");
    }

    #[test]
    fn restrict_escapes_and_case_folding() {
        let mut text = field();
        text.set_restrict(Some("\\-"));
        text.set_text("a-b-c");
        assert_eq!(text.text(), "--");
        let mut text = field();
        text.set_restrict(Some("a-z"));
        text.set_text("AbC");
        assert_eq!(text.text(), "abc");
    }

    #[test]
    fn restrict_toggle_caret() {
        let mut text = field();
        // Without a leading ^, unlisted characters are not
        // allowed at all; ^ only toggles the mode.
        text.set_restrict(Some("a-c^e"));
        text.set_text("abcdef");
        assert_eq!(text.text(), "abc");
        let mut text = field();
        text.set_restrict(Some("^e"));
        text.set_text("abcdef");
        // 'e' is disallowed, but its ASCII uppercase 'E' is
        // allowed, so the case-folding fallback admits it.
        assert_eq!(text.text(), "abcdEf");
    }

    #[test]
    fn multiline_enter_and_tab() {
        let mut text = field();
        assert!(!text.handle_key(Key::Enter));
        assert!(!text.handle_key(Key::Tab));
        assert_eq!(text.text(), "");
        text.set_multiline(true);
        assert!(text.handle_key(Key::Enter));
        assert!(text.handle_key(Key::Tab));
        assert_eq!(text.text(), "\n\t");
    }

    #[test]
    fn single_line_strips_newlines_and_tabs() {
        let mut text = field();
        text.insert_text("a\nb\tc");
        assert_eq!(text.text(), "abc");
    }

    #[test]
    fn caret_movement_code_points() {
        let mut text = field();
        text.set_text("a\u{1F600}b");
        text.set_caret(0);
        text.move_right(false);
        assert_eq!(text.caret(), 1);
        text.move_right(false);
        assert_eq!(text.caret(), 3);
        text.move_right(false);
        assert_eq!(text.caret(), 4);
        text.move_left(false);
        assert_eq!(text.caret(), 3);
    }

    #[test]
    fn home_and_end() {
        let mut text = field();
        text.set_multiline(true);
        text.set_text("one\ntwo");
        text.set_caret(5);
        text.move_home(false);
        assert_eq!(text.caret(), 4);
        text.move_end(false);
        assert_eq!(text.caret(), 7);
    }

    #[test]
    fn up_down_keeps_column() {
        let mut text = field();
        text.set_multiline(true);
        text.set_text("abc\nde\nfghi");
        text.set_caret(2);
        text.move_down(false);
        assert_eq!(text.caret(), 6);
        text.move_up(false);
        assert_eq!(text.caret(), 2);
    }

    #[test]
    fn word_wrap_on_spaces() {
        let mut text = field();
        text.set_word_wrap(true);
        text.set_view_size(24.0, 100.0); // 3 chars per line at 8px
        text.set_text("aa bb cc");
        let lines = text.lines();
        assert_eq!(lines.len(), 3);
        assert_eq!(&text.slice_text(lines[0].start, lines[0].end), "aa ");
        assert_eq!(&text.slice_text(lines[1].start, lines[1].end), "bb ");
        assert_eq!(&text.slice_text(lines[2].start, lines[2].end), "cc");
    }

    #[test]
    fn word_wrap_on_cjk() {
        let mut text = field();
        text.set_word_wrap(true);
        text.set_view_size(16.0, 100.0); // 2 chars per line
        text.set_text("\u{4E2D}\u{6587}\u{5B57}\u{7B26}");
        let lines = text.lines();
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].end, 2);
        assert_eq!(lines[1].end, 4);
    }

    #[test]
    fn metrics_callback_affects_wrap() {
        let mut text = EditText::with_metrics(Rc::new(|s: &str| s.len() as f64 * 10.0));
        text.set_word_wrap(true);
        text.set_view_size(25.0, 100.0);
        text.set_text("abcd");
        assert_eq!(text.lines().len(), 2);
    }

    #[test]
    fn set_and_get_text_format() {
        let mut text = field();
        text.set_text("hello");
        text.set_text_format(
            &TextFormat {
                bold: Some(true),
                ..Default::default()
            },
            0,
            5,
        );
        let format = text.get_text_format(0, 5);
        assert_eq!(format.bold, Some(true));
        assert_eq!(format.italic, None);
    }

    #[test]
    fn get_text_format_merges_disagreement() {
        let mut text = field();
        text.set_text("abcd");
        text.set_text_format(
            &TextFormat {
                bold: Some(true),
                color: Some(0xFF0000),
                ..Default::default()
            },
            0,
            2,
        );
        text.set_text_format(
            &TextFormat {
                italic: Some(true),
                color: Some(0xFF0000),
                ..Default::default()
            },
            2,
            4,
        );
        let merged = text.get_text_format(0, 4);
        assert_eq!(merged.color, Some(0xFF0000));
        assert_eq!(merged.bold, None);
        assert_eq!(merged.italic, None);
    }

    #[test]
    fn set_text_format_splits_spans() {
        let mut text = field();
        text.set_text("abcd");
        text.set_text_format(
            &TextFormat {
                bold: Some(true),
                ..Default::default()
            },
            0,
            4,
        );
        text.set_text_format(
            &TextFormat {
                italic: Some(true),
                ..Default::default()
            },
            1,
            3,
        );
        assert_eq!(text.get_text_format(0, 1).bold, Some(true));
        assert_eq!(text.get_text_format(1, 3).italic, Some(true));
        assert_eq!(text.get_text_format(1, 3).bold, None);
        assert_eq!(text.get_text_format(3, 4).bold, Some(true));
    }

    #[test]
    fn scroll_v_rounding_and_clamping() {
        let mut text = field();
        text.set_multiline(true);
        text.set_line_height(16.0);
        text.set_view_size(200.0, 32.0); // 2 visible lines
        text.set_text("1\n2\n3\n4");
        assert_eq!(text.max_scroll_v(), 3);
        text.set_scroll_v(2.9);
        assert_eq!(text.scroll_v(), 2);
        text.set_scroll_v(99.0);
        assert_eq!(text.scroll_v(), 3);
        text.set_scroll_v(-5.0);
        assert_eq!(text.scroll_v(), 1);
        text.set_scroll_v(f64::NAN);
        assert_eq!(text.scroll_v(), 1);
    }

    #[test]
    fn scroll_h_rules() {
        let mut text = field();
        text.set_view_size(16.0, 100.0);
        text.set_text("hello");
        assert_eq!(text.max_scroll_h(), 24.0);
        text.set_scroll_h(100.0);
        assert_eq!(text.scroll_h(), 24.0);
        text.set_word_wrap(true);
        assert_eq!(text.max_scroll_h(), 0.0);
    }

    #[test]
    fn html_text_entities_and_br() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("<p>Hello &lt;world&gt; &amp; friends</p><br>second");
        assert_eq!(text.text(), "Hello <world> & friends\nsecond");
        assert_eq!(text.html_text(), "<p>Hello &lt;world&gt; &amp; friends</p><br>second");
    }

    #[test]
    fn html_text_numeric_entities() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("&#65;&#x42;&quot;&apos;");
        assert_eq!(text.text(), "AB\"'");
    }

    #[test]
    fn html_text_format_spans() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("<b>bold</b> plain <i>italic</i>");
        assert_eq!(text.get_text_format(0, 4).bold, Some(true));
        assert_eq!(text.get_text_format(5, 10).bold, None);
        assert_eq!(text.get_text_format(11, 17).italic, Some(true));
    }

    #[test]
    fn html_text_font_attributes() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("<font face=\"Arial\" size=\"12\" color=\"#FF0000\">styled</font>");
        let format = text.get_text_format(0, 6);
        assert_eq!(format.font.as_deref(), Some("Arial"));
        assert_eq!(format.size, Some(12.0));
        assert_eq!(format.color, Some(0xFF0000));
    }

    #[test]
    fn html_text_getter_escapes_plain_text() {
        let mut text = field();
        text.set_text("a<b&c");
        assert_eq!(text.html_text(), "a&lt;b&amp;c");
    }

    #[test]
    fn handle_key_char_and_backspace() {
        let mut text = field();
        assert!(text.handle_key(Key::Char('x')));
        assert_eq!(text.text(), "x");
        assert!(text.handle_key(Key::Backspace));
        assert_eq!(text.text(), "");
    }

    #[test]
    fn shift_extend_selection() {
        let mut text = field();
        text.set_text("hello");
        text.set_caret(1);
        text.move_right(true);
        assert_eq!(text.get_selection(), (1, 2));
        text.move_right(true);
        assert_eq!(text.get_selection(), (1, 3));
    }

    #[test]
    fn lines_hard_breaks() {
        let mut text = field();
        text.set_multiline(true);
        text.set_text("a\n\nb");
        let lines = text.lines();
        assert_eq!(lines.len(), 3);
        assert_eq!(lines[1].start, 2);
        assert_eq!(lines[1].end, 2);
    }

    #[test]
    fn restrict_allows_empty_pattern() {
        let mut text = field();
        text.set_restrict(Some(""));
        text.set_text("abc");
        assert_eq!(text.text(), "");
    }

    #[test]
    fn restrict_inverted_range() {
        let mut text = field();
        text.set_restrict(Some("z-a"));
        text.set_text("zab");
        assert_eq!(text.text(), "z");
    }

    #[test]
    fn restrict_trailing_range() {
        let mut text = field();
        text.set_restrict(Some("a-"));
        text.set_text("abc");
        assert_eq!(text.text(), "a");
    }

    #[test]
    fn insert_respects_restrict_and_max_chars() {
        let mut text = field();
        text.set_restrict(Some("0-9"));
        text.set_max_chars(2);
        text.set_text("1");
        text.insert_text("2a3");
        assert_eq!(text.text(), "12");
    }

    #[test]
    fn default_format_applies_to_unformatted() {
        let mut text = field();
        text.set_default_format(TextFormat {
            bold: Some(true),
            ..Default::default()
        });
        text.set_text("hi");
        assert_eq!(text.get_text_format(0, 2).bold, Some(true));
    }

    #[test]
    fn char_count_and_length_differ_for_surrogates() {
        let mut text = field();
        text.set_text("a\u{1F600}b");
        assert_eq!(text.length(), 4);
        assert_eq!(text.char_count(), 3);
    }

    #[test]
    fn move_up_down_at_edges() {
        let mut text = field();
        text.set_multiline(true);
        text.set_text("abc");
        text.set_caret(1);
        text.move_up(false);
        assert_eq!(text.caret(), 1);
        text.move_down(false);
        assert_eq!(text.caret(), 1);
    }

    #[test]
    fn html_paragraph_break() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("<p>one</p><p>two</p>");
        assert_eq!(text.text(), "one\ntwo");
    }

    #[test]
    fn html_unknown_tags_ignored() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("<div><span>plain</span></div>");
        assert_eq!(text.text(), "plain");
    }

    #[test]
    fn insert_at_selection_start_keeps_tail() {
        let mut text = field();
        text.set_text("abcd");
        text.set_selection(1, 3);
        text.insert_text("X");
        assert_eq!(text.text(), "aXd");
        assert_eq!(text.caret(), 2);
    }

    #[test]
    fn delete_forward_with_selection() {
        let mut text = field();
        text.set_text("hello");
        text.set_selection(1, 4);
        text.delete_forward();
        assert_eq!(text.text(), "ho");
    }

    #[test]
    fn up_down_clamps_to_short_line() {
        let mut text = field();
        text.set_multiline(true);
        text.set_text("abcdef\ngh");
        text.set_caret(5);
        text.move_down(false);
        assert_eq!(text.caret(), 9); // end of "gh" line
    }

    #[test]
    fn wrap_breaks_long_word() {
        let mut text = field();
        text.set_word_wrap(true);
        text.set_view_size(24.0, 100.0);
        text.set_text("abcdefgh");
        assert_eq!(text.lines().len(), 3);
    }

    #[test]
    fn get_text_format_single_position() {
        let mut text = field();
        text.set_text("abc");
        text.set_text_format(
            &TextFormat {
                underline: Some(true),
                ..Default::default()
            },
            1,
            2,
        );
        assert_eq!(text.get_text_format(1, 1).underline, Some(true));
        assert_eq!(text.get_text_format(0, 0).underline, None);
    }

    #[test]
    fn html_text_underlined_and_nested() {
        let mut text = field();
        text.set_multiline(true);
        text.set_html_text("<b><i>both</i></b>");
        let format = text.get_text_format(0, 4);
        assert_eq!(format.bold, Some(true));
        assert_eq!(format.italic, Some(true));
    }

    #[test]
    fn html_text_br_in_single_line_ignored() {
        let mut text = field();
        text.set_html_text("one<br>two");
        assert_eq!(text.text(), "onetwo");
    }

    #[test]
    fn scroll_h_negative_uses_abs() {
        let mut text = field();
        text.set_view_size(16.0, 100.0);
        text.set_text("hello");
        text.set_scroll_h(-10.0);
        assert_eq!(text.scroll_h(), 10.0);
    }

    #[test]
    fn restrict_left_truncated_range() {
        let mut text = field();
        text.set_restrict(Some("-z"));
        text.set_text("ab\u{05}z\u{7F}");
        // Truncated left range behaves like \0-z: \u{05} is
        // inside, \u{7F} (127 > 'z') is outside.
        assert_eq!(text.text(), "ab\u{05}z");
    }

    #[test]
    fn scroll_v_empty_text() {
        let mut text = field();
        text.set_scroll_v(5.0);
        assert_eq!(text.scroll_v(), 1);
        assert_eq!(text.max_scroll_v(), 1);
    }
}
