use std::fmt;

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

/// The ArgumentError family raised by the drawing APIs, with the exact wire
/// messages from the corpus.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GraphicsError {
    /// `Error #2004: One of the parameters is invalid.`
    ArgumentError2004,
    /// `Error #2007: Parameter {name} must be non-null.`
    NullParameter2007 { name: &'static str },
    /// `Error #2008: Parameter {name} must be one of the accepted values.`
    ParameterInvalid2008 { name: &'static str },
}

impl GraphicsError {
    pub fn error_id(&self) -> u32 {
        match self {
            GraphicsError::ArgumentError2004 => 2004,
            GraphicsError::NullParameter2007 { .. } => 2007,
            GraphicsError::ParameterInvalid2008 { .. } => 2008,
        }
    }

    /// The message without the `Error #NNNN: ` prefix.
    pub fn message(&self) -> String {
        match self {
            GraphicsError::ArgumentError2004 => "One of the parameters is invalid.".to_string(),
            GraphicsError::NullParameter2007 { name } => {
                format!("Parameter {} must be non-null.", name)
            }
            GraphicsError::ParameterInvalid2008 { name } => {
                format!("Parameter {} must be one of the accepted values.", name)
            }
        }
    }
}

impl fmt::Display for GraphicsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Error #{}: {}", self.error_id(), self.message())
    }
}

impl std::error::Error for GraphicsError {}

// ---------------------------------------------------------------------------
// Constants (flash.display enum-like classes)
// ---------------------------------------------------------------------------

/// `flash.display.GraphicsPathCommand` values.
pub mod graphics_path_command {
    pub const NO_OP: i32 = 0;
    pub const MOVE_TO: i32 = 1;
    pub const LINE_TO: i32 = 2;
    pub const CURVE_TO: i32 = 3;
    pub const WIDE_MOVE_TO: i32 = 4;
    pub const WIDE_LINE_TO: i32 = 5;
    pub const CUBIC_CURVE_TO: i32 = 6;
}

/// `flash.display.GraphicsPathWinding` — winding rule strings.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PathWinding {
    EvenOdd,
    NonZero,
}

impl PathWinding {
    /// Case-sensitive parse (`"evenOdd"` / `"nonZero"`); anything else —
    /// including correctly-spelled variants with different case — is invalid.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "evenOdd" => Some(PathWinding::EvenOdd),
            "nonZero" => Some(PathWinding::NonZero),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            PathWinding::EvenOdd => "evenOdd",
            PathWinding::NonZero => "nonZero",
        }
    }
}

/// `flash.display.CapsStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CapsStyle {
    None,
    Round,
    Square,
}

impl CapsStyle {
    /// Lenient parse used by `lineStyle`: unknown/missing values become Round.
    pub fn parse_lenient(s: Option<&str>) -> Self {
        match s {
            Some("none") => CapsStyle::None,
            Some("square") => CapsStyle::Square,
            _ => CapsStyle::Round,
        }
    }

    /// Strict parse used by the `GraphicsStroke.caps` setter.
    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "none" => Some(CapsStyle::None),
            "round" => Some(CapsStyle::Round),
            "square" => Some(CapsStyle::Square),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            CapsStyle::None => "none",
            CapsStyle::Round => "round",
            CapsStyle::Square => "square",
        }
    }
}

/// `flash.display.JointStyle`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JointStyle {
    Round,
    Bevel,
    Miter,
}

impl JointStyle {
    /// Lenient parse used by `lineStyle`: unknown/missing values become Round.
    pub fn parse_lenient(s: Option<&str>) -> Self {
        match s {
            Some("miter") => JointStyle::Miter,
            Some("bevel") => JointStyle::Bevel,
            _ => JointStyle::Round,
        }
    }

    /// Strict parse used by the `GraphicsStroke.joints` setter.
    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "round" => Some(JointStyle::Round),
            "bevel" => Some(JointStyle::Bevel),
            "miter" => Some(JointStyle::Miter),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            JointStyle::Round => "round",
            JointStyle::Bevel => "bevel",
            JointStyle::Miter => "miter",
        }
    }
}

/// `flash.display.LineScaleMode`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineScaleMode {
    Normal,
    None,
    Vertical,
    Horizontal,
}

