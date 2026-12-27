//! Standalone HTML subset parser and layout model for AVM2 TextField.htmlText.
//!
//! Pure Rust (`std` only). The parser accepts the Flash-oriented HTML subset
//! used by TextField: basic character formatting, font/link/paragraph/span
//! attributes, line/paragraph breaks, images, and common entities. Unknown
//! tags are ignored while their text content is retained. The data types are
//! owned and cloneable so they can be serialized by a host without borrowing
//! the input string.

/// RGBA color with 8-bit channels.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Color {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl Color {
    pub const BLACK: Color = Color::new(0, 0, 0, 255);
    pub const WHITE: Color = Color::new(255, 255, 255, 255);
    pub const TRANSPARENT: Color = Color::new(0, 0, 0, 0);

    pub const fn new(r: u8, g: u8, b: u8, a: u8) -> Self {
        Color { r, g, b, a }
    }

    /// Parse `#RGB` or `#RRGGBB`. Basic CSS color names are accepted as a
    /// convenience; invalid input returns `None` so callers can choose a
    /// Flash-compatible fallback.
    pub fn parse_css(input: &str) -> Option<Color> {
        parse_color(input)
    }

    pub fn to_hex(self) -> String {
        color_to_hex(self)
    }
}

impl Default for Color {
    fn default() -> Self {
        Color::BLACK
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ParagraphAlign {
    #[default]
    Left,
    Center,
    Right,
    Justify,
}

impl ParagraphAlign {
    pub fn parse(input: &str) -> Self {
        match input.trim().to_ascii_lowercase().as_str() {
            "center" => ParagraphAlign::Center,
            "right" => ParagraphAlign::Right,
            "justify" => ParagraphAlign::Justify,
            _ => ParagraphAlign::Left,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            ParagraphAlign::Left => "left",
            ParagraphAlign::Center => "center",
            ParagraphAlign::Right => "right",
            ParagraphAlign::Justify => "justify",
        }
    }
}

/// A styled run of text. All strings are owned and all formatting is explicit.
#[derive(Clone, Debug, PartialEq)]
pub struct HtmlSpan {
    pub text: String,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub color: Color,
    /// Font size in pixels (Flash's HTML size attribute is interpreted by the
    /// host as points/pixels according to its text format).
    pub font_size: f64,
    pub font_face: String,
    pub href: Option<String>,
    pub target: Option<String>,
    pub align: ParagraphAlign,
    pub class_name: Option<String>,
}

impl HtmlSpan {
    pub fn new(text: impl Into<String>) -> Self {
        HtmlSpan {
            text: text.into(),
            bold: false,
            italic: false,
            underline: false,
            color: Color::BLACK,
            font_size: 12.0,
            font_face: "Times New Roman".to_string(),
            href: None,
            target: None,
            align: ParagraphAlign::Left,
            class_name: None,
        }
    }

    fn same_style(&self, other: &HtmlSpan) -> bool {
        self.bold == other.bold
            && self.italic == other.italic
            && self.underline == other.underline
            && self.color == other.color
            && self.font_size == other.font_size
            && self.font_face == other.font_face
            && self.href == other.href
            && self.target == other.target
            && self.align == other.align
            && self.class_name == other.class_name
    }
}

/// An inline image. Width and height are normalized to finite nonnegative
/// values during parsing.
#[derive(Clone, Debug, PartialEq)]
pub struct HtmlImage {
    pub src: String,
    pub width: f64,
    pub height: f64,
    pub alt: Option<String>,
}

impl HtmlImage {
    pub fn new(src: impl Into<String>, width: f64, height: f64) -> Self {
        HtmlImage {
            src: src.into(),
            width: normalize_dimension(width),
            height: normalize_dimension(height),
            alt: None,
        }
    }
}

fn normalize_dimension(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

/// Parser/layout item. LineBreak and ParagraphBreak are layout instructions;
/// wrapped lines contain only Text and Image items.
#[derive(Clone, Debug, PartialEq)]
pub enum HtmlItem {
    Text(HtmlSpan),
    Image(HtmlImage),
    LineBreak,
    ParagraphBreak,
}

/// Owned HTML text model. `spans()` and `images()` provide filtered views of
/// the same item sequence, so there is no duplicated source of truth.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HtmlTextModel {
    pub items: Vec<HtmlItem>,
}

impl HtmlTextModel {
    pub fn new(items: Vec<HtmlItem>) -> Self {
        HtmlTextModel { items }
    }

    pub fn spans(&self) -> Vec<&HtmlSpan> {
        self.items
            .iter()
            .filter_map(|item| match item {
                HtmlItem::Text(span) => Some(span),
                _ => None,
            })
            .collect()
    }

    pub fn images(&self) -> Vec<&HtmlImage> {
        self.items
            .iter()
            .filter_map(|item| match item {
                HtmlItem::Image(image) => Some(image),
                _ => None,
            })
            .collect()
    }

    pub fn to_plain_text(&self) -> String {
        to_plain_text(self)
    }

    pub fn wrap_lines(
        &self,
        width: f64,
        metrics: &dyn HtmlTextMetrics,
    ) -> Vec<HtmlLine> {
        wrap_lines(self, width, metrics)
    }

    pub fn wrap_lines_simple(&self, width: f64) -> Vec<HtmlLine> {
        wrap_lines_simple(self, width)
    }

    /// Estimated total height of the wrapped lines in pixels.
    pub fn total_height(&self, width: f64, metrics: &dyn HtmlTextMetrics) -> f64 {
        total_height(&self.wrap_lines(width, metrics))
    }

    pub fn total_height_simple(&self, width: f64) -> f64 {
        total_height(&self.wrap_lines_simple(width))
    }
}

/// One wrapped visual line. `forced_break` records that an explicit `<br>`,
/// paragraph boundary, or source newline ended this line.
#[derive(Clone, Debug, PartialEq)]
pub struct HtmlLine {
    pub items: Vec<HtmlItem>,
    pub width: f64,
    pub height: f64,
    pub align: ParagraphAlign,
    pub forced_break: bool,
}

impl HtmlLine {
    pub fn text(&self) -> String {
        let mut output = String::new();
        for item in &self.items {
            match item {
                HtmlItem::Text(span) => output.push_str(&span.text),
                HtmlItem::Image(image) => {
                    if let Some(alt) = &image.alt {
                        output.push_str(alt);
                    }
                }
                HtmlItem::LineBreak | HtmlItem::ParagraphBreak => output.push('\n'),
            }
        }
        output
    }

    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }
}

/// Host text measurement interface. Implementations can use a real font
/// renderer; `SimpleMetrics` supplies deterministic Unicode-wide fallback
/// measurements for tests and non-rendering hosts.
pub trait HtmlTextMetrics {
    fn text_width(&self, text: &str, span: &HtmlSpan) -> f64;
    fn line_height(&self, span: Option<&HtmlSpan>) -> f64;

