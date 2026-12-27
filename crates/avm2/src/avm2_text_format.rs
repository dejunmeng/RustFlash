//! Clean-room, std-only model of the AS3 `flash.text` text-layout
//! parameter types: `TextFormat`, `TextLineMetrics`, `TextExtent`,
//! the constant classes (`FontStyle`, `TextDisplayMode`,
//! `TextFormatAlign`, `AntiAliasType`, `GridFitType`,
//! `TextFormatDisplay`), and a parameter/metadata model for the
//! text engine (`TextBlock` / `TextLine` / `TextElement` /
//! `ContentElement` / `ElementFormat` / `FontDescription` /
//! `TabStop`).
//!
//! Behaviour follows Ruffle's reference implementations
//! (`tools/ruffle_ref/core/src/avm2/globals/flash/text/*.as`,
//! `text_format.rs`, `engine/*.rs`) and the `textformat`,
//! `textline_*`, `textblock_*` corpus tests:
//! * Every `TextFormat` property defaults to `null` (`None`).
//! * Integer-valued properties (`size`, margins, `indent`,
//!   `leading`, `blockIndent`, `tabStops`) are coerced with
//!   round-to-even; `letterSpacing` is not rounded.
//! * `color` is coerced with ToUint32; booleans with ToBoolean;
//!   `font` is truncated to 64 UTF-16 units.
//! * `align` accepts only `left`/`center`/`right`/`justify`
//!   (invalid → Error #2008); `display` rejects `null`
//!   (Error #2007) and silently maps unknown strings to `null`.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_text_format.rs`.

use std::cell::RefCell;
use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Errors and coercion helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum TextError {
    /// Error #2008: invalid `align` value.
    InvalidAlign(String),
    /// Error #2007: `display` set to null.
    NullDisplay,
    /// Error #2004: invalid parameter (e.g. bad line rotation).
    InvalidParameter(String),
}

impl fmt::Display for TextError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TextError::InvalidAlign(value) => {
                write!(f, "Error #2008: The align property value \"{value}\" is invalid.")
            }
            TextError::NullDisplay => {
                write!(f, "Error #2007: Parameter display must be non-null.")
            }
            TextError::InvalidParameter(message) => {
                write!(f, "Error #2004: {message}")
            }
        }
    }
}

impl std::error::Error for TextError {}

/// Round to nearest integer, ties to even (ECMA `round_to_even`,
/// as used by Ruffle's numeric TextFormat setters).
pub fn round_to_even(value: f64) -> f64 {
    value.round_ties_even()
}

/// ToUint32 coercion: truncate toward zero, wrap modulo 2^32.
pub fn to_u32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    value.rem_euclid(4294967296.0) as u32
}

/// Truncate a string to at most 64 UTF-16 code units (the Flash
/// `font` limit). ASCII/UTF-16 code units coincide for the BMP;
/// surrogate pairs count as two units.
pub fn truncate_utf16(value: &str, max_units: usize) -> String {
    let mut units = 0usize;
    let mut out = String::new();
    for ch in value.chars() {
        let len = ch.len_utf16();
        if units + len > max_units {
            break;
        }
        out.push(ch);
        units += len;
    }
    out
}

// ---------------------------------------------------------------------------
// Constant classes
// ---------------------------------------------------------------------------

pub mod FontStyle {
    pub const REGULAR: &str = "regular";
    pub const BOLD: &str = "bold";
    pub const ITALIC: &str = "italic";
    pub const BOLD_ITALIC: &str = "boldItalic";
}

pub mod TextDisplayMode {
    pub const LCD: &str = "lcd";
    pub const CRT: &str = "crt";
    pub const DEFAULT: &str = "default";
}

pub mod AntiAliasType {
    pub const ADVANCED: &str = "advanced";
    pub const NORMAL: &str = "normal";
}

pub mod GridFitType {
    pub const NONE: &str = "none";
    pub const PIXEL: &str = "pixel";
    pub const SUBPIXEL: &str = "subpixel";
}

/// `TextFormatAlign` constants. Note: `start`/`end` exist as
/// constants but `TextFormat.align`'s setter rejects them with
/// Error #2008, matching Ruffle.
pub mod TextFormatAlign {
    pub const LEFT: &str = "left";
    pub const CENTER: &str = "center";
    pub const RIGHT: &str = "right";
    pub const JUSTIFY: &str = "justify";
    pub const START: &str = "start";
    pub const END: &str = "end";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextAlign {
    Left,
    Center,
    Right,
    Justify,
}

impl TextAlign {
    pub fn as_str(&self) -> &'static str {
        match self {
            TextAlign::Left => TextFormatAlign::LEFT,
            TextAlign::Center => TextFormatAlign::CENTER,
            TextAlign::Right => TextFormatAlign::RIGHT,
            TextAlign::Justify => TextFormatAlign::JUSTIFY,
        }
    }