impl LineScaleMode {
    /// Lenient parse: anything unknown behaves as `"normal"` (scale both
    /// axes), mirroring `scale_mode_to_allow_scale_bits`.
    pub fn parse_lenient(s: &str) -> Self {
        match s {
            "none" => LineScaleMode::None,
            "horizontal" => LineScaleMode::Horizontal,
            "vertical" => LineScaleMode::Vertical,
            _ => LineScaleMode::Normal,
        }
    }

    /// Strict parse used by the `GraphicsStroke.scaleMode` setter.
    pub fn parse_strict(s: &str) -> Option<Self> {
        match s {
            "normal" => Some(LineScaleMode::Normal),
            "none" => Some(LineScaleMode::None),
            "horizontal" => Some(LineScaleMode::Horizontal),
            "vertical" => Some(LineScaleMode::Vertical),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            LineScaleMode::Normal => "normal",
            LineScaleMode::None => "none",
            LineScaleMode::Horizontal => "horizontal",
            LineScaleMode::Vertical => "vertical",
        }
    }

    /// `(allow_scale_x, allow_scale_y)` for the stroke.
    pub fn scale_bits(self) -> (bool, bool) {
        match self {
            LineScaleMode::None => (false, false),
            LineScaleMode::Horizontal => (true, false),
            LineScaleMode::Vertical => (false, true),
            LineScaleMode::Normal => (true, true),
        }
    }
}

/// `flash.display.TriangleCulling`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TriangleCulling {
    None,
    Positive,
    Negative,
}

impl TriangleCulling {
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "none" => Some(TriangleCulling::None),
            "positive" => Some(TriangleCulling::Positive),
            "negative" => Some(TriangleCulling::Negative),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            TriangleCulling::None => "none",
            TriangleCulling::Positive => "positive",
            TriangleCulling::Negative => "negative",
        }
    }

    /// Whether a triangle with the given signed orientation is *culled*
    /// (mirrors `TriangleCulling::cull`; kept triangles are the complement).
    pub fn culls(self, orientation: f64) -> bool {
        match self {
            TriangleCulling::None => false,
            TriangleCulling::Positive => orientation >= 0.0,
            TriangleCulling::Negative => orientation <= 0.0,
        }
    }
}

/// Gradient type strings (`beginGradientFill` / `lineGradientStyle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientType {
    Linear,
    Radial,
}

impl GradientType {
    /// Strict parse: only `"linear"` and `"radial"` are accepted; anything
    /// else raises #2008 `"type"`.
    pub fn parse(s: &str) -> Option<Self> {
        match s {
            "linear" => Some(GradientType::Linear),
            "radial" => Some(GradientType::Radial),
            _ => None,
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            GradientType::Linear => "linear",
            GradientType::Radial => "radial",
        }
    }
}

/// Gradient spread methods; lenient (unknown behaves as pad).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SpreadMethod {
    Pad,
    Repeat,
    Reflect,
}

impl SpreadMethod {
    pub fn parse_lenient(s: &str) -> Self {
        match s {
            "repeat" => SpreadMethod::Repeat,
            "reflect" => SpreadMethod::Reflect,
            _ => SpreadMethod::Pad,
        }
    }
}

/// Gradient interpolation methods; lenient (unknown behaves as rgb).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InterpolationMethod {
    Rgb,
    LinearRgb,
}

impl InterpolationMethod {
    pub fn parse_lenient(s: &str) -> Self {
        match s {
            "linearRGB" => InterpolationMethod::LinearRgb,
            _ => InterpolationMethod::Rgb,
        }
    }
}

/// The resolved gradient flavour: a RADIAL gradient with a non-zero focal
/// point becomes a focal gradient (the reference's match arm order); LINEAR
/// gradients stay linear regardless of the focal point.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientFillKind {
    Linear,
    Radial,
    Focal,
}

impl GradientFillKind {
    pub fn select(gradient_type: GradientType, focal_point: f64) -> Self {
        match gradient_type {
            GradientType::Linear => GradientFillKind::Linear,
            GradientType::Radial if focal_point == 0.0 => GradientFillKind::Radial,
            _ => GradientFillKind::Focal,
        }
    }
}

// ---------------------------------------------------------------------------
// Minimal geom/bitmap handles
// ---------------------------------------------------------------------------

/// Reduced `flash.geom.Matrix` (the drawing APIs only carry it opaquely).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Matrix2D {
    pub a: f64,
    pub b: f64,
    pub c: f64,
    pub d: f64,
    pub tx: f64,
    pub ty: f64,
}