    fn image_size(&self, image: &HtmlImage) -> (f64, f64) {
        (image.width, image.height)
    }
}

/// Deterministic em-based metrics. ASCII/default glyphs use `ascii_em`, CJK
/// and full-width glyphs use `cjk_em`, and line height uses `line_height_em`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SimpleMetrics {
    pub ascii_em: f64,
    pub cjk_em: f64,
    pub line_height_em: f64,
}

impl Default for SimpleMetrics {
    fn default() -> Self {
        SimpleMetrics {
            ascii_em: 0.6,
            cjk_em: 1.0,
            line_height_em: 1.2,
        }
    }
}

impl HtmlTextMetrics for SimpleMetrics {
    fn text_width(&self, text: &str, span: &HtmlSpan) -> f64 {
        let size = if span.font_size.is_finite() && span.font_size > 0.0 {
            span.font_size
        } else {
            12.0
        };
        text.chars()
            .map(|ch| {
                if ch.is_control() {
                    0.0
                } else if is_cjk(ch) {
                    size * self.cjk_em
                } else {
                    size * self.ascii_em
                }
            })
            .sum()
    }

    fn line_height(&self, span: Option<&HtmlSpan>) -> f64 {
        let size = span
            .map(|span| span.font_size)
            .filter(|size| size.is_finite() && *size > 0.0)
            .unwrap_or(12.0);
        (size * self.line_height_em).max(0.0)
    }
}

/// Unicode ranges commonly rendered as wide CJK/full-width glyphs.
pub fn is_cjk(ch: char) -> bool {
    matches!(ch as u32,
        0x1100..=0x115F
        | 0x2E80..=0xA4CF
        | 0xAC00..=0xD7A3
        | 0xF900..=0xFAFF
        | 0xFE10..=0xFE19
        | 0xFE30..=0xFE6F
        | 0xFF00..=0xFF60
        | 0xFFE0..=0xFFE6
        | 0x20000..=0x3FFFF
    )
}

/// Parse `#RGB`, `#RRGGBB`, or a small set of basic CSS color names. Invalid
/// values return `None`; use `parse_color_or` for a fallback.
pub fn parse_color(input: &str) -> Option<Color> {
    let input = input.trim();
    let named = match input.to_ascii_lowercase().as_str() {
        "black" => Some(Color::BLACK),
        "white" => Some(Color::WHITE),
        "red" => Some(Color::new(255, 0, 0, 255)),
        "green" => Some(Color::new(0, 128, 0, 255)),
        "blue" => Some(Color::new(0, 0, 255, 255)),
        "yellow" => Some(Color::new(255, 255, 0, 255)),
        "gray" | "grey" => Some(Color::new(128, 128, 128, 255)),
        "transparent" => Some(Color::TRANSPARENT),
        _ => None,
    };
    if named.is_some() {
        return named;
    }
    let hex = input.strip_prefix('#')?;
    if !hex.is_ascii() {
        return None;
    }
    match hex.len() {
        3 => {
            let mut chars = hex.chars();
            let r = chars.next()?.to_digit(16)? as u8;
            let g = chars.next()?.to_digit(16)? as u8;
            let b = chars.next()?.to_digit(16)? as u8;
            Some(Color::new(r * 17, g * 17, b * 17, 255))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(Color::new(r, g, b, 255))
        }
        _ => None,
    }
}

pub fn parse_color_or(input: &str, fallback: Color) -> Color {
    parse_color(input).unwrap_or(fallback)
}

pub fn color_to_hex(color: Color) -> String {
    if color.a == 255 {
        format!("#{:02X}{:02X}{:02X}", color.r, color.g, color.b)
    } else {
        format!("#{:02X}{:02X}{:02X}{:02X}", color.r, color.g, color.b, color.a)
    }
}

use std::collections::HashMap;

#[derive(Clone)]
struct StyleState {
    bold: bool,
    italic: bool,
    underline: bool,
    color: Color,
    font_size: f64,
    font_face: String,
    href: Option<String>,
    target: Option<String>,
    class_name: Option<String>,
}

impl Default for StyleState {
    fn default() -> Self {
        StyleState {
            bold: false,
            italic: false,
            underline: false,
            color: Color::BLACK,
            font_size: 12.0,
            font_face: "Times New Roman".to_string(),
            href: None,
            target: None,
            class_name: None,
        }
    }
}

struct OpenElement {
    name: String,
    previous: StyleState,
}

struct ParsedTag {
    name: String,
    closing: bool,
    self_closing: bool,
    attributes: HashMap<String, String>,
}

/// Parse the supported HTML subset into an owned item model. Malformed and
/// unclosed tags are tolerated; unknown tags are ignored without discarding
/// their text children.
pub fn parse_html(input: &str) -> HtmlTextModel {
    let mut parser = HtmlParser::default();
    parser.parse(input);
    parser.model
}

#[derive(Default)]
struct HtmlParser {
    model: HtmlTextModel,
    state: StyleState,
    stack: Vec<OpenElement>,
    paragraph_align: ParagraphAlign,
}