    pub fn parse(value: &str) -> Result<TextAlign, TextError> {
        match value {
            TextFormatAlign::LEFT => Ok(TextAlign::Left),
            TextFormatAlign::CENTER => Ok(TextAlign::Center),
            TextFormatAlign::RIGHT => Ok(TextAlign::Right),
            TextFormatAlign::JUSTIFY => Ok(TextAlign::Justify),
            other => Err(TextError::InvalidAlign(other.to_string())),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDisplay {
    Block,
    Inline,
}

impl TextDisplay {
    pub fn as_str(&self) -> &'static str {
        match self {
            TextDisplay::Block => "block",
            TextDisplay::Inline => "inline",
        }
    }

    /// Unknown strings silently map to `None` (Ruffle behaviour).
    pub fn parse(value: &str) -> Option<TextDisplay> {
        match value {
            "block" => Some(TextDisplay::Block),
            "inline" => Some(TextDisplay::Inline),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// TextFormat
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
    pub align: Option<TextAlign>,
    pub left_margin: Option<f64>,
    pub right_margin: Option<f64>,
    pub indent: Option<f64>,
    pub leading: Option<f64>,
    pub block_indent: Option<f64>,
    pub bullet: Option<bool>,
    pub display: Option<TextDisplay>,
    pub kerning: Option<bool>,
    pub letter_spacing: Option<f64>,
    pub tab_stops: Option<Vec<f64>>,
}

impl TextFormat {
    pub fn new() -> TextFormat {
        TextFormat::default()
    }

    /// AS3 constructor: the 13 parameters in signature order.
    /// `None` arguments leave the property unset (`null`).
    pub fn from_params(
        font: Option<&str>,
        size: Option<f64>,
        color: Option<f64>,
        bold: Option<bool>,
        italic: Option<bool>,
        underline: Option<bool>,
        url: Option<&str>,
        target: Option<&str>,
        align: Option<&str>,
        left_margin: Option<f64>,
        right_margin: Option<f64>,
        indent: Option<f64>,
        leading: Option<f64>,
    ) -> Result<TextFormat, TextError> {
        let mut format = TextFormat::new();
        if let Some(font) = font {
            format.set_font(font);
        }
        if let Some(size) = size {
            format.set_size(size);
        }
        if let Some(color) = color {
            format.set_color(color);
        }
        if let Some(bold) = bold {
            format.set_bold(bold);
        }
        if let Some(italic) = italic {
            format.set_italic(italic);
        }
        if let Some(underline) = underline {
            format.set_underline(underline);
        }
        if let Some(url) = url {
            format.set_url(url);
        }
        if let Some(target) = target {
            format.set_target(target);
        }
        if let Some(align) = align {
            format.set_align(align)?;
        }
        if let Some(left_margin) = left_margin {
            format.set_left_margin(left_margin);
        }
        if let Some(right_margin) = right_margin {
            format.set_right_margin(right_margin);
        }
        if let Some(indent) = indent {
            format.set_indent(indent);
        }
        if let Some(leading) = leading {
            format.set_leading(leading);
        }
        Ok(format)
    }

    /// `setTo` with the same 13 parameters as the constructor.
    pub fn set_to(&mut self, format: &TextFormat) {
        if let Some(value) = &format.font {
            self.set_font(value);
        }
        if let Some(value) = format.size {
            self.set_size(value);
        }
        if let Some(value) = format.color {
            self.set_color(value as f64);
        }
        if let Some(value) = format.bold {
            self.set_bold(value);
        }
        if let Some(value) = format.italic {
            self.set_italic(value);
        }
        if let Some(value) = format.underline {
            self.set_underline(value);
        }
        if let Some(value) = &format.url {
            self.set_url(value);
        }
        if let Some(value) = &format.target {
            self.set_target(value);
        }
        if let Some(value) = format.align {
            let _ = self.set_align(value.as_str());
        }
        if let Some(value) = format.left_margin {
            self.set_left_margin(value);
        }
        if let Some(value) = format.right_margin {
            self.set_right_margin(value);
        }
        if let Some(value) = format.indent {
            self.set_indent(value);
        }
        if let Some(value) = format.leading {
            self.set_leading(value);
        }
    }

    pub fn clone_format(&self) -> TextFormat {
        self.clone()
    }

    // -- setters (coercing, matching Ruffle's native accessors) --

    pub fn set_font(&mut self, value: &str) {
        self.font = Some(truncate_utf16(value, 64));
    }

    pub fn set_size(&mut self, value: f64) {
        self.size = Some(round_to_even(value));
    }

    pub fn set_color(&mut self, value: f64) {
        self.color = Some(to_u32(value));
    }

    pub fn set_bold(&mut self, value: bool) {
        self.bold = Some(value);
    }

    pub fn set_italic(&mut self, value: bool) {
        self.italic = Some(value);
    }

    pub fn set_underline(&mut self, value: bool) {
        self.underline = Some(value);
    }

    pub fn set_bullet(&mut self, value: bool) {
        self.bullet = Some(value);
    }

    pub fn set_kerning(&mut self, value: bool) {
        self.kerning = Some(value);
    }

    pub fn set_url(&mut self, value: &str) {
        self.url = Some(value.to_string());
    }

    pub fn set_target(&mut self, value: &str) {
        self.target = Some(value.to_string());
    }

    pub fn set_align(&mut self, value: &str) -> Result<(), TextError> {
        self.align = Some(TextAlign::parse(value)?);
        Ok(())
    }

    pub fn set_left_margin(&mut self, value: f64) {
        self.left_margin = Some(round_to_even(value));
    }

    pub fn set_right_margin(&mut self, value: f64) {
        self.right_margin = Some(round_to_even(value));
    }

    pub fn set_indent(&mut self, value: f64) {
        self.indent = Some(round_to_even(value));
    }

    pub fn set_leading(&mut self, value: f64) {
        self.leading = Some(round_to_even(value));
    }

    pub fn set_block_indent(&mut self, value: f64) {
        self.block_indent = Some(round_to_even(value));
    }

    pub fn set_letter_spacing(&mut self, value: f64) {
        // Deliberately not rounded, unlike the other numerics.
        self.letter_spacing = Some(value);
    }

    pub fn set_tab_stops(&mut self, values: Vec<f64>) {
        self.tab_stops = Some(values.into_iter().map(round_to_even).collect());
    }

    /// `None` raises Error #2007; unknown strings silently
    /// clear the property.
    pub fn set_display(&mut self, value: Option<&str>) -> Result<(), TextError> {
        match value {
            None => Err(TextError::NullDisplay),
            Some(value) => {
                self.display = TextDisplay::parse(value);
                Ok(())
            }
        }
    }
}

// ---------------------------------------------------------------------------
// TextLineMetrics / TextExtent
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextLineMetrics {
    pub x: f64,
    pub width: f64,
    pub height: f64,
    pub ascent: f64,
    pub descent: f64,
    pub leading: f64,
}

impl TextLineMetrics {
    pub fn new(x: f64, width: f64, height: f64, ascent: f64, descent: f64, leading: f64) -> TextLineMetrics {
        TextLineMetrics {
            x,
            width,
            height,
            ascent,
            descent,
            leading,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct TextExtent {
    pub width: f64,
    pub height: f64,
    pub text_field_width: f64,
    pub text_field_height: f64,
    pub ascent: f64,
    pub descent: f64,
}

impl TextExtent {
    pub fn new(
        width: f64,
        height: f64,
        text_field_width: f64,
        text_field_height: f64,
        ascent: f64,
        descent: f64,
    ) -> TextExtent {
        TextExtent {
            width,
            height,
            text_field_width,
            text_field_height,
            ascent,
            descent,
        }
    }
}

// ---------------------------------------------------------------------------
// Text engine parameter model
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontWeight {
    Normal,
    Bold,
}

impl FontWeight {
    pub fn as_str(&self) -> &'static str {
        match self {
            FontWeight::Normal => "normal",
            FontWeight::Bold => "bold",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontPosture {
    Regular,
    Italic,
}

impl FontPosture {
    pub fn as_str(&self) -> &'static str {
        match self {
            FontPosture::Regular => "regular",
            FontPosture::Italic => "italic",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontLookup {
    Device,
    EmbeddedCff,
    Embedded,
}

impl FontLookup {
    pub fn as_str(&self) -> &'static str {
        match self {
            FontLookup::Device => "device",
            FontLookup::EmbeddedCff => "embeddedCFF",
            FontLookup::Embedded => "embedded",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RenderingMode {
    Normal,
    ContinuousDirection,
    DominantBaseline,
}

impl RenderingMode {
    pub fn as_str(&self) -> &'static str {
        match self {
            RenderingMode::Normal => "normal",
            RenderingMode::ContinuousDirection => "continuousDirection",
            RenderingMode::DominantBaseline => "dominantBaseline",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CffHinting {
    Slight,
    Full,
}

impl CffHinting {
    pub fn as_str(&self) -> &'static str {
        match self {
            CffHinting::Slight => "slight",
            CffHinting::Full => "full",
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct FontDescription {
    pub font_name: String,
    pub font_weight: FontWeight,
    pub font_posture: FontPosture,
    pub font_lookup: FontLookup,
    pub rendering_mode: RenderingMode,
    pub cff_hinting: CffHinting,
    pub locked: bool,
}

impl FontDescription {
    pub fn new() -> FontDescription {
        FontDescription {
            font_name: String::new(),
            font_weight: FontWeight::Normal,
            font_posture: FontPosture::Regular,
            font_lookup: FontLookup::Device,
            rendering_mode: RenderingMode::Normal,
            cff_hinting: CffHinting::Slight,
            locked: false,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextDecoration {
    None,
    Underline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextTransform {
    None,
    Capitalize,
    Uppercase,
    Lowercase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kerning {
    None,
    Default,
    All,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigitCase {
    Default,
    Lowercase,
    Uppercase,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DigitWidth {
    Default,
    Proportional,
    Tabular,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextJustification {
    AdjustLetterSpacing,
    AdjustSpacing,
    Ideographic,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AlignmentBaseline {
    UseDominantBaseline,
    Ascender,
    Descender,
    TextBottom,
    TextTop,
    Baseline,
    Middle,
    IdeographicCenter,
    IdeographicBaseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DominantBaseline {
    Auto,
    Ideographic,
    Roman,
    UseDominantBaseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BreakOpportunity {
    Auto,
    Never,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ElementFormat {
    pub alignment_baseline: AlignmentBaseline,
    pub alpha: f64,
    pub baseline_shift: f64,
    pub break_opportunity: BreakOpportunity,
    pub color: u32,
    pub digit_case: DigitCase,
    pub digit_width: DigitWidth,
    pub dominant_baseline: DominantBaseline,
    pub font_description: Option<FontDescription>,
    pub font_size: f64,
    pub kerning: Kerning,
    pub letter_spacing: f64,
    pub locale: String,
    pub text_decoration: TextDecoration,
    pub text_justification: TextJustification,
    pub text_transform: TextTransform,
    pub underline: bool,
}

impl ElementFormat {
    pub fn new() -> ElementFormat {
        ElementFormat {
            alignment_baseline: AlignmentBaseline::UseDominantBaseline,
            alpha: 1.0,
            baseline_shift: 0.0,
            break_opportunity: BreakOpportunity::Auto,
            color: 0,
            digit_case: DigitCase::Default,
            digit_width: DigitWidth::Default,
            dominant_baseline: DominantBaseline::Auto,
            font_description: None,
            font_size: 12.0,
            kerning: Kerning::Default,
            letter_spacing: 0.0,
            locale: "en".to_string(),
            text_decoration: TextDecoration::None,
            text_justification: TextJustification::AdjustLetterSpacing,
            text_transform: TextTransform::None,
            underline: false,
        }
    }

    /// Clone, sharing the `FontDescription` by value.
    pub fn clone_format(&self) -> ElementFormat {
        self.clone()
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TabAlignment {
    Left,
    Right,
    Center,
    Decimal,
}

impl TabAlignment {
    pub fn as_str(&self) -> &'static str {
        match self {
            TabAlignment::Left => "left",
            TabAlignment::Right => "right",
            TabAlignment::Center => "center",
            TabAlignment::Decimal => "decimal",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TabStop {
    pub position: f64,
    pub alignment: TabAlignment,
    pub decimal: Option<f64>,
}

impl Default for TabStop {
    fn default() -> TabStop {
        TabStop {
            position: 0.0,
            alignment: TabAlignment::Left,
            decimal: None,
        }
    }
}

impl TabStop {
    pub fn new(position: f64) -> TabStop {
        TabStop {
            position,
            alignment: TabAlignment::Left,
            decimal: None,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextRotation {
    Rotate0,
    Rotate90,
    Rotate180,
    Rotate270,
}

impl TextRotation {
    pub fn as_str(&self) -> &'static str {
        match self {
            TextRotation::Rotate0 => "rotate0",
            TextRotation::Rotate90 => "rotate90",
            TextRotation::Rotate180 => "rotate180",
            TextRotation::Rotate270 => "rotate270",
        }
    }

    pub fn parse(value: &str) -> Result<TextRotation, TextError> {
        match value {
            "rotate0" => Ok(TextRotation::Rotate0),
            "rotate90" => Ok(TextRotation::Rotate90),
            "rotate180" => Ok(TextRotation::Rotate180),
            "rotate270" => Ok(TextRotation::Rotate270),
            _ => Err(TextError::InvalidParameter(format!(
                "Invalid lineRotation \"{value}\"."
            ))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextBaseline {
    Roman,
    UseDominantBaseline,
    IdeographicCenter,
    IdeographicBaseline,
    Ascender,
    Descender,
    TextTop,
    TextBottom,
    Middle,
    Baseline,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextLineValidity {
    Valid,
    Invalid,
    NoLongerValid,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextLineCreationResult {
    Complete,
    MoreLines,
    NoMoreLines,
}

// -- content elements --

#[derive(Clone, Debug, PartialEq)]
pub struct TextElement {
    pub text: String,
    pub element_format: Option<ElementFormat>,
}

impl TextElement {
    pub fn new(text: &str) -> TextElement {
        TextElement {
            text: text.to_string(),
            element_format: None,
        }
    }

    pub fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GraphicElement {
    pub element_format: Option<ElementFormat>,
}

impl GraphicElement {
    pub fn new() -> GraphicElement {
        GraphicElement {
            element_format: None,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct GroupElement {
    pub children: Vec<ContentElement>,
    pub element_format: Option<ElementFormat>,
}

impl GroupElement {
    pub fn new() -> GroupElement {
        GroupElement::default()
    }

    pub fn add_child(&mut self, child: ContentElement) {
        self.children.push(child);
    }
}

#[derive(Clone, Debug, PartialEq)]
pub enum ContentElement {
    Text(TextElement),
    Graphic(GraphicElement),
    Group(GroupElement),
}

impl ContentElement {
    pub fn raw_text(&self) -> String {
        match self {
            ContentElement::Text(element) => element.text.clone(),
            ContentElement::Graphic(_) => String::new(),
            ContentElement::Group(group) => group
                .children
                .iter()
                .map(|child| child.raw_text())
                .collect(),
        }
    }

    pub fn element_format(&self) -> Option<&ElementFormat> {
        match self {
            ContentElement::Text(element) => element.element_format.as_ref(),
            ContentElement::Graphic(element) => element.element_format.as_ref(),
            ContentElement::Group(group) => group.element_format.as_ref(),
        }
    }

    pub fn set_element_format(&mut self, format: Option<ElementFormat>) {
        match self {
            ContentElement::Text(element) => element.element_format = format,
            ContentElement::Graphic(element) => element.element_format = format,
            ContentElement::Group(group) => group.element_format = format,
        }
    }

    pub fn group_element(&self) -> Option<&GroupElement> {
        match self {
            ContentElement::Group(group) => Some(group),
            _ => None,
        }
    }
}

// -- text line / text block (metadata model) --

pub type TextLineRef = Rc<RefCell<TextLine>>;
pub type TextBlockRef = Rc<RefCell<TextBlock>>;

#[derive(Debug)]
pub struct TextLine {
    pub name: String,
    pub text_width: f64,
    pub text_height: f64,
    pub ascent: f64,
    pub descent: f64,
    pub has_tabs: bool,
    pub validity: TextLineValidity,
    pub specified_width: f64,
    pub raw_text_length: usize,
    pub text_block_begin_index: usize,
    pub text_block: Option<TextBlockRef>,
    pub previous_line: Option<TextLineRef>,
    pub next_line: Option<TextLineRef>,
}

impl TextLine {
    pub fn new() -> TextLineRef {
        let line = TextLine {
            name: String::new(),
            text_width: 0.0,
            text_height: 0.0,
            ascent: 0.0,
            descent: 0.0,
            has_tabs: false,
            validity: TextLineValidity::Invalid,
            specified_width: 0.0,
            raw_text_length: 0,
            text_block_begin_index: 0,
            text_block: None,
            previous_line: None,
            next_line: None,
        };
        Rc::new(RefCell::new(line))
    }
}

#[derive(Debug)]
pub struct TextBlock {
    pub content: Option<ContentElement>,
    pub tab_stops: Vec<TabStop>,
    pub text_justifier: String,
    pub line_rotation: TextRotation,
    pub baseline_zero: TextBaseline,
    pub bidi_level: i32,
    pub apply_non_linear_font_scaling: bool,
    pub baseline_font_description: Option<FontDescription>,
    pub baseline_font_size: f64,
    pub user_data: Option<String>,
    pub first_line: Option<TextLineRef>,
    pub last_line: Option<TextLineRef>,
}

impl TextBlock {
    /// AS3 constructor defaults: `lineRotation = "rotate0"`,
    /// `baselineZero = "roman"`, `bidiLevel = 0`,
    /// `applyNonLinearFontScaling = true`,
    /// `baselineFontSize = 12`, justifier kind `"space"`.
    pub fn new(
        content: Option<ContentElement>,
        tab_stops: Vec<TabStop>,
        text_justifier: Option<&str>,
        line_rotation: &str,
        baseline_zero: TextBaseline,
        bidi_level: i32,
        apply_non_linear_font_scaling: bool,
        baseline_font_description: Option<FontDescription>,
        baseline_font_size: f64,
    ) -> Result<TextBlockRef, TextError> {
        let block = TextBlock {
            content,
            tab_stops,
            text_justifier: text_justifier.unwrap_or("space").to_string(),
            line_rotation: TextRotation::parse(line_rotation)?,
            baseline_zero,
            bidi_level,
            apply_non_linear_font_scaling,
            baseline_font_description,
            baseline_font_size,
            user_data: None,
            first_line: None,
            last_line: None,
        };
        Ok(Rc::new(RefCell::new(block)))
    }

    pub fn with_defaults(content: Option<ContentElement>) -> Result<TextBlockRef, TextError> {
        TextBlock::new(
            content,
            Vec::new(),
            None,
            "rotate0",
            TextBaseline::Roman,
            0,
            true,
            None,
            12.0,
        )
    }

    /// Metadata-only line creation: links the new line after
    /// `previous_line` (or as the first line) and returns the
    /// creation result. Errors when the block has no content.
    pub fn create_text_line(
        &mut self,
        previous_line: Option<&TextLineRef>,
    ) -> Result<(TextLineRef, TextLineCreationResult), TextError> {
        if self.content.is_none() {
            return Err(TextError::InvalidParameter(
                "TextBlock has no content.".to_string(),
            ));
        }
        let line = TextLine::new();
        {
            let mut borrowed = line.borrow_mut();
            borrowed.text_block = Some(Rc::new(RefCell::new(TextBlock {
                content: None,
                tab_stops: Vec::new(),
                text_justifier: self.text_justifier.clone(),
                line_rotation: self.line_rotation,
                baseline_zero: self.baseline_zero,
                bidi_level: self.bidi_level,
                apply_non_linear_font_scaling: self.apply_non_linear_font_scaling,
                baseline_font_description: None,
                baseline_font_size: self.baseline_font_size,
                user_data: None,
                first_line: None,
                last_line: None,
            })));
            borrowed.raw_text_length = self
                .content
                .as_ref()
                .map(|content| content.raw_text().len())
                .unwrap_or(0);
            borrowed.previous_line = previous_line.cloned();
        }
        if let Some(previous) = previous_line {
            previous.borrow_mut().next_line = Some(line.clone());
            self.last_line = Some(line.clone());
        } else {
            self.first_line = Some(line.clone());
            self.last_line = Some(line.clone());
        }
        Ok((line, TextLineCreationResult::MoreLines))
    }

    pub fn release_lines(&mut self) {
        self.first_line = None;
        self.last_line = None;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- coercion ----

    #[test]
    fn round_to_even_ties() {
        assert_eq!(round_to_even(2.5), 2.0);
        assert_eq!(round_to_even(3.5), 4.0);
        assert_eq!(round_to_even(-2.5), -2.0);
        assert_eq!(round_to_even(2.4), 2.0);
        assert_eq!(round_to_even(2.6), 3.0);
    }

    #[test]
    fn to_u32_wraps() {
        assert_eq!(to_u32(1122867.9), 0x112233);
        assert_eq!(to_u32(-1.0), 0xFFFF_FFFF);
        assert_eq!(to_u32(f64::NAN), 0);
    }

    // ---- TextFormat defaults & constructor ----

    #[test]
    fn defaults_are_all_null() {
        let format = TextFormat::new();
        assert_eq!(format.font, None);
        assert_eq!(format.size, None);
        assert_eq!(format.color, None);
        assert_eq!(format.bold, None);
        assert_eq!(format.align, None);
        assert_eq!(format.display, None);
        assert_eq!(format.tab_stops, None);
    }

    #[test]
    fn constructor_sets_only_non_null() {
        let format = TextFormat::from_params(
            Some("Arial"), Some(12.0), None, Some(true), None, None, None, None, None, None, None,
            None, None,
        )
        .unwrap();
        assert_eq!(format.font, Some("Arial".to_string()));
        assert_eq!(format.size, Some(12.0));
        assert_eq!(format.bold, Some(true));
        assert_eq!(format.color, None);
        assert_eq!(format.italic, None);
    }

    #[test]
    fn numeric_setters_round_to_even() {
        let mut format = TextFormat::new();
        format.set_size(12.5);
        assert_eq!(format.size, Some(12.0));
        format.set_size(13.5);
        assert_eq!(format.size, Some(14.0));
        format.set_left_margin(2.5);
        assert_eq!(format.left_margin, Some(2.0));
        format.set_leading(3.5);
        assert_eq!(format.leading, Some(4.0));
        format.set_block_indent(1.5);
        assert_eq!(format.block_indent, Some(2.0));
        format.set_tab_stops(vec![10.5, 20.5]);
        assert_eq!(format.tab_stops, Some(vec![10.0, 20.0]));
    }

    #[test]
    fn letter_spacing_not_rounded_and_color_truncated() {
        let mut format = TextFormat::new();
        format.set_letter_spacing(1.25);
        assert_eq!(format.letter_spacing, Some(1.25));
        format.set_color(16711680.9);
        assert_eq!(format.color, Some(0xFF00_00));
        format.set_color(-1.0);
        assert_eq!(format.color, Some(0xFFFF_FFFF));
    }

    #[test]
    fn font_truncated_to_64_units() {
        let mut format = TextFormat::new();
        format.set_font(&"a".repeat(100));
        assert_eq!(format.font.as_ref().unwrap().chars().count(), 64);
        format.set_font("Arial");
        assert_eq!(format.font, Some("Arial".to_string()));
    }

    #[test]
    fn align_validation() {
        let mut format = TextFormat::new();
        format.set_align("left").unwrap();
        assert_eq!(format.align, Some(TextAlign::Left));
        format.set_align("justify").unwrap();
        assert_eq!(format.align, Some(TextAlign::Justify));
        // "start"/"end" are constants but rejected by the setter.
        assert!(matches!(
            format.set_align("start"),
            Err(TextError::InvalidAlign(_))
        ));
        assert!(matches!(
            format.set_align("diagonal"),
            Err(TextError::InvalidAlign(_))
        ));
        // Failed set leaves the previous value.
        assert_eq!(format.align, Some(TextAlign::Justify));
    }

    #[test]
    fn display_null_error_and_invalid_silent() {
        let mut format = TextFormat::new();
        assert_eq!(format.set_display(None), Err(TextError::NullDisplay));
        format.set_display(Some("block")).unwrap();
        assert_eq!(format.display, Some(TextDisplay::Block));
        format.set_display(Some("nonsense")).unwrap();
        assert_eq!(format.display, None);
        format.set_display(Some("inline")).unwrap();
        assert_eq!(format.display, Some(TextDisplay::Inline));
    }

    #[test]
    fn set_to_and_clone() {
        let source = TextFormat::from_params(
            Some("Verdana"), Some(14.0), Some(65280.0), Some(false), Some(true), None, None,
            None, Some("center"), Some(2.0), None, None, None,
        )
        .unwrap();
        let mut target = TextFormat::new();
        target.set_to(&source);
        assert_eq!(target, source);
        let cloned = target.clone_format();
        assert_eq!(cloned, source);
        // Cloning is a deep copy of the tabStops vector.
        target.set_tab_stops(vec![1.0]);
        assert_eq!(cloned.tab_stops, None);
    }

    #[test]
    fn boolean_and_string_properties() {
        let mut format = TextFormat::new();
        format.set_bold(true);
        format.set_italic(false);
        format.set_underline(true);
        format.set_bullet(true);
        format.set_kerning(false);
        format.set_url("http://example.com");
        format.set_target("_blank");
        assert_eq!(format.bold, Some(true));
        assert_eq!(format.italic, Some(false));
        assert_eq!(format.underline, Some(true));
        assert_eq!(format.bullet, Some(true));
        assert_eq!(format.kerning, Some(false));
        assert_eq!(format.url, Some("http://example.com".to_string()));
        assert_eq!(format.target, Some("_blank".to_string()));
    }

    // ---- metrics / extent / constants ----

    #[test]
    fn metrics_and_extent_fields() {
        let metrics = TextLineMetrics::new(1.0, 2.0, 3.0, 4.0, 5.0, 6.0);
        assert_eq!(
            (metrics.x, metrics.width, metrics.height, metrics.ascent, metrics.descent, metrics.leading),
            (1.0, 2.0, 3.0, 4.0, 5.0, 6.0)
        );
        let extent = TextExtent::new(10.0, 20.0, 100.0, 200.0, 8.0, 4.0);
        assert_eq!(extent.text_field_width, 100.0);
        assert_eq!(extent.descent, 4.0);
    }

    #[test]
    fn constant_values() {
        assert_eq!(FontStyle::BOLD_ITALIC, "boldItalic");
        assert_eq!(TextDisplayMode::LCD, "lcd");
        assert_eq!(TextFormatAlign::START, "start");
        assert_eq!(AntiAliasType::ADVANCED, "advanced");
        assert_eq!(GridFitType::SUBPIXEL, "subpixel");
        assert_eq!(TextAlign::parse("right").unwrap().as_str(), "right");
        assert_eq!(TextDisplay::parse("block").unwrap().as_str(), "block");
        assert_eq!(TextDisplay::parse("bogus"), None);
    }

    // ---- engine model ----

    #[test]
    fn font_description_defaults() {
        let description = FontDescription::new();
        assert_eq!(description.font_name, "");
        assert_eq!(description.font_weight, FontWeight::Normal);
        assert_eq!(description.font_posture, FontPosture::Regular);
        assert_eq!(description.font_lookup, FontLookup::Device);
        assert_eq!(description.rendering_mode, RenderingMode::Normal);
        assert_eq!(description.cff_hinting, CffHinting::Slight);
        assert!(!description.locked);
    }

    #[test]
    fn element_format_defaults() {
        let format = ElementFormat::new();
        assert_eq!(format.font_size, 12.0);
        assert_eq!(format.alpha, 1.0);
        assert_eq!(format.locale, "en");
        assert_eq!(format.kerning, Kerning::Default);
        assert_eq!(format.text_justification, TextJustification::AdjustLetterSpacing);
        assert_eq!(format.clone_format(), format);
    }

    #[test]
    fn content_element_raw_text() {
        let text = ContentElement::Text(TextElement::new("Hello"));
        assert_eq!(text.raw_text(), "Hello");
        assert_eq!(ContentElement::Graphic(GraphicElement::new()).raw_text(), "");
        let mut group = GroupElement::new();
        group.add_child(ContentElement::Text(TextElement::new("A")));
        group.add_child(ContentElement::Text(TextElement::new("B")));
        let group = ContentElement::Group(group);
        assert_eq!(group.raw_text(), "AB");
        assert!(group.group_element().is_some());
        assert!(text.group_element().is_none());
    }

    #[test]
    fn text_block_defaults_and_validation() {
        let block = TextBlock::with_defaults(Some(ContentElement::Text(TextElement::new("Hi")))).unwrap();
        let block = block.borrow();
        assert_eq!(block.line_rotation, TextRotation::Rotate0);
        assert_eq!(block.baseline_zero, TextBaseline::Roman);
        assert_eq!(block.bidi_level, 0);
        assert!(block.apply_non_linear_font_scaling);
        assert_eq!(block.baseline_font_size, 12.0);
        assert_eq!(block.text_justifier, "space");
        assert!(matches!(
            TextBlock::new(None, Vec::new(), None, "rotate45", TextBaseline::Roman, 0, true, None, 12.0),
            Err(TextError::InvalidParameter(_))
        ));
        assert_eq!(TextRotation::parse("rotate270").unwrap().as_str(), "rotate270");
    }

    #[test]
    fn text_block_create_text_line_links() {
        let block = TextBlock::with_defaults(Some(ContentElement::Text(TextElement::new("Hello")))).unwrap();
        let (first, result) = block.borrow_mut().create_text_line(None).unwrap();
        assert_eq!(result, TextLineCreationResult::MoreLines);
        assert_eq!(first.borrow().raw_text_length, 5);
        let (second, _) = block.borrow_mut().create_text_line(Some(&first)).unwrap();
        assert!(Rc::ptr_eq(&second.borrow().previous_line.as_ref().unwrap(), &first));
        assert!(Rc::ptr_eq(&first.borrow().next_line.as_ref().unwrap(), &second));
        assert!(Rc::ptr_eq(&block.borrow().first_line.as_ref().unwrap(), &first));
        assert!(Rc::ptr_eq(&block.borrow().last_line.as_ref().unwrap(), &second));
        block.borrow_mut().release_lines();
        assert!(block.borrow().first_line.is_none());
    }

    #[test]
    fn text_block_create_text_line_without_content_errors() {
        let block = TextBlock::with_defaults(None).unwrap();
        assert!(block.borrow_mut().create_text_line(None).is_err());
    }

    #[test]
    fn tab_stop_defaults() {
        let stop = TabStop::new(20.0);
        assert_eq!(stop.position, 20.0);
        assert_eq!(stop.alignment, TabAlignment::Left);
        assert_eq!(stop.decimal, None);
        assert_eq!(TabStop::default().position, 0.0);
    }

    #[test]
    fn text_line_defaults() {
        let line = TextLine::new();
        let line = line.borrow();
        assert_eq!(line.validity, TextLineValidity::Invalid);
        assert_eq!(line.specified_width, 0.0);
        assert!(!line.has_tabs);
    }

    #[test]
    fn truncate_utf16_counts_surrogates() {
        // U+1F600 is one char but two UTF-16 units.
        let value = "😀".repeat(40);
        let truncated = truncate_utf16(&value, 64);
        assert_eq!(truncated.chars().count(), 32);
    }
}