impl Matrix2D {
    pub fn identity() -> Self {
        Matrix2D {
            a: 1.0,
            b: 0.0,
            c: 0.0,
            d: 1.0,
            tx: 0.0,
            ty: 0.0,
        }
    }
}

impl Default for Matrix2D {
    fn default() -> Self {
        Matrix2D::identity()
    }
}

/// Opaque `flash.display.BitmapData` handle (host maps AVM2 bitmaps).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BitmapDataRef {
    pub width: u32,
    pub height: u32,
}

// ---------------------------------------------------------------------------
// Neutral argument model + coercions
// ---------------------------------------------------------------------------

/// A neutral call argument. The host maps AVM2 values onto this before
/// calling the recorder; `Seq` covers both AS3 `Array` and `Vector.*`,
/// `Data` covers `IGraphicsData` instances.
#[derive(Clone, Debug)]
pub enum GArg {
    Number(f64),
    Bool(bool),
    Str(String),
    Null,
    Undefined,
    /// Array / Vector (numeric data vectors, color arrays, data vectors...).
    Seq(Vec<GArg>),
    /// An `IGraphicsData` instance.
    Data(GData),
    /// A `BitmapData` (or null when `None`).
    Bitmap(Option<BitmapDataRef>),
    /// A `Matrix` (or null/absent when `None`).
    Matrix(Option<Matrix2D>),
    /// Any other object; coerces to NaN/0/false depending on the target.
    Other,
}

impl GArg {
    /// AS3 `Number(...)` coercion of one argument; absent arguments should
    /// use the [`arg_number`] default instead.
    pub fn to_number(&self) -> f64 {
        match self {
            GArg::Number(f) => *f,
            GArg::Bool(b) => {
                if *b {
                    1.0
                } else {
                    0.0
                }
            }
            GArg::Null => 0.0,
            GArg::Undefined => f64::NAN,
            GArg::Str(s) => as3_string_to_number(s),
            GArg::Seq(_) | GArg::Data(_) | GArg::Bitmap(_) | GArg::Matrix(_) | GArg::Other => {
                f64::NAN
            }
        }
    }

    /// AVM2 `coerce_to_u32` (used for colors and gradient ratios): ECMA
    /// ToUint32 — non-finite values become 0, everything else wraps modulo
    /// 2^32 (so -1 becomes 0xFFFFFFFF).
    pub fn to_u32(&self) -> u32 {
        match self {
            GArg::Number(f) => f64_to_wrapping_u32(*f),
            GArg::Bool(b) => *b as u32,
            GArg::Null | GArg::Undefined => 0,
            GArg::Str(s) => f64_to_wrapping_u32(as3_string_to_number(s)),
            _ => 0,
        }
    }

    /// AVM2 `coerce_to_i32` (ToInt32 wrapping).
    pub fn to_i32(&self) -> i32 {
        match self {
            GArg::Number(f) => f64_to_wrapping_u32(*f) as i32,
            GArg::Bool(b) => *b as i32,
            GArg::Null | GArg::Undefined => 0,
            GArg::Str(s) => f64_to_wrapping_u32(as3_string_to_number(s)) as i32,
            _ => 0,
        }
    }

    /// AVM2 `coerce_to_boolean`.
    pub fn to_bool(&self) -> bool {
        match self {
            GArg::Bool(b) => *b,
            GArg::Number(f) => *f != 0.0,
            GArg::Str(s) => !s.is_empty() && s != "false" && s != "0",
            GArg::Null | GArg::Undefined => false,
            _ => true,
        }
    }

    /// AVM2 `coerce_to_string`.
    pub fn to_string(&self) -> String {
        match self {
            GArg::Str(s) => s.clone(),
            GArg::Number(f) => format_number(*f),
            GArg::Bool(b) => if *b { "true" } else { "false" }.to_string(),
            GArg::Null => "null".to_string(),
            GArg::Undefined => "undefined".to_string(),
            _ => "[object Object]".to_string(),
        }
    }

    /// If this argument is a numeric sequence, map its elements to numbers.
    pub fn as_number_seq(&self) -> Option<Vec<f64>> {
        match self {
            GArg::Seq(items) => Some(items.iter().map(|a| a.to_number()).collect()),
            _ => None,
        }
    }