impl HtmlParser {
    fn parse(&mut self, input: &str) {
        let mut index = 0;
        while index < input.len() {
            let rest = &input[index..];
            if rest.starts_with("<!--") {
                if let Some(end) = rest.find("-->") {
                    index += end + 3;
                } else {
                    break;
                }
                continue;
            }
            if rest.starts_with("<!") || rest.starts_with("<?") {
                if let Some(end) = rest.find('>') {
                    index += end + 1;
                    continue;
                }
                break;
            }
            if rest.starts_with('<') {
                if let Some(end) = find_tag_end(rest) {
                    if let Some(tag) = parse_tag(&rest[1..end]) {
                        self.handle_tag(tag);
                        index += end + 1;
                        continue;
                    }
                }
                // A literal or unterminated '<' is text, not a reason to
                // discard the remainder of the input.
                self.push_text("<");
                index += 1;
                continue;
            }
            let next = rest.find('<').unwrap_or(rest.len());
            self.push_text(&rest[..next]);
            index += next;
        }
        // A closing </p> should not create a spurious trailing blank line.
        while matches!(self.model.items.last(), Some(HtmlItem::ParagraphBreak)) {
            self.model.items.pop();
        }
    }

    fn push_text(&mut self, text: &str) {
        let decoded = decode_entities(text);
        if decoded.is_empty() {
            return;
        }
        let span = HtmlSpan {
            text: decoded.clone(),
            bold: self.state.bold,
            italic: self.state.italic,
            underline: self.state.underline,
            color: self.state.color,
            font_size: self.state.font_size,
            font_face: self.state.font_face.clone(),
            href: self.state.href.clone(),
            target: self.state.target.clone(),
            align: self.paragraph_align,
            class_name: self.state.class_name.clone(),
        };
        if let Some(HtmlItem::Text(previous)) = self.model.items.last_mut() {
            if previous.same_style(&span) {
                previous.text.push_str(&decoded);
                return;
            }
        }
        self.model.items.push(HtmlItem::Text(span));
    }

    fn push_break(&mut self, paragraph: bool) {
        let item = if paragraph {
            HtmlItem::ParagraphBreak
        } else {
            HtmlItem::LineBreak
        };
        if !matches!(self.model.items.last(), Some(HtmlItem::ParagraphBreak)) || !paragraph {
            self.model.items.push(item);
        }
    }

    fn handle_tag(&mut self, tag: ParsedTag) {
        if tag.closing {
            match tag.name.as_str() {
                "p" => {
                    self.push_break(true);
                    self.paragraph_align = ParagraphAlign::Left;
                }
                "b" | "i" | "u" | "font" | "a" | "span" => self.close_element(&tag.name),
                _ => {}
            }
            return;
        }
        match tag.name.as_str() {
            "br" => self.push_break(false),
            "img" => self.handle_image(&tag.attributes),
            "p" => self.start_paragraph(&tag.attributes),
            "b" | "i" | "u" | "font" | "a" | "span" => self.open_formatting(tag),
            _ => {}
        }
    }

    fn open_formatting(&mut self, tag: ParsedTag) {
        let previous = self.state.clone();
        match tag.name.as_str() {
            "b" => self.state.bold = true,
            "i" => self.state.italic = true,
            "u" => self.state.underline = true,
            "font" => {
                if let Some(face) = tag.attributes.get("face") {
                    if !face.is_empty() {
                        self.state.font_face = face.clone();
                    }
                }
                if let Some(size) = tag.attributes.get("size") {
                    if let Some(size) = parse_font_size(size, self.state.font_size) {
                        self.state.font_size = size;
                    }
                }
                if let Some(color) = tag.attributes.get("color") {
                    self.state.color = parse_color_or(color, self.state.color);
                }
            }
            "a" => {
                if let Some(href) = tag.attributes.get("href") {
                    self.state.href = Some(href.clone());
                }
                if let Some(target) = tag.attributes.get("target") {
                    self.state.target = Some(target.clone());
                }
            }
            "span" => {
                if let Some(class_name) = tag.attributes.get("class") {
                    self.state.class_name = Some(class_name.clone());
                }
            }
            _ => {}
        }
        if tag.self_closing {
            self.state = previous;
        } else {
            self.stack.push(OpenElement {
                name: tag.name,
                previous,
            });
        }
    }

    fn close_element(&mut self, name: &str) {
        if let Some(position) = self
            .stack
            .iter()
            .rposition(|element| element.name == name)
        {
            let previous = self.stack[position].previous.clone();
            self.stack.truncate(position);
            self.state = previous;
        }
    }

    fn start_paragraph(&mut self, attributes: &HashMap<String, String>) {
        if !self.model.items.is_empty()
            && !matches!(self.model.items.last(), Some(HtmlItem::ParagraphBreak))
        {
            self.push_break(true);
        }
        self.paragraph_align = attributes
            .get("align")
            .map(|align| ParagraphAlign::parse(align))
            .unwrap_or(ParagraphAlign::Left);
    }

    fn handle_image(&mut self, attributes: &HashMap<String, String>) {
        let src = attributes.get("src").cloned().unwrap_or_default();
        let width = attributes
            .get("width")
            .and_then(|value| parse_leading_f64(value))
            .unwrap_or(0.0);
        let height = attributes
            .get("height")
            .and_then(|value| parse_leading_f64(value))
            .unwrap_or(0.0);
        let mut image = HtmlImage::new(src, width, height);
        image.alt = attributes.get("alt").cloned();
        self.model.items.push(HtmlItem::Image(image));
    }
}

fn find_tag_end(input: &str) -> Option<usize> {
    let mut quote: Option<char> = None;
    for (index, ch) in input.char_indices() {
        match (quote, ch) {
            (Some(active), current) if active == current => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(ch),
            (None, '>') => return Some(index),
            _ => {}
        }
    }
    None
}

