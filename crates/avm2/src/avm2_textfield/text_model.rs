#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFieldType {
    Dynamic,
    Input,
}

impl TextFieldType {
    pub fn as_str(self) -> &'static str {
        match self {
            TextFieldType::Dynamic => "dynamic",
            TextFieldType::Input => "input",
        }
    }

    pub fn from_str(value: &str) -> Option<TextFieldType> {
        match value {
            "dynamic" => Some(TextFieldType::Dynamic),
            "input" => Some(TextFieldType::Input),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFieldAutoSize {
    None,
    Left,
    Center,
    Right,
}

impl TextFieldAutoSize {
    pub fn as_str(self) -> &'static str {
        match self {
            TextFieldAutoSize::None => "none",
            TextFieldAutoSize::Left => "left",
            TextFieldAutoSize::Center => "center",
            TextFieldAutoSize::Right => "right",
        }
    }

    pub fn from_str(value: &str) -> Option<TextFieldAutoSize> {
        match value {
            "none" => Some(TextFieldAutoSize::None),
            "left" => Some(TextFieldAutoSize::Left),
            "center" => Some(TextFieldAutoSize::Center),
            "right" => Some(TextFieldAutoSize::Right),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AntiAliasType {
    Normal,
    Advanced,
    DeviceFonts,
}

impl AntiAliasType {
    pub fn as_str(self) -> &'static str {
        match self {
            AntiAliasType::Normal => "normal",
            AntiAliasType::Advanced => "advanced",
            AntiAliasType::DeviceFonts => "device fonts",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GridFitType {
    None,
    Pixel,
    SubPixel,
}

impl GridFitType {
    pub fn as_str(self) -> &'static str {
        match self {
            GridFitType::None => "none",
            GridFitType::Pixel => "pixel",
            GridFitType::SubPixel => "subpixel",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFormatAlign {
    Left,
    Center,
    Right,
    Justify,
    Start,
    End,
}

impl TextFormatAlign {
    pub fn as_str(self) -> &'static str {
        match self {
            TextFormatAlign::Left => "left",
            TextFormatAlign::Center => "center",
            TextFormatAlign::Right => "right",
            TextFormatAlign::Justify => "justify",
            TextFormatAlign::Start => "start",
            TextFormatAlign::End => "end",
        }
    }

    pub fn from_str(value: &str) -> Option<TextFormatAlign> {
        match value {
            "left" => Some(TextFormatAlign::Left),
            "center" => Some(TextFormatAlign::Center),
            "right" => Some(TextFormatAlign::Right),
            "justify" => Some(TextFormatAlign::Justify),
            "start" => Some(TextFormatAlign::Start),
            "end" => Some(TextFormatAlign::End),
            _ => None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextFormatDisplay {
    Block,
    Inline,
}

impl TextFormatDisplay {
    pub fn as_str(self) -> &'static str {
        match self {
            TextFormatDisplay::Block => "block",
            TextFormatDisplay::Inline => "inline",
        }
    }
}

/// `flash.text.TextLineMetrics`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextLineMetrics {
    pub x: f64,
    pub width: f64,
    pub height: f64,
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
}

// ---------------------------------------------------------------------------
// TextFormat (nullable fields inherit from the default format)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    pub font: Option<String>,
    pub size: Option<f64>,
    pub color: Option<u32>,
    pub bold: Option<bool>,
    pub italic: Option<bool>,
    pub underline: Option<bool>,
    pub url: Option<String>,
    pub target: Option<String>,
    pub align: Option<TextFormatAlign>,
    pub left_margin: Option<f64>,
    pub right_margin: Option<f64>,
    pub indent: Option<f64>,
    pub leading: Option<f64>,
    pub kerning: Option<bool>,
    pub letter_spacing: Option<f64>,
    pub bullet: Option<bool>,
    pub display: Option<TextFormatDisplay>,
    pub block_indent: Option<f64>,
}

impl TextFormat {
    /// Flash's default text format (corpus `edittext_html`):
    /// Times 12, black, left aligned, block display, kerning off,
    /// zero margins/indent/leading/letter-spacing/block-indent.
    pub fn flash_default() -> TextFormat {
        TextFormat {
            font: Some("Times".to_string()),
            size: Some(12.0),
            color: Some(0x000000),
            bold: Some(false),
            italic: Some(false),
            underline: Some(false),
            url: None,
            target: None,
            align: Some(TextFormatAlign::Left),
            left_margin: Some(0.0),
            right_margin: Some(0.0),
            indent: Some(0.0),
            leading: Some(0.0),
            kerning: Some(false),
            letter_spacing: Some(0.0),
            bullet: Some(false),
            display: Some(TextFormatDisplay::Block),
            block_indent: Some(0.0),
        }
    }

    /// Overlay `other`'s non-null fields onto `self`.
    pub fn merged(&self, other: &TextFormat) -> TextFormat {
        let mut out = self.clone();
        if other.font.is_some() {
            out.font = other.font.clone();
        }
        if other.size.is_some() {
            out.size = other.size;
        }
        if other.color.is_some() {
            out.color = other.color;
        }
        if other.bold.is_some() {
            out.bold = other.bold;
        }
        if other.italic.is_some() {
            out.italic = other.italic;
        }
        if other.underline.is_some() {
            out.underline = other.underline;
        }
        if other.url.is_some() {
            out.url = other.url.clone();
        }
        if other.target.is_some() {
            out.target = other.target.clone();
        }
        if other.align.is_some() {
            out.align = other.align;
        }
        if other.left_margin.is_some() {
            out.left_margin = other.left_margin;
        }
        if other.right_margin.is_some() {
            out.right_margin = other.right_margin;
        }
        if other.indent.is_some() {
            out.indent = other.indent;
        }
        if other.leading.is_some() {
            out.leading = other.leading;
        }
        if other.kerning.is_some() {
            out.kerning = other.kerning;
        }
        if other.letter_spacing.is_some() {
            out.letter_spacing = other.letter_spacing;
        }
        if other.bullet.is_some() {
            out.bullet = other.bullet;
        }
        if other.display.is_some() {
            out.display = other.display;
        }
        if other.block_indent.is_some() {
            out.block_indent = other.block_indent;
        }
        out
    }

    pub fn resolved(&self, default: &TextFormat) -> TextFormat {
        default.merged(self)
    }

    pub fn size_or(&self, default: &TextFormat) -> f64 {
        self.size.or(default.size).unwrap_or(12.0)
    }

    pub fn color_or(&self, default: &TextFormat) -> u32 {
        self.color.or(default.color).unwrap_or(0)
    }

    pub fn font_or<'a>(&'a self, default: &'a TextFormat) -> &'a str {
        self.font
            .as_deref()
            .or(default.font.as_deref())
            .unwrap_or("Times")
    }

    pub fn bold_or(&self, default: &TextFormat) -> bool {
        self.bold.or(default.bold).unwrap_or(false)
    }

    pub fn italic_or(&self, default: &TextFormat) -> bool {
        self.italic.or(default.italic).unwrap_or(false)
    }

    pub fn underline_or(&self, default: &TextFormat) -> bool {
        self.underline.or(default.underline).unwrap_or(false)
    }

    pub fn align_or(&self, default: &TextFormat) -> TextFormatAlign {
        self.align.or(default.align).unwrap_or(TextFormatAlign::Left)
    }

    pub fn leading_or(&self, default: &TextFormat) -> f64 {
        self.leading.or(default.leading).unwrap_or(0.0)
    }

    pub fn kerning_or(&self, default: &TextFormat) -> bool {
        self.kerning.or(default.kerning).unwrap_or(false)
    }
}

/// Minimal `flash.accessibility.AccessibilityProperties` model.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AccessibilityProperties {
    pub name: Option<String>,
    pub description: Option<String>,
    pub silent: bool,
    pub force_simple: bool,
    pub no_autocomplete: bool,
}

/// A formatted run over the text: character range `[start, end)`
/// with a fully-resolved format, or an inline image.
#[derive(Clone, Debug, PartialEq)]
pub struct TextRun {
    pub start: usize,
    pub end: usize,
    pub format: TextFormat,
    /// `<img src="...">` image source; image runs occupy no text
    /// characters in this model.
    pub image: Option<String>,
}

impl TextRun {
    pub fn text_run(start: usize, end: usize, format: TextFormat) -> TextRun {
        TextRun {
            start,
            end,
            format,
            image: None,
        }
    }

    pub fn image_run(at: usize, src: String) -> TextRun {
        TextRun {
            start: at,
            end: at,
            format: TextFormat::default(),
            image: Some(src),
        }
    }

    pub fn is_image(&self) -> bool {
        self.image.is_some()
    }
}

// ---------------------------------------------------------------------------
// Errors (ids/messages from Ruffle's AVM2 layer)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TextFieldError {
    pub id: u32,
    pub message: String,
}

impl TextFieldError {
    pub fn new(id: u32, message: impl Into<String>) -> TextFieldError {
        TextFieldError {
            id,
            message: message.into(),
        }
    }

    pub fn error_id(&self) -> u32 {
        self.id
    }

    pub fn index_out_of_bounds() -> TextFieldError {
        TextFieldError::new(2006, "The supplied index is out of bounds.")
    }

    pub fn must_be_non_null(parameter: &str) -> TextFieldError {
        TextFieldError::new(2007, format!("Parameter {parameter} must be non-null."))
    }

    pub fn must_be_accepted_value(parameter: &str) -> TextFieldError {
        TextFieldError::new(
            2008,
            format!("Parameter {parameter} must be one of the accepted values."),
        )
    }
}

impl std::fmt::Display for TextFieldError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Error #{}: {}", self.id, self.message)
    }
}

impl std::error::Error for TextFieldError {}

// ---------------------------------------------------------------------------
// restrict: Flash interval-list semantics (ported from Ruffle's
// EditTextRestrict; this is NOT a full regular expression)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
enum RestrictToken {
    Char(char),
    Caret,
    Range,
}

/// Parsed `restrict` pattern: allowed and disallowed char intervals.
#[derive(Clone, Debug, PartialEq)]
pub struct Restrict {
    /// Original pattern; `None` means allow all, `Some("")` allows
    /// nothing.
    pub value: Option<String>,
    allowed: Vec<(char, char)>,
    disallowed: Vec<(char, char)>,
}

impl Default for Restrict {
    fn default() -> Self {
        Restrict::allow_all()
    }
}

impl Restrict {
    const INTERVAL_ALL: (char, char) = ('\0', char::MAX);

    pub fn allow_all() -> Restrict {
        Restrict {
            value: None,
            allowed: vec![Self::INTERVAL_ALL],
            disallowed: vec![],
        }
    }

    pub fn allow_none() -> Restrict {
        Restrict {
            value: Some(String::new()),
            allowed: vec![],
            disallowed: vec![],
        }
    }

    pub fn from_pattern(pattern: Option<&str>) -> Restrict {
        match pattern {
            None => Restrict::allow_all(),
            Some(string) => Restrict::from_string(string),
        }
    }

    pub fn from_string(string: &str) -> Restrict {
        if string.is_empty() {
            return Restrict::allow_none();
        }
        let tokens = Self::tokenize(string);
        let (allowed, disallowed) = Self::parse(&tokens);
        Restrict {
            value: Some(string.to_string()),
            allowed,
            disallowed,
        }
    }

    fn tokenize(string: &str) -> Vec<RestrictToken> {
        let mut chars = string.chars();
        let mut tokens = Vec::new();
        while let Some(c) = chars.next() {
            match c {
                // Backslash escapes the next character; a truncated
                // escape at the end is ignored.
                '\\' => {
                    if let Some(escaped) = chars.next() {
                        tokens.push(RestrictToken::Char(escaped));
                    }
                }
                '^' => tokens.push(RestrictToken::Caret),
                '-' => tokens.push(RestrictToken::Range),
                c => tokens.push(RestrictToken::Char(c)),
            }
        }
        tokens
    }

    fn parse(tokens: &[RestrictToken]) -> (Vec<(char, char)>, Vec<(char, char)>) {
        let mut allowed: Vec<(char, char)> = Vec::new();
        let mut disallowed: Vec<(char, char)> = Vec::new();
        let mut current: Vec<(char, char)> = Vec::new();
        let mut last_char: Option<char> = None;
        let mut now_allowing = true;
        let mut index = 0;
        while index < tokens.len() {
            match tokens[index] {
                RestrictToken::Char(c) => {
                    current.push((c, c));
                    last_char = Some(c);
                    index += 1;
                }
                RestrictToken::Caret => {
                    if now_allowing {
                        if current.is_empty() && allowed.is_empty() {
                            // Leading ^: start from all characters.
                            allowed.push(Self::INTERVAL_ALL);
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
                RestrictToken::Range => {
                    let range_start = match last_char {
                        Some(c) => {
                            current.pop();
                            c
                        }
                        // Left-truncated "-z" is equivalent to \0-z.
                        None => '\0',
                    };
                    let range_end = match tokens.get(index + 1) {
                        Some(RestrictToken::Char(c)) => {
                            index += 1;
                            *c
                        }
                        // Right-truncated "a-" is equivalent to "a".
                        _ => range_start,
                    };
                    // Inverted ranges (z-a) collapse to the first char.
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
        (allowed, disallowed)
    }

    fn intervals_contain(character: char, intervals: &[(char, char)]) -> bool {
        intervals
            .iter()
            .any(|&(lo, hi)| character >= lo && character <= hi)
    }

    pub fn is_allowed(&self, character: char) -> bool {
        Self::intervals_contain(character, &self.allowed)
            && !Self::intervals_contain(character, &self.disallowed)
    }

    /// Flash's case fallback: accept the char, else its uppercase,
    /// else its lowercase form.
    pub fn to_allowed(&self, character: char) -> Option<char> {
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

    /// Keep only allowed characters (with case fallback), returning
    /// the filtered string.
    pub fn filter(&self, text: &str) -> String {
        text.chars()
            .filter_map(|c| self.to_allowed(c))
            .collect()
    }
}

// ---------------------------------------------------------------------------
// Text measurement (pluggable) and layout
// ---------------------------------------------------------------------------

/// Pluggable char-width / line-metrics callback. The host supplies
/// real font metrics; tests use simple fixed metrics.
pub trait TextMetrics {
    fn char_width(&self, ch: char, format: &TextFormat) -> f64;
    /// `(ascent, descent, leading)` for a run's format.
    fn line_metrics(&self, format: &TextFormat) -> (f64, f64, f64);
}

/// Simple fixed metrics for tests: every char is `size / 2` wide,
/// ascent = size, descent = size / 5, leading = 0.
pub struct FixedMetrics;

impl TextMetrics for FixedMetrics {
    fn char_width(&self, _ch: char, format: &TextFormat) -> f64 {
        format.size.unwrap_or(12.0) / 2.0
    }

    fn line_metrics(&self, format: &TextFormat) -> (f64, f64, f64) {
        let size = format.size.unwrap_or(12.0);
        (size, size / 5.0, 0.0)
    }
}

/// One laid-out line of text.
#[derive(Clone, Debug, PartialEq)]
pub struct LineLayout {
    /// Char range `[start, end)` into the field text.
    pub start: usize,
    pub end: usize,
    pub width: f64,
    pub height: f64,
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
    /// Paragraph (\\r-delimited segment) index.
    pub paragraph: usize,
}

// ---------------------------------------------------------------------------
// TextField
// ---------------------------------------------------------------------------

pub struct TextField {
    /// `type` property.
    pub field_type: TextFieldType,
    pub name: String,
    pub selectable: bool,
    pub mouse_enabled: bool,
    pub mouse_wheel_enabled: bool,
    pub multiline: bool,
    pub word_wrap: bool,
    pub auto_size: TextFieldAutoSize,
    pub display_as_password: bool,
    /// 0 means unlimited.
    pub max_chars: i32,
    pub restrict: Restrict,
    /// Field text; newlines are stored as `\r`.
    pub text: String,
    pub is_html: bool,
    pub default_text_format: TextFormat,
    /// Formatted runs over `text` (char indices).
    pub runs: Vec<TextRun>,
    pub caret_index: usize,
    pub selection_begin: usize,
    pub selection_end: usize,
    // Display properties.
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub alpha: f64,
    pub visible: bool,
    pub rotation: f64,
    pub scale_x: f64,
    pub scale_y: f64,
    pub background: bool,
    pub background_color: u32,
    pub border: bool,
    pub border_color: u32,
    pub condense_white: bool,
    pub embed_fonts: bool,
    pub grid_fit_type: GridFitType,
    pub sharpness: f64,
    pub thickness: f64,
    pub anti_alias_type: AntiAliasType,
    pub always_show_selection: bool,
    pub accessibility_properties: Option<AccessibilityProperties>,
    /// `copyToClipboard` target (model helper).
    pub clipboard: String,
}

impl Default for TextField {
    fn default() -> Self {
        TextField::new()
    }
}

impl TextField {
    /// `new TextField()`: dynamic, Flash default format and display
    /// properties (100x100 field, white background color).
    pub fn new() -> TextField {
        let default = TextFormat::flash_default();
        TextField {
            field_type: TextFieldType::Dynamic,
            name: String::new(),
            selectable: true,
            mouse_enabled: true,
            mouse_wheel_enabled: true,
            multiline: false,
            word_wrap: false,
            auto_size: TextFieldAutoSize::None,
            display_as_password: false,
            max_chars: 0,
            restrict: Restrict::allow_all(),
            text: String::new(),
            is_html: false,
            default_text_format: default.clone(),
            runs: vec![TextRun::text_run(0, 0, default)],
            caret_index: 0,
            selection_begin: 0,
            selection_end: 0,
            width: 100.0,
            height: 100.0,
            x: 0.0,
            y: 0.0,
            alpha: 1.0,
            visible: true,
            rotation: 0.0,
            scale_x: 1.0,
            scale_y: 1.0,
            background: false,
            background_color: 0xFFFFFF,
            border: false,
            border_color: 0,
            condense_white: false,
            embed_fonts: false,
            grid_fit_type: GridFitType::None,
            sharpness: 0.0,
            thickness: 0.0,
            anti_alias_type: AntiAliasType::Normal,
            always_show_selection: false,
            accessibility_properties: None,
            clipboard: String::new(),
        }
    }

    // -- validated enum setters ------------------------------------------------

    /// `type` setter from its AS3 string value; invalid values raise
    /// #2008.
    pub fn set_type_str(&mut self, value: &str) -> Result<(), TextFieldError> {
        match TextFieldType::from_str(value) {
            Some(field_type) => {
                self.field_type = field_type;
                Ok(())
            }
            None => Err(TextFieldError::must_be_accepted_value("type")),
        }
    }

    /// `autoSize` setter from its AS3 string value; invalid values
    /// raise #2008.
    pub fn set_auto_size_str(&mut self, value: &str) -> Result<(), TextFieldError> {
        match TextFieldAutoSize::from_str(value) {
            Some(auto_size) => {
                self.auto_size = auto_size;
                Ok(())
            }
            None => Err(TextFieldError::must_be_accepted_value("autoSize")),
        }
    }

    /// `defaultTextFormat` setter; null raises #2007. Setting the
    /// default re-formats the whole text with it.
    pub fn set_default_text_format(
        &mut self,
        format: Option<TextFormat>,
    ) -> Result<(), TextFieldError> {
        let format = format.ok_or_else(|| TextFieldError::must_be_non_null("format"))?;
        let len = self.length();
        self.default_text_format = format.clone();
        self.runs = vec![TextRun::text_run(0, len, format)];
        Ok(())
    }

    // -- text / htmlText ---------------------------------------------------------

    /// Number of characters (Unicode scalar values, not UTF-16 units).
    pub fn length(&self) -> usize {
        self.text.chars().count()
    }

    pub fn text(&self) -> &str {
        &self.text
    }

    /// `text` setter: newlines are normalized (`\r\n` and `\n` become
    /// `\r`); the content is plain text (no entity decoding) formatted
    /// with the default format. Programmatic assignment is not
    /// truncated by `maxChars`.
    pub fn set_text(&mut self, value: &str) {
        self.is_html = false;
        self.text = normalize_newlines(value);
        let len = self.length();
        let format = self.default_text_format.clone();
        self.runs = vec![TextRun::text_run(0, len, format)];
        self.clamp_selection();
    }

    /// `htmlText` setter: parses HTML into formatted runs.
    pub fn set_html_text(&mut self, value: &str) {
        let (text, runs) = parse_html(value, &self.default_text_format, self.condense_white);
        self.is_html = true;
        self.text = text;
        self.runs = runs;
        self.clamp_selection();
    }

    /// `htmlText` getter: Flash-style serialization of the runs.
    pub fn html_text(&self) -> String {
        serialize_html(&self.text, &self.runs, &self.default_text_format)
    }

    fn clamp_selection(&mut self) {
        let len = self.length();
        self.caret_index = self.caret_index.min(len);
        self.selection_begin = self.selection_begin.min(len);
        self.selection_end = self.selection_end.min(len);
    }

    // -- selection ----------------------------------------------------------------

    /// `setSelection(beginIndex, endIndex)`; `endIndex == -1` selects
    /// to the end. Out-of-range indices raise #2006.
    pub fn set_selection(&mut self, begin: i64, end: i64) -> Result<(), TextFieldError> {
        let len = self.length() as i64;
        if begin < 0 || begin > len {
            return Err(TextFieldError::index_out_of_bounds());
        }
        let end = if end == -1 { len } else { end };
        if end < begin || end > len {
            return Err(TextFieldError::index_out_of_bounds());
        }
        self.selection_begin = begin as usize;
        self.selection_end = end as usize;
        self.caret_index = self.selection_end;
        Ok(())
    }

    pub fn selected_text(&self) -> String {
        slice_chars(&self.text, self.selection_begin, self.selection_end)
    }

    // -- editing methods ------------------------------------------------------------

    /// `appendText` = `replaceText(length, length, text)`.
    pub fn append_text(&mut self, value: &str) -> Result<(), TextFieldError> {
        let len = self.length() as i64;
        self.replace_text(len, len, value)
    }

    /// `insertText(index, text)`.
    pub fn insert_text(&mut self, index: i64, value: &str) -> Result<(), TextFieldError> {
        self.replace_text(index, index, value)
    }

    /// `replaceText(beginIndex, endIndex, newText)`. The inserted
    /// text passes through `restrict` and is truncated to `maxChars`
    /// (user-input-like methods only).
    pub fn replace_text(
        &mut self,
        begin: i64,
        end: i64,
        value: &str,
    ) -> Result<(), TextFieldError> {
        let len = self.length() as i64;
        if begin < 0 || end < begin || end > len {
            return Err(TextFieldError::index_out_of_bounds());
        }
        let (begin, end) = (begin as usize, end as usize);
        let mut inserted: Vec<char> = self.restrict.filter(value).chars().collect();
        if self.max_chars > 0 {
            let max = self.max_chars as usize;
            let current = self.length();
            let kept = current - (end - begin);
            if kept + inserted.len() > max {
                inserted.truncate(max.saturating_sub(kept));
            }
        }
        let format = self.format_at(begin).unwrap_or_else(|| self.default_text_format.clone());
        // Splice the text.
        let mut chars: Vec<char> = self.text.chars().collect();
        chars.splice(begin..end, inserted.iter().copied());
        self.text = chars.into_iter().collect();
        // Rebuild runs: drop runs overlapping the edit, insert one
        // run for the inserted text, shift the rest, re-merge.
        let inserted_len = inserted.len();
        let removed = end - begin;
        let delta = inserted_len as i64 - removed as i64;
        let mut new_runs: Vec<TextRun> = Vec::new();
        for run in &self.runs {
            if run.is_image() {
                if run.start >= end {
                    let mut run = run.clone();
                    run.start = shift_index(run.start, delta);
                    run.end = shift_index(run.end, delta);
                    new_runs.push(run);
                } else if run.start < begin {
                    new_runs.push(run.clone());
                }
                continue;
            }
            if run.end <= begin {
                new_runs.push(run.clone());
            } else if run.start >= end {
                let mut run = run.clone();
                run.start = shift_index(run.start, delta);
                run.end = shift_index(run.end, delta);
                new_runs.push(run);
            }
            // Runs overlapping [begin, end) are dropped.
        }
        if inserted_len > 0 {
            new_runs.push(TextRun::text_run(begin, begin + inserted_len, format));
        }
        new_runs.sort_by_key(|run| run.start);
        self.runs = merge_runs(new_runs);
        self.selection_begin = begin + inserted_len;
        self.selection_end = begin + inserted_len;
        self.caret_index = begin + inserted_len;
        Ok(())
    }

    /// `replaceSelectedText`.
    pub fn replace_selected_text(&mut self, value: &str) -> Result<(), TextFieldError> {
        let begin = self.selection_begin as i64;
        let end = self.selection_end as i64;
        self.replace_text(begin, end, value)
    }

    /// `copyToClipboard` (model helper): copies the selected text
    /// into the field's clipboard buffer.
    pub fn copy_to_clipboard(&mut self) {
        self.clipboard = self.selected_text();
    }

    pub fn clipboard_text(&self) -> &str {
        &self.clipboard
    }

    // -- format queries --------------------------------------------------------------

    /// `getTextFormat(beginIndex, endIndex)` index conventions follow
    /// Ruffle: both -1 means the whole text; begin -1 means 0; end -1
    /// means begin+1; out-of-range indices raise #2006. When
    /// begin >= end the all-null `TextFormat::default()` is returned.
    pub fn get_text_format(&self, begin: i64, end: i64) -> Result<TextFormat, TextFieldError> {
        let len = self.length() as i64;
        let (begin, end) = if begin == -1 && end == -1 {
            (0, len)
        } else {
            let begin = if begin == -1 { 0 } else { begin };
            if begin < 0 || begin >= len {
                return Err(TextFieldError::index_out_of_bounds());
            }
            let end = if end == -1 { begin + 1 } else { end };
            if end <= 0 || end > len {
                return Err(TextFieldError::index_out_of_bounds());
            }
            (begin, end)
        };
        if begin < end {
            Ok(self.merged_format(begin as usize, end as usize))
        } else {
            Ok(TextFormat::default())
        }
    }

    /// `setTextFormat(format, beginIndex, endIndex)`; a null format
    /// raises #2007. Only the format's non-null fields are applied.
    pub fn set_text_format(
        &mut self,
        format: Option<TextFormat>,
        begin: i64,
        end: i64,
    ) -> Result<(), TextFieldError> {
        let format = format.ok_or_else(|| TextFieldError::must_be_non_null("format"))?;
        let len = self.length() as i64;
        let (begin, end) = if begin == -1 && end == -1 {
            (0, len)
        } else {
            let begin = if begin == -1 { 0 } else { begin };
            if begin < 0 || begin >= len {
                return Err(TextFieldError::index_out_of_bounds());
            }
            let end = if end == -1 { begin + 1 } else { end };
            if end <= 0 || end > len {
                return Err(TextFieldError::index_out_of_bounds());
            }
            (begin, end)
        };
        let (begin, end) = (begin as usize, end as usize);
        if begin >= end {
            return Ok(());
        }
        // Split runs at the range boundaries and apply the format's
        // non-null fields inside the range.
        let mut new_runs: Vec<TextRun> = Vec::new();
        for run in &self.runs {
            if run.is_image() {
                new_runs.push(run.clone());
                continue;
            }
            if run.end <= begin || run.start >= end {
                new_runs.push(run.clone());
                continue;
            }
            let mut cursor = run.start;
            if run.start < begin {
                new_runs.push(TextRun::text_run(run.start, begin, run.format.clone()));
                cursor = begin;
            }
            let inner_end = run.end.min(end);
            if cursor < inner_end {
                let merged = run.format.merged(&format);
                new_runs.push(TextRun::text_run(cursor, inner_end, merged));
            }
            if run.end > end {
                new_runs.push(TextRun::text_run(end, run.end, run.format.clone()));
            }
        }
        self.runs = merge_runs(new_runs);
        Ok(())
    }

    /// Fully-resolved format of the runs overlapping `[begin, end)`,
    /// merged onto the default format (later runs win).
    pub fn merged_format(&self, begin: usize, end: usize) -> TextFormat {
        let mut out = self.default_text_format.clone();
        for run in &self.runs {
            if run.is_image() {
                continue;
            }
            if run.start < end && run.end > begin {
                out = out.merged(&run.format);
            }
        }
        out
    }

    /// Format in effect at char index `index`.
    pub fn format_at(&self, index: usize) -> Option<TextFormat> {
        self.runs
            .iter()
            .find(|run| !run.is_image() && run.start <= index && index < run.end)
            .map(|run| run.format.clone())
    }

    /// All formatted runs.
    pub fn text_runs(&self) -> &[TextRun] {
        &self.runs
    }

    /// `getTextRunInfo`-style helper: the run covering `char_index`.
    pub fn get_text_run_info(&self, char_index: usize) -> Option<TextRun> {
        self.runs
            .iter()
            .find(|run| {
                if run.is_image() {
                    run.start == char_index
                } else {
                    run.start <= char_index && char_index < run.end
                }
            })
            .cloned()
    }

    // -- raw / xml helpers -------------------------------------------------------------

    /// Model helper: the text with `\r` newlines converted to `\n`.
    pub fn get_raw_text(&self) -> String {
        self.text.replace('\r', "\n")
    }

    /// Model helper: XML-style serialization (same as `htmlText`).
    pub fn get_xml_text(&self) -> String {
        self.html_text()
    }

    // -- layout ----------------------------------------------------------------------

    /// Lay out the text into lines using the supplied metrics and
    /// available width. Hard breaks are `\r` (when multiline);
    /// soft wrapping breaks at spaces when `word_wrap` and `width >
    /// 0`. A non-multiline field lays out as a single line.
    pub fn layout(&self, metrics: &dyn TextMetrics, width: f64) -> Vec<LineLayout> {
        layout_text(
            &self.text,
            &self.runs,
            &self.default_text_format,
            metrics,
            width,
            self.multiline,
            self.word_wrap,
        )
    }

    pub fn num_lines(&self, metrics: &dyn TextMetrics, width: f64) -> usize {
        self.layout(metrics, width).len()
    }

    pub fn text_width(&self, metrics: &dyn TextMetrics, width: f64) -> f64 {
        self.layout(metrics, width)
            .iter()
            .map(|line| line.width)
            .fold(0.0, f64::max)
    }

    pub fn text_height(&self, metrics: &dyn TextMetrics, width: f64) -> f64 {
        self.layout(metrics, width)
            .iter()
            .map(|line| line.height)
            .sum()
    }

    // -- line and point queries ---------------------------------------------------------

    /// `getLineMetrics(lineIndex)`; #2006 for invalid line indices.
    pub fn get_line_metrics(
        &self,
        line: i64,
        metrics: &dyn TextMetrics,
        width: f64,
    ) -> Result<TextLineMetrics, TextFieldError> {
        let lines = self.layout(metrics, width);
        if line < 0 || line as usize >= lines.len() {
            return Err(TextFieldError::index_out_of_bounds());
        }
        let line = &lines[line as usize];
        Ok(TextLineMetrics {
            x: 0.0,
            width: line.width,
            height: line.height,
            ascent: line.ascent,
            descent: line.descent,
            leading: line.leading,
        })
    }

    /// `getLineText(lineIndex)`; #2006 for invalid line indices.
    /// The returned text excludes the trailing `\r`.
    pub fn get_line_text(
        &self,
        line: i64,
        metrics: &dyn TextMetrics,
        width: f64,
    ) -> Result<String, TextFieldError> {
        let lines = self.layout(metrics, width);
        if line < 0 || line as usize >= lines.len() {
            return Err(TextFieldError::index_out_of_bounds());
        }
        let line = &lines[line as usize];
        Ok(slice_chars(&self.text, line.start, line.end))
    }

    /// `getLineLength`-style helper; #2006 for invalid indices.
    pub fn get_line_length(
        &self,
        line: i64,
        metrics: &dyn TextMetrics,
        width: f64,
    ) -> Result<usize, TextFieldError> {
        let lines = self.layout(metrics, width);
        if line < 0 || line as usize >= lines.len() {
            return Err(TextFieldError::index_out_of_bounds());
        }
        let line = &lines[line as usize];
        Ok(line.end - line.start)
    }

    /// `getCharIndexAtPoint(x, y)`: char index at the point, or -1
    /// when the point is outside the text.
    pub fn get_char_index_at_point(
        &self,
        x: f64,
        y: f64,
        metrics: &dyn TextMetrics,
        width: f64,
    ) -> i64 {
        let lines = self.layout(metrics, width);
        let Some((_line_index, line)) = line_at_y(&lines, y) else {
            return -1;
        };
        if x < 0.0 {
            return -1;
        }
        if x == 0.0 {
            return line.start as i64;
        }
        let mut cursor = 0.0;
        for (offset, ch) in self.char_slice(line.start, line.end).into_iter().enumerate() {
            let run_format = self
                .format_at(line.start + offset)
                .unwrap_or_else(|| self.default_text_format.clone());
            let w = metrics.char_width(ch, &run_format);
            let a = cursor;
            let b = cursor + w;
            if a < x && x <= b {
                return (line.start + offset) as i64;
            }
            cursor = b;
        }
        -1
    }

    /// `getLineIndexAtPoint(x, y)`: layout line at the point, or -1
    /// when outside the text.
    pub fn get_line_index_at_point(
        &self,
        x: f64,
        y: f64,
        metrics: &dyn TextMetrics,
        width: f64,
    ) -> i64 {
        if x < 0.0 {
            return -1;
        }
        let lines = self.layout(metrics, width);
        match line_at_y(&lines, y) {
            Some((index, _)) => index as i64,
            None => -1,
        }
    }

    /// `getLineIndexOfChar(charIndex)`: layout line containing the
    /// char, or -1.
    pub fn get_line_index_of_char(
        &self,
        char_index: i64,
        metrics: &dyn TextMetrics,
        width: f64,
    ) -> i64 {
        if char_index < 0 || char_index as usize >= self.length() {
            return -1;
        }
        let lines = self.layout(metrics, width);
        let index = char_index as usize;
        for (i, line) in lines.iter().enumerate() {
            if line.start <= index && index < line.end {
                return i as i64;
            }
            // A trailing '\r' belongs to the line it terminates.
            if line.end < self.length()
                && self.char_at(line.end) == Some('\r')
                && index == line.end
            {
                return i as i64;
            }
        }
        -1
    }

    /// `getFirstCharInParagraph(charIndex)`: start char index of the
    /// `\r`-delimited paragraph containing the char; -1 when invalid.
    pub fn get_first_char_in_paragraph(&self, char_index: i64) -> i64 {
        let len = self.length() as i64;
        if char_index < 0 || char_index > len {
            return -1;
        }
        let chars: Vec<char> = self.text.chars().collect();
        let mut index = char_index as usize;
        while index > 0 && !is_newline(chars[index - 1]) {
            index -= 1;
        }
        index as i64
    }

    /// `getParagraphLength(charIndex)`: length of the paragraph
    /// containing the char, including its trailing `\r`; -1 when
    /// invalid. At `charIndex == length` Flash simulates a character
    /// and returns the last paragraph's length plus one.
    pub fn get_paragraph_length(&self, char_index: i64) -> i64 {
        let len = self.length() as i64;
        if char_index < 0 || char_index > len {
            return -1;
        }
        let start = self.get_first_char_in_paragraph(char_index);
        if start < 0 {
            return -1;
        }
        let start = start as usize;
        let chars: Vec<char> = self.text.chars().collect();
        if char_index as usize == chars.len() {
            return (1 + chars.len() - start) as i64;
        }
        let mut index = char_index as usize;
        while index < chars.len() && !is_newline(chars[index]) {
            index += 1;
        }
        if index < chars.len() && is_newline(chars[index]) {
            index += 1;
        }
        (index - start) as i64
    }

    // -- char helpers ------------------------------------------------------------------

    pub fn char_at(&self, index: usize) -> Option<char> {
        self.text.chars().nth(index)
    }

    fn char_slice(&self, start: usize, end: usize) -> Vec<char> {
        self.text.chars().skip(start).take(end - start).collect()
    }
}

fn is_newline(c: char) -> bool {
    c == '\r' || c == '\n'
}

fn normalize_newlines(value: &str) -> String {
    let mut out = String::with_capacity(value.len());
    let mut chars = value.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' => {
                if chars.peek() == Some(&'\n') {
                    chars.next();
                }
                out.push('\r');
            }
            '\n' => out.push('\r'),
            c => out.push(c),
        }
    }
    out
}

fn slice_chars(text: &str, start: usize, end: usize) -> String {
    text.chars().skip(start).take(end.saturating_sub(start)).collect()
}

fn shift_index(index: usize, delta: i64) -> usize {
    (index as i64 + delta).max(0) as usize
}

/// Merge adjacent text runs with equal formats.
fn merge_runs(runs: Vec<TextRun>) -> Vec<TextRun> {
    let mut out: Vec<TextRun> = Vec::new();
    for run in runs {
        if let Some(last) = out.last_mut() {
            if !run.is_image() && !last.is_image() && last.end == run.start && last.format == run.format {
                last.end = run.end;
                continue;
            }
        }
        out.push(run);
    }
    out
}

fn line_at_y(lines: &[LineLayout], y: f64) -> Option<(usize, &LineLayout)> {
    if y < 0.0 {
        return None;
    }
    let mut cursor = 0.0;
    for (index, line) in lines.iter().enumerate() {
        let next = cursor + line.height;
        if y < next {
            return Some((index, line));
        }
        cursor = next;
    }
    None
}

// ---------------------------------------------------------------------------
// HTML parsing into text runs
// ---------------------------------------------------------------------------

/// Intermediate parse piece: a char with its resolved format, a
/// line/paragraph break, or an inline image.
enum Piece {
    Ch(char, TextFormat),
    Break(TextFormat),
    Image(String, TextFormat),
}

/// Parse an HTML string into `(text, runs)`. Newlines in the markup
/// and `<br>`/`<p>` become `\r` breaks; entities are decoded;
/// whitespace is condensed and empty paragraphs dropped when
/// `condense_white` is set.
fn parse_html(html: &str, default: &TextFormat, condense_white: bool) -> (String, Vec<TextRun>) {
    let pieces = tokenize_html(html, default);
    materialize(pieces, default, condense_white)
}

fn tokenize_html(html: &str, default: &TextFormat) -> Vec<Piece> {
    let mut pieces: Vec<Piece> = Vec::new();
    let mut current = default.clone();
    let mut stack: Vec<TextFormat> = Vec::new();
    let bytes = html.as_bytes();
    let mut pos = 0;
    while pos < bytes.len() {
        if bytes[pos] == b'<' {
            // Find the tag end, respecting quoted attribute values.
            let mut end = pos + 1;
            let mut quote: Option<u8> = None;
            while end < bytes.len() {
                let b = bytes[end];
                if let Some(q) = quote {
                    if b == q {
                        quote = None;
                    }
                } else if b == b'"' || b == b'\'' {
                    quote = Some(b);
                } else if b == b'>' {
                    break;
                }
                end += 1;
            }
            if end >= bytes.len() {
                // Unterminated tag: the rest is text.
                push_text_chunk(&mut pieces, &html[pos..], &current);
                break;
            }
            let tag = html[pos + 1..end].to_string();
            pos = end + 1;
            handle_tag(&tag, &mut pieces, &mut current, &mut stack, default);
        } else {
            let start = pos;
            while pos < bytes.len() && bytes[pos] != b'<' {
                pos += 1;
            }
            push_text_chunk(&mut pieces, &html[start..pos], &current);
        }
    }
    pieces
}

fn push_text_chunk(pieces: &mut Vec<Piece>, chunk: &str, current: &TextFormat) {
    for c in decode_entities(chunk).chars() {
        if is_newline(c) {
            pieces.push(Piece::Break(current.clone()));
        } else {
            pieces.push(Piece::Ch(c, current.clone()));
        }
    }
}

/// Split a tag into (lowercased name, attributes). Handles both
/// `<b>` and `</b>` forms.
fn split_tag(tag: &str) -> (String, Vec<(String, String)>) {
    let tag = tag.trim();
    let (name, rest) = match tag.find(|c: char| c.is_whitespace()) {
        Some(index) => (&tag[..index], &tag[index..]),
        None => (tag, ""),
    };
    let name = name.trim_start_matches('/').to_ascii_lowercase();
    let mut attrs = Vec::new();
    let mut rest = rest.trim();
    while !rest.is_empty() {
        let eq = match rest.find('=') {
            Some(index) => index,
            None => break,
        };
        let key = rest[..eq].trim().to_ascii_lowercase();
        let after = rest[eq + 1..].trim_start();
        let (value, consumed) = if let Some(quote) = after.chars().next().filter(|c| *c == '"' || *c == '\'') {
            match after[1..].find(quote) {
                Some(end) => (after[1..1 + end].to_string(), 2 + end),
                None => (after[1..].to_string(), after.len()),
            }
        } else {
            match after.find(char::is_whitespace) {
                Some(end) => (after[..end].to_string(), end),
                None => (after.to_string(), after.len()),
            }
        };
        attrs.push((key, value));
        rest = after[consumed..].trim_start();
    }
    (name, attrs)
}

fn handle_tag(
    tag: &str,
    pieces: &mut Vec<Piece>,
    current: &mut TextFormat,
    stack: &mut Vec<TextFormat>,
    default: &TextFormat,
) {
    let tag = tag.trim();
    if tag.is_empty() {
        return;
    }
    let closing = tag.starts_with('/');
    let (name, attrs) = split_tag(tag);
    let pop = |current: &mut TextFormat, stack: &mut Vec<TextFormat>| {
        if let Some(saved) = stack.pop() {
            *current = saved;
        } else {
            *current = default.clone();
        }
    };
    match (closing, name.as_str()) {
        (false, "b") => {
            stack.push(current.clone());
            current.bold = Some(true);
        }
        (true, "b") => pop(current, stack),
        (false, "i") => {
            stack.push(current.clone());
            current.italic = Some(true);
        }
        (true, "i") => pop(current, stack),
        (false, "u") => {
            stack.push(current.clone());
            current.underline = Some(true);
        }
        (true, "u") => pop(current, stack),
        (false, "font") => {
            stack.push(current.clone());
            apply_font_attrs(current, &attrs);
        }
        (true, "font") => pop(current, stack),
        (false, "a") => {
            stack.push(current.clone());
            for (key, value) in &attrs {
                match key.as_str() {
                    "href" => current.url = Some(value.clone()),
                    "target" => current.target = Some(value.clone()),
                    _ => {}
                }
            }
        }
        (true, "a") => pop(current, stack),
        (false, "p") => {
            // A <p> starts a new paragraph: insert a break when the
            // previous content does not already end with one.
            let needs_break = match pieces.last() {
                Some(Piece::Ch(_, _)) => true,
                Some(Piece::Image(_, _)) => true,
                _ => false,
            };
            if needs_break {
                pieces.push(Piece::Break(current.clone()));
            }
            stack.push(current.clone());
            apply_paragraph_attrs(current, &attrs);
        }
        (true, "p") => pop(current, stack),
        (false, "br") => pieces.push(Piece::Break(current.clone())),
        (false, "img") => {
            let src = attrs
                .iter()
                .find(|(key, _)| key == "src")
                .map(|(_, value)| value.clone())
                .unwrap_or_default();
            pieces.push(Piece::Image(src, current.clone()));
        }
        (false, "textformat") => {
            stack.push(current.clone());
            apply_textformat_attrs(current, &attrs);
        }
        (true, "textformat") => pop(current, stack),
        (false, "span") => stack.push(current.clone()),
        (true, "span") => pop(current, stack),
        _ => {}
    }
}

fn attr<'a>(attrs: &'a [(String, String)], key: &str) -> Option<&'a str> {
    attrs
        .iter()
        .find(|(k, _)| k == key)
        .map(|(_, v)| v.as_str())
}

fn parse_f64(value: &str) -> Option<f64> {
    value.trim().parse().ok()
}

fn parse_color(value: &str) -> Option<u32> {
    let value = value.trim();
    let hex = value.strip_prefix('#').or_else(|| value.strip_prefix("0x"))?;
    u32::from_str_radix(hex, 16).ok().map(|v| v & 0xFFFFFF)
}

fn parse_bool(value: &str) -> Option<bool> {
    match value.trim() {
        "1" | "true" | "TRUE" => Some(true),
        "0" | "false" | "FALSE" => Some(false),
        _ => None,
    }
}

fn apply_font_attrs(format: &mut TextFormat, attrs: &[(String, String)]) {
    for (key, value) in attrs {
        match key.as_str() {
            "face" => format.font = Some(value.clone()),
            "size" => {
                if let Some(size) = parse_f64(value) {
                    format.size = Some(size);
                }
            }
            "color" => {
                if let Some(color) = parse_color(value) {
                    format.color = Some(color);
                }
            }
            "letterspacing" => {
                if let Some(spacing) = parse_f64(value) {
                    format.letter_spacing = Some(spacing);
                }
            }
            "kerning" => {
                if let Some(kerning) = parse_bool(value) {
                    format.kerning = Some(kerning);
                }
            }
            _ => {}
        }
    }
}

fn apply_textformat_attrs(format: &mut TextFormat, attrs: &[(String, String)]) {
    for (key, value) in attrs {
        match key.as_str() {
            "leading" => {
                if let Some(v) = parse_f64(value) {
                    format.leading = Some(v);
                }
            }
            "leftmargin" => {
                if let Some(v) = parse_f64(value) {
                    format.left_margin = Some(v);
                }
            }
            "rightmargin" => {
                if let Some(v) = parse_f64(value) {
                    format.right_margin = Some(v);
                }
            }
            "indent" => {
                if let Some(v) = parse_f64(value) {
                    format.indent = Some(v);
                }
            }
            "blockindent" => {
                if let Some(v) = parse_f64(value) {
                    format.block_indent = Some(v);
                }
            }
            "kerning" => {
                if let Some(v) = parse_bool(value) {
                    format.kerning = Some(v);
                }
            }
            "letterspacing" => {
                if let Some(v) = parse_f64(value) {
                    format.letter_spacing = Some(v);
                }
            }
            "bullet" => {
                if let Some(v) = parse_bool(value) {
                    format.bullet = Some(v);
                }
            }
            _ => {}
        }
    }
}

fn apply_paragraph_attrs(format: &mut TextFormat, attrs: &[(String, String)]) {
    if let Some(align) = attr(attrs, "align").and_then(TextFormatAlign::from_str) {
        format.align = Some(align);
    }
    apply_textformat_attrs(format, attrs);
}

/// Lenient entity decoding: known entities and numeric references
/// are decoded; unknown or malformed references pass through
/// literally.
fn decode_entities(raw: &str) -> String {
    if !raw.contains('&') {
        return raw.to_string();
    }
    let mut out = String::with_capacity(raw.len());
    let mut rest = raw;
    while let Some(amp) = rest.find('&') {
        out.push_str(&rest[..amp]);
        let after = &rest[amp + 1..];
        match decode_one_entity(after) {
            Some((decoded, consumed)) => {
                out.push_str(&decoded);
                rest = &after[consumed..];
            }
            None => {
                out.push('&');
                rest = after;
            }
        }
    }
    out.push_str(rest);
    out
}

fn decode_one_entity(after: &str) -> Option<(String, usize)> {
    let semi = after.find(';')?;
    let entity = &after[..semi];
    let consumed = semi + 1;
    let decoded = match entity {
        "amp" => "&".to_string(),
        "lt" => "<".to_string(),
        "gt" => ">".to_string(),
        "quot" => "\"".to_string(),
        "apos" => "'".to_string(),
        "nbsp" => "\u{A0}".to_string(),
        _ if entity.starts_with("#x") || entity.starts_with("#X") => {
            let code = u32::from_str_radix(&entity[2..], 16).ok()?;
            char::from_u32(code)?.to_string()
        }
        _ if entity.starts_with('#') => {
            let code: u32 = entity[1..].parse().ok()?;
            char::from_u32(code)?.to_string()
        }
        _ => return None,
    };
    Some((decoded, consumed))
}

/// Materialize parse pieces into `(text, runs)`, applying whitespace
/// condensing when requested.
fn materialize(
    pieces: Vec<Piece>,
    default: &TextFormat,
    condense_white: bool,
) -> (String, Vec<TextRun>) {
    // Group pieces into paragraphs; each paragraph records the
    // format of the break that ends it.
    let mut paragraphs: Vec<(Vec<(char, TextFormat)>, TextFormat)> = Vec::new();
    let mut images: Vec<(usize, usize, String, TextFormat)> = Vec::new();
    let mut current: Vec<(char, TextFormat)> = Vec::new();
    for piece in pieces {
        match piece {
            Piece::Ch(c, fmt) => current.push((c, fmt)),
            Piece::Break(fmt) => {
                paragraphs.push((std::mem::take(&mut current), fmt));
            }
            Piece::Image(src, fmt) => {
                images.push((paragraphs.len(), current.len(), src, fmt));
            }
        }
    }
    paragraphs.push((current, default.clone()));

    let mut text = String::new();
    let mut runs: Vec<TextRun> = Vec::new();
    let mut first = true;
    let mut last_break_fmt = default.clone();
    for (paragraph_index, (chars, break_fmt)) in paragraphs.into_iter().enumerate() {
        let mut chars = chars;
        if condense_white {
            // Collapse whitespace runs to a single space and trim
            // paragraph edges; drop empty paragraphs entirely.
            let mut condensed: Vec<(char, TextFormat)> = Vec::new();
            let mut pending_space = false;
            for (c, fmt) in chars {
                if c == ' ' || c == '\t' {
                    if !pending_space && !condensed.is_empty() {
                        condensed.push((' ', fmt));
                        pending_space = true;
                    }
                } else {
                    condensed.push((c, fmt));
                    pending_space = false;
                }
            }
            while matches!(condensed.last(), Some((' ', _))) {
                condensed.pop();
            }
            if condensed.is_empty() {
                continue;
            }
            chars = condensed;
        }
        if !first {
            let at = text.chars().count();
            text.push('\r');
            runs.push(TextRun::text_run(at, at + 1, last_break_fmt.clone()));
        }
        first = false;
        let start = text.chars().count();
        let mut run_start = start;
        let mut run_fmt: Option<TextFormat> = None;
        let mut offset = 0;
        for (c, fmt) in &chars {
            if let Some(current_fmt) = &run_fmt {
                if current_fmt != fmt {
                    runs.push(TextRun::text_run(run_start, start + offset, current_fmt.clone()));
                    run_start = start + offset;
                }
            }
            run_fmt = Some(fmt.clone());
            text.push(*c);
            offset += 1;
        }
        if let Some(fmt) = run_fmt {
            runs.push(TextRun::text_run(run_start, start + offset, fmt));
        }
        // Images belonging to this paragraph.
        for (pi, char_offset, src, fmt) in &images {
            if *pi == paragraph_index {
                let at = start + (*char_offset).min(chars.len());
                runs.push(TextRun {
                    start: at,
                    end: at,
                    format: fmt.clone(),
                    image: Some(src.clone()),
                });
            }
        }
        last_break_fmt = break_fmt;
    }
    (text, runs)
}

// ---------------------------------------------------------------------------
// Line wrapping and measurement
// ---------------------------------------------------------------------------