    /// If this argument is a numeric sequence, map its elements to i32.
    pub fn as_i32_seq(&self) -> Option<Vec<i32>> {
        match self {
            GArg::Seq(items) => Some(items.iter().map(|a| a.to_i32()).collect()),
            _ => None,
        }
    }
}

/// ECMA ToUint32, mirroring the reference `f64_to_wrapping_u32`.
fn f64_to_wrapping_u32(n: f64) -> u32 {
    if !n.is_finite() {
        0
    } else {
        n.trunc().rem_euclid(4294967296.0) as u32
    }
}

/// `args.get_f64(i)` with the AS3 signature default.
pub fn arg_number(args: &[GArg], i: usize, default: f64) -> f64 {
    match args.get(i) {
        Some(a) => a.to_number(),
        None => default,
    }
}

/// `args.get_u32(i)` with default 0.
pub fn arg_u32(args: &[GArg], i: usize) -> u32 {
    args.get(i).map(|a| a.to_u32()).unwrap_or(0)
}

/// `args.get_bool(i)` with the given default.
pub fn arg_bool(args: &[GArg], i: usize, default: bool) -> bool {
    match args.get(i) {
        Some(a) => a.to_bool(),
        None => default,
    }
}

/// `args.get_string(i)` with default `""` when absent.
pub fn arg_string(args: &[GArg], i: usize) -> String {
    match args.get(i) {
        Some(a) => a.to_string(),
        None => String::new(),
    }
}

/// `args.try_get_object(i)`-style optional argument: `None` for absent,
/// `Null`, or `Undefined`.
pub fn arg_optional<'a>(args: &'a [GArg], i: usize) -> Option<&'a GArg> {
    match args.get(i) {
        Some(GArg::Null) | Some(GArg::Undefined) | None => None,
        Some(a) => Some(a),
    }
}

/// Optional-object coercion used by `handle_solid_fill`
/// (`coerce_to_number().unwrap_or(1.0)` / `coerce_to_u32().unwrap_or(0)`).
pub fn arg_optional_number(args: &[GArg], i: usize, default: f64) -> f64 {
    match arg_optional(args, i) {
        Some(a) => a.to_number(),
        None => default,
    }
}

/// Minimal AS3 `Number(string)` grammar: trimmed whitespace, optional sign,
/// decimal or `0x` hexadecimal, optional exponent, plus the `Infinity`/`NaN`
/// literals. Anything else is NaN.
pub fn as3_string_to_number(s: &str) -> f64 {
    let t = s.trim_matches(|c: char| c.is_whitespace());
    if t.is_empty() {
        return 0.0;
    }
    match t {
        "Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        "NaN" => return f64::NAN,
        _ => {}
    }
    let (sign, rest) = if let Some(r) = t.strip_prefix('-') {
        (-1.0, r)
    } else if let Some(r) = t.strip_prefix('+') {
        (1.0, r)
    } else {
        (1.0, t)
    };
    // Hexadecimal integers.
    if let Some(hex) = rest
        .strip_prefix("0x")
        .or_else(|| rest.strip_prefix("0X"))
    {
        if hex.is_empty() || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
            return f64::NAN;
        }
        let mut v: f64 = 0.0;
        for c in hex.chars() {
            v = v * 16.0 + c.to_digit(16).unwrap_or(0) as f64;
        }
        return sign * v;
    }
    // Decimal with optional fraction and exponent.
    let bytes: Vec<char> = rest.chars().collect();
    let mut i = 0;
    let mut int_part: f64 = 0.0;
    let mut int_digits = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        int_part = int_part * 10.0 + (bytes[i] as u8 - b'0') as f64;
        int_digits += 1;
        i += 1;
    }
    let mut frac_part: f64 = 0.0;
    let mut frac_div: f64 = 1.0;
    if i < bytes.len() && bytes[i] == '.' {
        i += 1;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            frac_div /= 10.0;
            frac_part += (bytes[i] as u8 - b'0') as f64 * frac_div;
            i += 1;
        }
    }
    // No digits at all (".", "e5", "+") is NaN.
    if int_digits == 0 && frac_div == 1.0 {
        return f64::NAN;
    }
    let mut value = int_part + frac_part;
    if i < bytes.len() && (bytes[i] == 'e' || bytes[i] == 'E') {
        i += 1;
        let mut exp_sign = 1.0;
        if i < bytes.len() && bytes[i] == '-' {
            exp_sign = -1.0;
            i += 1;
        } else if i < bytes.len() && bytes[i] == '+' {
            i += 1;
        }
        let mut exp: f64 = 0.0;
        let mut exp_digits = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            exp = exp * 10.0 + (bytes[i] as u8 - b'0') as f64;
            exp_digits += 1;
            i += 1;
        }
        if exp_digits == 0 {
            return f64::NAN;
        }
        value *= 10f64.powf(exp_sign * exp);
    }
    if i != bytes.len() {
        return f64::NAN;
    }
    sign * value
}