fn parse_tag(raw: &str) -> Option<ParsedTag> {
    let mut raw = raw.trim();
    if raw.is_empty() {
        return None;
    }
    let closing = raw.starts_with('/');
    if closing {
        raw = raw[1..].trim_start();
    }
    let self_closing = !closing && raw.ends_with('/');
    if self_closing {
        raw = raw[..raw.len() - 1].trim_end();
    }
    let name_end = raw
        .char_indices()
        .find(|(_, ch)| !(ch.is_ascii_alphanumeric() || *ch == '-' || *ch == ':'))
        .map(|(index, _)| index)
        .unwrap_or(raw.len());
    if name_end == 0 {
        return None;
    }
    let name = raw[..name_end].to_ascii_lowercase();
    if !name.chars().next().is_some_and(|ch| ch.is_ascii_alphabetic()) {
        return None;
    }
    let attributes = parse_attributes(&raw[name_end..]);
    Some(ParsedTag {
        name,
        closing,
        self_closing,
        attributes,
    })
}

fn parse_attributes(input: &str) -> HashMap<String, String> {
    let mut attributes = HashMap::new();
    let mut index = 0;
    while index < input.len() {
        skip_whitespace(input, &mut index);
        if index >= input.len() {
            break;
        }
        let name_start = index;
        while index < input.len() {
            let ch = input[index..].chars().next().unwrap();
            if ch.is_whitespace() || ch == '=' {
                break;
            }
            index += ch.len_utf8();
        }
        if name_start == index {
            index += input[index..].chars().next().unwrap().len_utf8();
            continue;
        }
        let name = input[name_start..index].to_ascii_lowercase();
        skip_whitespace(input, &mut index);
        let mut value = String::new();
        if index < input.len() && input[index..].starts_with('=') {
            index += 1;
            skip_whitespace(input, &mut index);
            if index < input.len() {
                let quote = input[index..].chars().next().unwrap();
                if quote == '\'' || quote == '"' {
                    index += quote.len_utf8();
                    let start = index;
                    if let Some(end) = input[start..].find(quote) {
                        value = input[start..start + end].to_string();
                        index = start + end + quote.len_utf8();
                    } else {
                        value = input[start..].to_string();
                        index = input.len();
                    }
                } else {
                    let start = index;
                    while index < input.len() {
                        let ch = input[index..].chars().next().unwrap();
                        if ch.is_whitespace() {
                            break;
                        }
                        index += ch.len_utf8();
                    }
                    value = input[start..index].to_string();
                }
            }
        }
        attributes.insert(name, decode_entities(&value));
    }
    attributes
}

fn skip_whitespace(input: &str, index: &mut usize) {
    while *index < input.len() {
        let ch = input[*index..].chars().next().unwrap();
        if !ch.is_whitespace() {
            break;
        }
        *index += ch.len_utf8();
    }
}

fn parse_font_size(input: &str, current: f64) -> Option<f64> {
    let input = input.trim();
    let value = parse_leading_f64(input)?;
    if !value.is_finite() {
        return None;
    }
    if (input.starts_with('+') || input.starts_with('-')) && value != 0.0 {
        Some((current + value).max(1.0))
    } else if value > 0.0 {
        Some(value)
    } else {
        None
    }
}

fn parse_leading_f64(input: &str) -> Option<f64> {
    let input = input.trim();
    let bytes = input.as_bytes();
    let mut index = 0;
    if index < bytes.len() && (bytes[index] == b'+' || bytes[index] == b'-') {
        index += 1;
    }
    let mut digits = 0;
    while index < bytes.len() && bytes[index].is_ascii_digit() {
        index += 1;
        digits += 1;
    }
    if index < bytes.len() && bytes[index] == b'.' {
        index += 1;
        while index < bytes.len() && bytes[index].is_ascii_digit() {
            index += 1;
            digits += 1;
        }
    }
    if digits == 0 {
        return None;
    }
    input[..index].parse().ok()
}

/// Decode named, decimal, and hexadecimal entities. Unknown entities remain
/// literal; malformed numeric entities become U+FFFD.
pub fn decode_entities(input: &str) -> String {
    let mut output = String::with_capacity(input.len());
    let mut rest = input;
    while let Some(amp) = rest.find('&') {
        output.push_str(&rest[..amp]);
        let after_amp = amp + 1;
        let Some(relative_end) = rest[after_amp..].find(';') else {
            output.push_str(&rest[amp..]);
            return output;
        };
        let end = after_amp + relative_end;
        let entity = &rest[after_amp..end];
        if let Some(named) = named_entity(entity) {
            output.push_str(named);
        } else if entity.starts_with('#') {
            output.push(parse_numeric_entity(entity).unwrap_or('\u{FFFD}'));
        } else {
            output.push_str(&rest[amp..=end]);
        }
        rest = &rest[end + 1..];
    }
    output.push_str(rest);
    output
}

fn named_entity(entity: &str) -> Option<&'static str> {
    match entity {
        "amp" => Some("&"),
        "lt" => Some("<"),
        "gt" => Some(">"),
        "quot" => Some("\""),
        "apos" => Some("'"),
        "nbsp" => Some("\u{A0}"),
        _ => None,
    }
}

fn parse_numeric_entity(entity: &str) -> Option<char> {
    let value = entity.strip_prefix('#')?;
    let (digits, radix) = if let Some(hex) = value
        .strip_prefix('x')
        .or_else(|| value.strip_prefix('X'))
    {
        (hex, 16)
    } else {
        (value, 10)
    };
    if digits.is_empty() {
        return None;
    }
    let value = u32::from_str_radix(digits, radix).ok()?;
    char::from_u32(value)
}

/// Strip tags and decode entities. Images contribute their nonempty `alt`
/// text when present; line and paragraph breaks become `\n`.
pub fn to_plain_text(model: &HtmlTextModel) -> String {
    let mut output = String::new();
    for item in &model.items {
        match item {
            HtmlItem::Text(span) => output.push_str(&span.text),
            HtmlItem::Image(image) => {
                if let Some(alt) = &image.alt {
                    output.push_str(alt);
                }
            }
            HtmlItem::LineBreak | HtmlItem::ParagraphBreak => output.push('\n'),
        }
    }
    output
}

pub fn html_to_plain_text(input: &str) -> String {
    to_plain_text(&parse_html(input))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum ForcedBreak {
    Line,
    Paragraph,
}

struct LayoutUnit {
    item: HtmlItem,
    width: f64,
    height: f64,
    break_before: bool,
    whitespace: bool,
    forced: Option<ForcedBreak>,
    align: ParagraphAlign,
}

/// Wrap a parsed model using host-supplied text metrics. Greedy line breaking
/// prefers whitespace/CJK boundaries and falls back to a hard character break
/// for an overlong word. Leading layout whitespace is trimmed.
pub fn wrap_lines(
    model: &HtmlTextModel,
    width: f64,
    metrics: &dyn HtmlTextMetrics,
) -> Vec<HtmlLine> {
    let units = layout_units(model, metrics);
    let max_width = if width.is_finite() && width > 0.0 {
        width
    } else {
        0.0
    };
    wrap_units(units, max_width, metrics)
}

pub fn wrap_lines_simple(model: &HtmlTextModel, width: f64) -> Vec<HtmlLine> {
    wrap_lines(model, width, &SimpleMetrics::default())
}

/// Sum line heights for a total layout-height estimate.
pub fn total_height(lines: &[HtmlLine]) -> f64 {
    lines.iter().map(|line| line.height).sum()
}

fn layout_units(model: &HtmlTextModel, metrics: &dyn HtmlTextMetrics) -> Vec<LayoutUnit> {
    let mut units = Vec::new();
    let mut current_align = ParagraphAlign::Left;
    let mut previous_image = false;
    for item in &model.items {
        match item {
            HtmlItem::Text(span) => {
                current_align = span.align;
                let chars: Vec<char> = span.text.chars().collect();
                let mut previous_cjk = false;
                let mut previous_space = false;
                let mut index = 0;
                while index < chars.len() {
                    let ch = chars[index];
                    if ch == '\r' || ch == '\n' {
                        if ch == '\r' && chars.get(index + 1) == Some(&'\n') {
                            index += 1;
                        }
                        units.push(LayoutUnit {
                            item: HtmlItem::LineBreak,
                            width: 0.0,
                            height: metric_nonnegative(metrics.line_height(Some(span))),
                            break_before: false,
                            whitespace: false,
                            forced: Some(ForcedBreak::Line),
                            align: span.align,
                        });
                        previous_cjk = false;
                        previous_space = false;
                        previous_image = false;
                        index += 1;
                        continue;
                    }
                    let mut styled = span.clone();
                    styled.text = ch.to_string();
                    let cjk = is_cjk(ch);
                    let whitespace = ch.is_whitespace();
                    let break_before =
                        cjk || whitespace || previous_cjk || previous_space || previous_image;
                    units.push(LayoutUnit {
                        width: metric_nonnegative(metrics.text_width(&styled.text, &styled)),
                        height: metric_nonnegative(metrics.line_height(Some(&styled))),
                        item: HtmlItem::Text(styled),
                        break_before,
                        whitespace,
                        forced: None,
                        align: span.align,
                    });
                    previous_cjk = cjk;
                    previous_space = whitespace;
                    previous_image = false;
                    index += 1;
                }
            }
            HtmlItem::Image(image) => {
                previous_image = true;
                let (width, height) = metrics.image_size(image);
                units.push(LayoutUnit {
                    item: HtmlItem::Image(image.clone()),
                    width: metric_nonnegative(width),
                    height: metric_nonnegative(height),
                    break_before: true,
                    whitespace: false,
                    forced: None,
                    align: current_align,
                });
            }
            HtmlItem::LineBreak => {
                previous_image = false;
                units.push(LayoutUnit {
                item: HtmlItem::LineBreak,
                width: 0.0,
                height: metric_nonnegative(metrics.line_height(None)),
                break_before: false,
                whitespace: false,
                forced: Some(ForcedBreak::Line),
                align: current_align,
            });
            }
            HtmlItem::ParagraphBreak => {
                previous_image = false;
                units.push(LayoutUnit {
                item: HtmlItem::ParagraphBreak,
                width: 0.0,
                height: metric_nonnegative(metrics.line_height(None)),
                break_before: false,
                whitespace: false,
                forced: Some(ForcedBreak::Paragraph),
                align: current_align,
            });
            }
        }
    }
    units
}

fn metric_nonnegative(value: f64) -> f64 {
    if value.is_finite() && value > 0.0 {
        value
    } else {
        0.0
    }
}

fn wrap_units(
    units: Vec<LayoutUnit>,
    max_width: f64,
    metrics: &dyn HtmlTextMetrics,
) -> Vec<HtmlLine> {
    let mut lines = Vec::new();
    let mut current: Vec<LayoutUnit> = Vec::new();
    let mut current_align = ParagraphAlign::Left;
    for unit in units {
        if unit.forced.is_some() {
            finish_line(&mut lines, &mut current, current_align, true, metrics);
            current_align = unit.align;
            continue;
        }
        if unit.whitespace && current.is_empty() {
            continue;
        }
        let pending = unit;
        loop {
            if pending.whitespace && current.is_empty() {
                break;
            }
            if current.is_empty() {
                current_align = pending.align;
                current.push(pending);
                break;
            }
            let current_width = units_width(&current);
            if current_width + pending.width <= max_width + 1.0e-9 {
                current.push(pending);
                break;
            }
            if pending.break_before {
                finish_line(&mut lines, &mut current, current_align, false, metrics);
                current_align = pending.align;
                continue;
            }
            if let Some(split) = find_break_opportunity(&current) {
                let suffix = current.split_off(split);
                finish_line(&mut lines, &mut current, current_align, false, metrics);
                current = suffix;
                current_align = pending.align;
                continue;
            }
            // No soft boundary: hard-break the current overlong word.
            finish_line(&mut lines, &mut current, current_align, false, metrics);
            current_align = pending.align;
        }
    }
    if !current.is_empty() {
        finish_line(&mut lines, &mut current, current_align, false, metrics);
    }
    lines
}

fn find_break_opportunity(units: &[LayoutUnit]) -> Option<usize> {
    units
        .iter()
        .enumerate()
        .rev()
        .find(|(index, unit)| *index > 0 && unit.break_before)
        .map(|(index, _)| index)
}

fn units_width(units: &[LayoutUnit]) -> f64 {
    units.iter().map(|unit| unit.width).sum()
}

fn finish_line(
    lines: &mut Vec<HtmlLine>,
    current: &mut Vec<LayoutUnit>,
    align: ParagraphAlign,
    forced_break: bool,
    metrics: &dyn HtmlTextMetrics,
) {
    if current.is_empty() && !forced_break {
        return;
    }
    let width = units_width(current);
    let height = current
        .iter()
        .map(|unit| unit.height)
        .fold(0.0, f64::max);
    let height = if height > 0.0 {
        height
    } else {
        metric_nonnegative(metrics.line_height(None))
    };
    let items = current.drain(..).map(|unit| unit.item).collect();
    lines.push(HtmlLine {
        items,
        width,
        height,
        align,
        forced_break,
    });
}

#[cfg(test)]
mod tests_parser {
    use super::*;

    fn spans(model: &HtmlTextModel) -> Vec<HtmlSpan> {
        model.spans().into_iter().cloned().collect()
    }

    #[test]
    fn empty_input_has_no_items_or_lines() {
        let model = parse_html("");
        assert!(model.items.is_empty());
        assert_eq!(model.to_plain_text(), "");
        assert!(model.wrap_lines_simple(10.0).is_empty());
    }

    #[test]
    fn plain_text_strips_tags_and_decodes_entities() {
        assert_eq!(
            html_to_plain_text("<b>A &amp; B</b><i>&lt;x&gt;</i>"),
            "A & B<x>"
        );
    }

    #[test]
    fn bold_italic_underline_nesting() {
        let model = parse_html("<b>bold<i>both<u>three</u></i></b>plain");
        let spans = spans(&model);
        assert_eq!(spans.len(), 4);
        assert!(spans[0].bold && !spans[0].italic);
        assert!(spans[1].bold && spans[1].italic);
        assert!(spans[2].bold && spans[2].italic && spans[2].underline);
        assert!(!spans[3].bold && !spans[3].italic && !spans[3].underline);
    }

    #[test]
    fn misnested_tags_are_tolerated() {
        let model = parse_html("<b>one<i>two</b>three</i>four");
        let text = model.to_plain_text();
        assert_eq!(text, "onetwothreefour");
        assert!(model.spans().iter().any(|span| span.bold));
    }

    #[test]
    fn unclosed_formatting_continues_to_end() {
        let model = parse_html("<b>open");
        assert!(model.spans()[0].bold);
        assert_eq!(model.to_plain_text(), "open");
    }

    #[test]
    fn unknown_tags_are_ignored_but_content_remains() {
        let model = parse_html("<unknown x=1>visible</unknown>");
        assert_eq!(model.to_plain_text(), "visible");
        assert_eq!(model.items.len(), 1);
    }

    #[test]
    fn unterminated_tag_is_literal_text() {
        let model = parse_html("before <b after");
        assert_eq!(model.to_plain_text(), "before <b after");
    }

    #[test]
    fn literal_less_than_is_not_a_tag() {
        assert_eq!(html_to_plain_text("1 < 2 > 0"), "1 < 2 > 0");
        assert_eq!(html_to_plain_text("<3>"), "<3>");
    }

    #[test]
    fn comments_and_declarations_are_ignored() {
        let model = parse_html("a<!-- <b>comment</b> --><!DOCTYPE html>b");
        assert_eq!(model.to_plain_text(), "ab");
    }

    #[test]
    fn font_attributes_apply() {
        let model = parse_html("<font face=Arial size=20 color=#ff0000>x</font>");
        let span = &model.spans()[0];
        assert_eq!(span.font_face, "Arial");
        assert_eq!(span.font_size, 20.0);
        assert_eq!(span.color, Color::new(255, 0, 0, 255));
    }

    #[test]
    fn font_invalid_color_uses_previous_color() {
        let model = parse_html("<font color=#12xx34>x</font>");
        assert_eq!(model.spans()[0].color, Color::BLACK);
    }

    #[test]
    fn font_relative_size_is_supported() {
        let model = parse_html("<font size=20>a<font size=+2>b</font>c</font>");
        let spans = spans(&model);
        assert_eq!(spans[0].font_size, 20.0);
        assert_eq!(spans[1].font_size, 22.0);
        assert_eq!(spans[2].font_size, 20.0);
    }

    #[test]
    fn anchor_href_and_target_apply() {
        let model = parse_html("<a href=https://example.test target=_blank>link</a>");
        let span = &model.spans()[0];
        assert_eq!(span.href.as_deref(), Some("https://example.test"));
        assert_eq!(span.target.as_deref(), Some("_blank"));
    }

    #[test]
    fn unclosed_anchor_continues() {
        let model = parse_html("<a href=/next>next");
        assert_eq!(model.spans()[0].href.as_deref(), Some("/next"));
    }

    #[test]
    fn span_class_is_retained() {
        let model = parse_html("<span class=warning>text</span>");
        assert_eq!(model.spans()[0].class_name.as_deref(), Some("warning"));
    }

    #[test]
    fn paragraph_alignment_is_applied_to_spans() {
        let model = parse_html("<p align=center>center</p><p align=right>right</p>");
        let spans = spans(&model);
        assert_eq!(spans[0].align, ParagraphAlign::Center);
        assert_eq!(spans[1].align, ParagraphAlign::Right);
        assert_eq!(model.to_plain_text(), "center\nright");
    }

    #[test]
    fn invalid_paragraph_alignment_falls_back_left() {
        let model = parse_html("<p align=sideways>x</p>");
        assert_eq!(model.spans()[0].align, ParagraphAlign::Left);
    }

    #[test]
    fn paragraph_close_does_not_add_trailing_newline() {
        assert_eq!(html_to_plain_text("<p>one</p>"), "one");
        assert_eq!(html_to_plain_text("<p>one</p><p>two</p>"), "one\ntwo");
    }

    #[test]
    fn br_and_repeated_br_become_newlines() {
        assert_eq!(html_to_plain_text("a<br>b<br><br>c"), "a\nb\n\nc");
    }

    #[test]
    fn image_attributes_and_alt_text() {
        let model = parse_html("<img src=pic.png width=32 height=16 alt=diagram>");
        let images = model.images();
        assert_eq!(images.len(), 1);
        assert_eq!(images[0].src, "pic.png");
        assert_eq!(images[0].width, 32.0);
        assert_eq!(images[0].height, 16.0);
        assert_eq!(images[0].alt.as_deref(), Some("diagram"));
        assert_eq!(model.to_plain_text(), "diagram");
    }

    #[test]
    fn image_invalid_dimensions_are_zero() {
        let model = parse_html("<img src=x width=-4 height=nope>");
        let image = model.images()[0];
        assert_eq!(image.width, 0.0);
        assert_eq!(image.height, 0.0);
    }

    #[test]
    fn named_entities_are_decoded() {
        assert_eq!(
            decode_entities("&amp;&lt;&gt;&quot;&apos;&nbsp;"),
            "&<>\"'\u{A0}"
        );
    }

    #[test]
    fn decimal_entity_is_decoded() {
        assert_eq!(decode_entities("&#65;&#x42;&#X1F600;"), "AB😀");
    }

    #[test]
    fn invalid_numeric_entity_becomes_replacement() {
        assert_eq!(decode_entities("&#x110000;&#xD800;&#;"), "\u{FFFD}\u{FFFD}\u{FFFD}");
    }

    #[test]
    fn unknown_and_unterminated_entities_stay_literal() {
        assert_eq!(decode_entities("&bogus; &amp"), "&bogus; &amp");
    }

    #[test]
    fn entities_in_attributes_are_decoded() {
        let model = parse_html("<a href=/?a=1&amp;b=2 title=&quot;x&quot;>x</a>");
        assert_eq!(model.spans()[0].href.as_deref(), Some("/?a=1&b=2"));
    }

    #[test]
    fn adjacent_same_style_spans_are_merged() {
        let model = parse_html("a&amp;b");
        assert_eq!(model.spans().len(), 1);
        assert_eq!(model.spans()[0].text, "a&b");
    }

    #[test]
    fn closing_font_restores_previous_style() {
        let model = parse_html("<font color=#ff0000>a<font color=#00ff00>b</font>c</font>d");
        let spans = spans(&model);
        assert_eq!(spans[0].color, Color::new(255, 0, 0, 255));
        assert_eq!(spans[1].color, Color::new(0, 255, 0, 255));
        assert_eq!(spans[2].color, Color::new(255, 0, 0, 255));
        assert_eq!(spans[3].color, Color::BLACK);
    }

    #[test]
    fn self_closing_formatting_has_no_persistent_effect() {
        let model = parse_html("<b/>plain<i />text");
        assert!(model.spans().iter().all(|span| !span.bold && !span.italic));
    }

    #[test]
    fn tag_and_attribute_names_are_case_insensitive() {
        let model = parse_html("<B>x</B><FONT FACE=Arial SIZE=18 COLOR=#fff>y</FONT>");
        let spans = spans(&model);
        assert!(spans[0].bold);
        assert_eq!(spans[1].font_face, "Arial");
        assert_eq!(spans[1].font_size, 18.0);
        assert_eq!(spans[1].color, Color::WHITE);
    }

    #[test]
    fn greater_than_inside_quoted_attribute_is_allowed() {
        let model = parse_html("<a href=\"/?x=1>2\">x</a>");
        assert_eq!(model.spans()[0].href.as_deref(), Some("/?x=1>2"));
    }

    #[test]
    fn unquoted_attributes_are_supported() {
        let model = parse_html("<font face=Arial size=16 color=#abc>x</font>");
        assert_eq!(model.spans()[0].font_face, "Arial");
        assert_eq!(model.spans()[0].font_size, 16.0);
    }

    #[test]
    fn malformed_nested_paragraphs_do_not_panic() {
        let model = parse_html("<p>one<p>two</p>three");
        assert_eq!(model.to_plain_text(), "one\ntwo\nthree");
    }

    #[test]
    fn color_rgb_shorthand() {
        assert_eq!(parse_color("#abc"), Some(Color::new(170, 187, 204, 255)));
        assert_eq!(parse_color("#ABC"), Some(Color::new(170, 187, 204, 255)));
    }

    #[test]
    fn color_rrggbb_full_form() {
        assert_eq!(parse_color("#12aFf0"), Some(Color::new(18, 175, 240, 255)));
    }

    #[test]
    fn invalid_colors_use_fallback() {
        let fallback = Color::new(1, 2, 3, 255);
        assert_eq!(parse_color_or("#12", fallback), fallback);
        assert_eq!(parse_color_or("#ggg", fallback), fallback);
        assert_eq!(parse_color_or("not-a-color", fallback), fallback);
        assert_eq!(parse_color_or("#１２３", fallback), fallback);
    }

    #[test]
    fn named_colors_and_transparency() {
        assert_eq!(parse_color("red"), Some(Color::new(255, 0, 0, 255)));
        assert_eq!(parse_color("transparent"), Some(Color::TRANSPARENT));
        assert_eq!(Color::new(1, 2, 3, 4).to_hex(), "#01020304");
        assert_eq!(Color::new(1, 2, 3, 255).to_hex(), "#010203");
    }
}

#[cfg(test)]
mod tests_layout {
    use super::*;

    struct TestMetrics;

    impl HtmlTextMetrics for TestMetrics {
        fn text_width(&self, text: &str, _span: &HtmlSpan) -> f64 {
            text.chars()
                .map(|ch| if is_cjk(ch) { 2.0 } else { 1.0 })
                .sum()
        }

        fn line_height(&self, _span: Option<&HtmlSpan>) -> f64 {
            10.0
        }
    }

    fn lines(model: &HtmlTextModel, width: f64) -> Vec<HtmlLine> {
        wrap_lines(model, width, &TestMetrics)
    }

    fn line_texts(model: &HtmlTextModel, width: f64) -> Vec<String> {
        lines(model, width).iter().map(HtmlLine::text).collect()
    }

    #[test]
    fn ascii_words_wrap_at_spaces() {
        let model = parse_html("aa bb cc");
        assert_eq!(line_texts(&model, 5.0), vec!["aa bb", "cc"]);
    }

    #[test]
    fn overlong_word_is_hard_broken() {
        let model = parse_html("abcdef");
        assert_eq!(line_texts(&model, 3.0), vec!["abc", "def"]);
    }

    #[test]
    fn leading_layout_whitespace_is_trimmed() {
        let model = parse_html("  a");
        assert_eq!(line_texts(&model, 100.0), vec!["a"]);
    }

    #[test]
    fn cjk_characters_use_wide_break_opportunities() {
        let model = parse_html("汉字a");
        assert_eq!(line_texts(&model, 3.0), vec!["汉", "字a"]);
    }

    #[test]
    fn explicit_br_forces_lines_and_marks_them() {
        let model = parse_html("a<br>b");
        let lines = lines(&model, 100.0);
        assert_eq!(lines.iter().map(HtmlLine::text).collect::<Vec<_>>(), vec!["a", "b"]);
        assert!(lines[0].forced_break);
        assert!(!lines[1].forced_break);
    }

    #[test]
    fn source_newlines_and_crlf_are_forced_breaks() {
        let model = parse_html("a\r\nb\rc\nd");
        assert_eq!(line_texts(&model, 100.0), vec!["a", "b", "c", "d"]);
    }

    #[test]
    fn consecutive_br_preserves_empty_lines() {
        let model = parse_html("a<br><br>b");
        let lines = lines(&model, 100.0);
        assert_eq!(lines.iter().map(HtmlLine::text).collect::<Vec<_>>(), vec!["a", "", "b"]);
        assert!(lines[1].is_empty());
        assert_eq!(lines[1].height, 10.0);
    }

    #[test]
    fn br_only_produces_one_empty_line() {
        let model = parse_html("<br>");
        let lines = lines(&model, 100.0);
        assert_eq!(lines.len(), 1);
        assert!(lines[0].is_empty());
        assert!(lines[0].forced_break);
    }

    #[test]
    fn trailing_br_does_not_add_extra_blank_line() {
        let model = parse_html("a<br>");
        let lines = lines(&model, 100.0);
        assert_eq!(lines.len(), 1);
        assert_eq!(lines[0].text(), "a");
        assert!(lines[0].forced_break);
    }

    #[test]
    fn images_are_atomic_and_contribute_height() {
        let model = parse_html("a<img src=x width=4 height=20>b");
        let lines = lines(&model, 5.0);
        assert_eq!(lines.len(), 2);
        assert_eq!(lines[0].items.len(), 2);
        assert_eq!(lines[0].height, 20.0);
        assert_eq!(lines[1].text(), "b");
    }

    #[test]
    fn oversized_image_gets_its_own_line() {
        let model = parse_html("<img src=x width=10 height=4>a");
        let lines = lines(&model, 5.0);
        assert_eq!(lines.len(), 2);
        assert!(matches!(lines[0].items[0], HtmlItem::Image(_)));
        assert_eq!(lines[1].text(), "a");
    }

    #[test]
    fn line_height_uses_font_size_metrics() {
        let model = parse_html("<font size=20>x</font>");
        let lines = wrap_lines_simple(&model, 100.0);
        assert_eq!(lines[0].height, 24.0);
    }

    #[test]
    fn paragraph_alignment_reaches_wrapped_lines() {
        let model = parse_html("<p align=center>a</p><p align=right>b</p>");
        let lines = lines(&model, 100.0);
        assert_eq!(lines[0].align, ParagraphAlign::Center);
        assert_eq!(lines[1].align, ParagraphAlign::Right);
    }

    #[test]
    fn zero_width_does_not_loop_or_panic() {
        let model = parse_html("ab");
        assert_eq!(line_texts(&model, 0.0), vec!["a", "b"]);
    }

    #[test]
    fn negative_width_is_handled() {
        let model = parse_html("ab");
        assert_eq!(line_texts(&model, -10.0).len(), 2);
    }

    #[test]
    fn empty_formatting_produces_no_lines() {
        let model = parse_html("<b></b><i></i>");
        assert!(lines(&model, 10.0).is_empty());
    }

    #[test]
    fn image_alt_is_used_by_line_text() {
        let model = parse_html("<img src=x alt=diagram>");
        assert_eq!(lines(&model, 100.0)[0].text(), "diagram");
    }

    #[test]
    fn filtered_views_share_item_sequence() {
        let model = parse_html("a<img src=x>b");
        assert_eq!(model.spans().len(), 2);
        assert_eq!(model.images().len(), 1);
        assert_eq!(model.items.len(), 3);
    }

    #[test]
    fn simple_metrics_distinguish_cjk_width() {
        let model = parse_html("A汉");
        let span = model.spans()[0];
        let metrics = SimpleMetrics::default();
        close(metrics.text_width("A汉", span), 19.2);
    }

    #[test]
    fn astral_unicode_text_lays_out() {
        let model = parse_html("😀");
        assert_eq!(line_texts(&model, 10.0), vec!["😀"]);
    }

    #[test]
    fn formatting_styles_survive_per_character_layout() {
        let model = parse_html("<b>a</b><i>b</i>");
        let lines = lines(&model, 100.0);
        let items = &lines[0].items;
        assert!(matches!(&items[0], HtmlItem::Text(span) if span.bold));
        assert!(matches!(&items[1], HtmlItem::Text(span) if span.italic));
    }

    #[test]
    fn empty_model_with_custom_metrics_is_empty() {
        assert!(wrap_lines(&HtmlTextModel::default(), 10.0, &TestMetrics).is_empty());
    }

    #[test]
    fn total_height_sums_wrapped_line_heights() {
        let model = parse_html("a<br>b");
        let lines = lines(&model, 100.0);
        assert_eq!(total_height(&lines), 20.0);
        assert_eq!(model.total_height(100.0, &TestMetrics), 20.0);
        close(model.total_height_simple(100.0), 28.8);
    }

    fn close(actual: f64, expected: f64) {
        assert!((actual - expected).abs() < 1.0e-6, "{actual} != {expected}");
    }
}