/// Number-to-string sufficient for the coercions the drawing APIs observe
/// (`"1"`, `"1.5"`, `"NaN"`, `"Infinity"`, `"-Infinity"`).
fn format_number(f: f64) -> String {
    if f.is_nan() {
        "NaN".to_string()
    } else if f.is_infinite() {
        if f > 0.0 {
            "Infinity".to_string()
        } else {
            "-Infinity".to_string()
        }
    } else {
        // Integral values print without a fraction, like AS3.
        let t = f.trunc();
        if f == t && f.abs() < 1e15 {
            format!("{}", f as i64)
        } else {
            format!("{}", f)
        }
    }
}

/// `(alpha * 255.0) as u8` — the reference folds f64 alphas to u8 with
/// Rust's saturating float-to-int cast.
pub fn fold_alpha(alpha: f64) -> u8 {
    (alpha * 255.0) as u8
}// ---------------------------------------------------------------------------
// IGraphicsData family
// ---------------------------------------------------------------------------

/// One gradient stop.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GradientRecord {
    /// 0..=255.
    pub ratio: u8,
    /// 0xRRGGBB.
    pub color: u32,
    /// The input alpha (folded with [`fold_alpha`] for rendering).
    pub alpha: f64,
}

/// `flash.display.GraphicsSolidFill`.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphicsSolidFill {
    pub color: u32,
    pub alpha: f64,
}

impl GraphicsSolidFill {
    /// `GraphicsSolidFill(color:uint = 0, alpha:Number = 1.0)`.
    pub fn new(color: u32, alpha: f64) -> Self {
        GraphicsSolidFill { color, alpha }
    }
}

/// `flash.display.GraphicsGradientFill`.  Type/spread/interpolation are kept
/// as raw strings because the reference validates them only at draw time.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphicsGradientFill {
    pub gradient_type: String,
    /// Coerced with `to_u32` per element (reference coerces at draw time).
    pub colors: Vec<u32>,
    pub alphas: Option<Vec<f64>>,
    pub ratios: Option<Vec<f64>>,
    pub matrix: Option<Matrix2D>,
    pub spread_method: String,
    pub interpolation_method: String,
    pub focal_point_ratio: f64,
}

impl GraphicsGradientFill {
    /// `GraphicsGradientFill(type = "linear", colors = null, alphas = null,
    /// ratios = null, matrix = null, spreadMethod = "pad",
    /// interpolationMethod = "rgb", focalPointRatio = 0.0)`.
    pub fn new(
        gradient_type: impl Into<String>,
        colors: Vec<u32>,
        alphas: Option<Vec<f64>>,
        ratios: Option<Vec<f64>>,
        matrix: Option<Matrix2D>,
        spread_method: impl Into<String>,
        interpolation_method: impl Into<String>,
        focal_point_ratio: f64,
    ) -> Self {
        GraphicsGradientFill {
            gradient_type: gradient_type.into(),
            colors,
            alphas,
            ratios,
            matrix,
            spread_method: spread_method.into(),
            interpolation_method: interpolation_method.into(),
            focal_point_ratio,
        }
    }

    /// `build_gradient_records`: length = min(colors, alphas?, ratios?);
    /// color = coerce_to_u32; alpha default 1.0; ratio default evenly
    /// spaced `i*255/(length-1)` (guarded to 0 for length <= 1, which would
    /// divide by zero in the reference); explicit ratios clamp to 0..=255.
    pub fn build_records(&self) -> Result<Vec<GradientRecord>, GraphicsError> {
        GradientType::parse(&self.gradient_type)
            .ok_or(GraphicsError::ParameterInvalid2008 { name: "type" })?;
        let mut length = self.colors.len();
        if let Some(a) = &self.alphas {
            length = length.min(a.len());
        }
        if let Some(r) = &self.ratios {
            length = length.min(r.len());
        }
        let mut records = Vec::with_capacity(length);
        for i in 0..length {
            let color = self.colors[i];
            let alpha = match &self.alphas {
                Some(a) => a[i],
                None => 1.0,
            };
            let ratio = match &self.ratios {
                Some(r) => {
                    let v = r[i] as i32;
                    v.clamp(0, 255) as u8
                }
                None => {
                    if length <= 1 {
                        0
                    } else {
                        ((i * 255) / (length - 1)) as u8
                    }
                }
            };
            records.push(GradientRecord {
                ratio,
                color,
                alpha,
            });
        }
        Ok(records)
    }
}

/// `flash.display.GraphicsBitmapFill`.
#[derive(Clone, Debug, PartialEq)]
pub struct GraphicsBitmapFill {
    /// `None` models a null `bitmapData` (raises #2007 "bitmap" at draw).
    pub bitmap_data: Option<BitmapDataRef>,
    pub matrix: Option<Matrix2D>,
    pub repeat: bool,
    pub smooth: bool,
}

impl GraphicsBitmapFill {
    /// `GraphicsBitmapFill(bitmapData = null, matrix = null, repeat = true,
    /// smooth = false)`.
    pub fn new(
        bitmap_data: Option<BitmapDataRef>,
        matrix: Option<Matrix2D>,
        repeat: bool,
        smooth: bool,
    ) -> Self {
        GraphicsBitmapFill {
            bitmap_data,
            matrix,
            repeat,
            smooth,
        }
    }
}

/// `flash.display.GraphicsEndFill` (marker only).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub struct GraphicsEndFill;

/// Resolved stroke state (what `lineStyle`/`GraphicsStroke` produce).
#[derive(Clone, Debug)]
pub struct StrokeState {
    /// Clamped to 0.0..=255.0 (the reference clamps before quantizing).
    pub thickness: f64,
    pub color: u32,
    pub alpha: f64,
    pub pixel_hinting: bool,
    pub scale_mode: LineScaleMode,
    pub caps: CapsStyle,
    pub joints: JointStyle,
    pub miter_limit: f64,
    /// The stroke's fill (set via `lineGradientStyle`/`lineBitmapStyle` or a
    /// `GraphicsStroke.fill`).
    pub fill: Option<GData>,
}

/// `flash.display.GraphicsStroke`.
#[derive(Clone, Debug)]
pub struct GraphicsStroke {
    pub thickness: f64,
    pub pixel_hinting: bool,
    pub scale_mode: String,
    pub caps: String,
    pub joints: String,
    pub miter_limit: f64,
    /// Boxed: `GData::Stroke(GraphicsStroke)` would otherwise be infinitely
    /// recursive.
    pub fill: Option<Box<GData>>,
}

impl GraphicsStroke {
    /// `GraphicsStroke(thickness = NaN, pixelHinting = false,
    /// scaleMode = "normal", caps = "none", joints = "round",
    /// miterLimit = 3.0, fill = null)`.  The caps/joints/scaleMode setters
    /// validate, so invalid values raise #2008 with the exact reference
    /// messages.
    pub fn new(
        thickness: f64,
        pixel_hinting: bool,
        scale_mode: &str,
        caps: &str,
        joints: &str,
        miter_limit: f64,
        fill: Option<Box<GData>>,
    ) -> Result<Self, GraphicsError> {
        if CapsStyle::parse_strict(caps).is_none() {
            return Err(GraphicsError::ParameterInvalid2008 { name: "caps" });
        }
        if JointStyle::parse_strict(joints).is_none() {
            return Err(GraphicsError::ParameterInvalid2008 { name: "joints" });
        }
        if LineScaleMode::parse_strict(scale_mode).is_none() {
            return Err(GraphicsError::ParameterInvalid2008 {
                name: "scaleMode",
            });
        }
        Ok(GraphicsStroke {
            thickness,
            pixel_hinting,
            scale_mode: scale_mode.to_string(),
            caps: caps.to_string(),
            joints: joints.to_string(),
            miter_limit,
            fill,
        })
    }

    /// Resolve into a [`StrokeState`]; NaN thickness means "no stroke".
    pub fn resolve(&self) -> Result<Option<StrokeState>, GraphicsError> {
        if self.thickness.is_nan() {
            return Ok(None);
        }
        // Setters already validated; lenient parse is a safety net for
        // host-constructed raw strings.
        Ok(Some(StrokeState {
            thickness: self.thickness.clamp(0.0, 255.0),
            color: 0,
            alpha: 1.0,
            pixel_hinting: self.pixel_hinting,
            scale_mode: LineScaleMode::parse_lenient(&self.scale_mode),
            caps: CapsStyle::parse_lenient(Some(&self.caps)),
            joints: JointStyle::parse_lenient(Some(&self.joints)),
            miter_limit: self.miter_limit,
            fill: self.fill.as_deref().cloned(),
        }))
    }
}

/// `flash.display.GraphicsPath`.  Winding is validated by the constructor
/// (and re-validated when drawn, because hosts can mutate the raw fields).
#[derive(Clone, Debug)]
pub struct GraphicsPath {
    pub commands: Option<Vec<i32>>,
    pub data: Option<Vec<f64>>,
    pub winding: String,
}

impl GraphicsPath {
    /// `GraphicsPath(commands = null, data = null, winding = "evenOdd")`;
    /// invalid winding raises #2008 "winding".
    pub fn new(commands: Option<Vec<i32>>, data: Option<Vec<f64>>, winding: &str) -> Result<Self, GraphicsError> {
        if PathWinding::parse(winding).is_none() {
            return Err(GraphicsError::ParameterInvalid2008 { name: "winding" });
        }
        Ok(GraphicsPath {
            commands,
            data,
            winding: winding.to_string(),
        })
    }

    fn ensure(&mut self) {
        if self.commands.is_none() {
            self.commands = Some(Vec::new());
        }
        if self.data.is_none() {
            self.data = Some(Vec::new());
        }
    }

    pub fn move_to(&mut self, x: f64, y: f64) {
        self.ensure();
        self.commands.as_mut().unwrap().push(graphics_path_command::MOVE_TO);
        self.data.as_mut().unwrap().extend_from_slice(&[x, y]);
    }

    pub fn line_to(&mut self, x: f64, y: f64) {
        self.ensure();
        self.commands.as_mut().unwrap().push(graphics_path_command::LINE_TO);
        self.data.as_mut().unwrap().extend_from_slice(&[x, y]);
    }

    pub fn curve_to(&mut self, control_x: f64, control_y: f64, anchor_x: f64, anchor_y: f64) {
        self.ensure();
        self.commands
            .as_mut()
            .unwrap()
            .push(graphics_path_command::CURVE_TO);
        self.data
            .as_mut()
            .unwrap()
            .extend_from_slice(&[control_x, control_y, anchor_x, anchor_y]);
    }

    pub fn cubic_curve_to(
        &mut self,
        c1x: f64,
        c1y: f64,
        c2x: f64,
        c2y: f64,
        anchor_x: f64,
        anchor_y: f64,
    ) {
        self.ensure();
        self.commands
            .as_mut()
            .unwrap()
            .push(graphics_path_command::CUBIC_CURVE_TO);
        self.data
            .as_mut()
            .unwrap()
            .extend_from_slice(&[c1x, c1y, c2x, c2y, anchor_x, anchor_y]);
    }

    /// `wideMoveTo`: pushes `0, 0, x, y` — the first two values are ignored
    /// when consuming (they only pad the data to curveTo width).
    pub fn wide_move_to(&mut self, x: f64, y: f64) {
        self.ensure();
        self.commands
            .as_mut()
            .unwrap()
            .push(graphics_path_command::WIDE_MOVE_TO);
        self.data
            .as_mut()
            .unwrap()
            .extend_from_slice(&[0.0, 0.0, x, y]);
    }

    /// `wideLineTo`: pushes `0, 0, x, y` (see [`GraphicsPath::wide_move_to`]).
    pub fn wide_line_to(&mut self, x: f64, y: f64) {
        self.ensure();
        self.commands
            .as_mut()
            .unwrap()
            .push(graphics_path_command::WIDE_LINE_TO);
        self.data
            .as_mut()
            .unwrap()
            .extend_from_slice(&[0.0, 0.0, x, y]);
    }
}

/// `flash.display.GraphicsTrianglePath`.
#[derive(Clone, Debug)]
pub struct GraphicsTrianglePath {
    pub vertices: Option<Vec<f64>>,
    pub indices: Option<Vec<i32>>,
    pub uvt_data: Option<Vec<f64>>,
    pub culling: String,
}

impl GraphicsTrianglePath {
    /// `GraphicsTrianglePath(vertices = null, indices = null, uvtData = null,
    /// culling = "none")`; invalid culling raises #2008 "culling".
    pub fn new(
        vertices: Option<Vec<f64>>,
        indices: Option<Vec<i32>>,
        uvt_data: Option<Vec<f64>>,
        culling: &str,
    ) -> Result<Self, GraphicsError> {
        if TriangleCulling::parse(culling).is_none() {
            return Err(GraphicsError::ParameterInvalid2008 { name: "culling" });
        }
        Ok(GraphicsTrianglePath {
            vertices,
            indices,
            uvt_data,
            culling: culling.to_string(),
        })
    }
}

/// Any `IGraphicsData` instance.
#[derive(Clone, Debug)]
pub enum GData {
    SolidFill(GraphicsSolidFill),
    GradientFill(GraphicsGradientFill),
    BitmapFill(GraphicsBitmapFill),
    EndFill(GraphicsEndFill),
    Stroke(GraphicsStroke),
    Path(GraphicsPath),
    TrianglePath(GraphicsTrianglePath),
}

// ---------------------------------------------------------------------------
// Recorded draw commands + geometry helpers
// ---------------------------------------------------------------------------

/// One recorded path command (pixel coordinates).
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DrawCommand {
    MoveTo { x: f64, y: f64 },
    LineTo { x: f64, y: f64 },
    QuadraticCurveTo {
        control_x: f64,
        control_y: f64,
        anchor_x: f64,
        anchor_y: f64,
    },
    CubicCurveTo {
        control_a_x: f64,
        control_a_y: f64,
        control_b_x: f64,
        control_b_y: f64,
        anchor_x: f64,
        anchor_y: f64,
    },
}

impl DrawCommand {
    /// All points a command references (anchors + control points).
    pub fn points(&self) -> Vec<(f64, f64)> {
        match *self {
            DrawCommand::MoveTo { x, y } | DrawCommand::LineTo { x, y } => vec![(x, y)],
            DrawCommand::QuadraticCurveTo {
                control_x,
                control_y,
                anchor_x,
                anchor_y,
            } => vec![(control_x, control_y), (anchor_x, anchor_y)],
            DrawCommand::CubicCurveTo {
                control_a_x,
                control_a_y,
                control_b_x,
                control_b_y,
                anchor_x,
                anchor_y,
            } => vec![
                (control_a_x, control_a_y),
                (control_b_x, control_b_y),
                (anchor_x, anchor_y),
            ],
        }
    }

    /// The command's end point (the next command starts here).
    pub fn end_point(&self) -> (f64, f64) {
        match *self {
            DrawCommand::MoveTo { x, y }
            | DrawCommand::LineTo { x, y }
            | DrawCommand::QuadraticCurveTo {
                anchor_x: x,
                anchor_y: y,
                ..
            }
            | DrawCommand::CubicCurveTo {
                anchor_x: x,
                anchor_y: y,
                ..
            } => (x, y),
        }
    }
}

/// An axis-aligned bounding box.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bounds {
    pub min_x: f64,
    pub min_y: f64,
    pub max_x: f64,
    pub max_y: f64,
}

// ---------------------------------------------------------------------------
// The Graphics recorder
// ---------------------------------------------------------------------------

/// Five quadratic Bezier control points approximating a quarter of the unit
/// circle, counter-clockwise from 0 to 90 degrees (transcribed verbatim from
/// the reference `UNIT_CIRCLE_POINTS`).
const UNIT_CIRCLE_POINTS: [(f64, f64); 5] = [
    (1.0, 0.0),
    (1.0, 0.41421356237309503),
    (std::f64::consts::FRAC_1_SQRT_2, std::f64::consts::FRAC_1_SQRT_2),
    (0.4142135623730951, 1.0),
    (0.00000000000000006123233995736766, 1.0),
];

/// A model of `flash.display.Graphics`: records draw commands and the current
/// fill/stroke state, with bounding-box and flattening helpers.
#[derive(Clone, Debug, Default)]
pub struct Graphics {
    /// Recorded commands in call order.
    pub commands: Vec<DrawCommand>,
    /// Current fill style (`None` = no fill).
    pub fill: Option<GData>,
    /// Current stroke state (`None` = no stroke).
    pub stroke: Option<StrokeState>,
    /// Fill rule active during `drawPath` processing (reset afterwards).
    pub fill_rule: Option<PathWinding>,
}

