use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Small geometry / coercion helpers
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Point {
    pub x: f64,
    pub y: f64,
}

impl Point {
    pub fn new(x: f64, y: f64) -> Point {
        Point { x, y }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Rect {
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

impl Rect {
    pub fn new(x: f64, y: f64, width: f64, height: f64) -> Rect {
        Rect {
            x,
            y,
            width,
            height,
        }
    }

    /// Integer rect via round-to-even on `x`, `y`, `x + width`
    /// and `y + height` (matching Ruffle's
    /// `get_rectangle_x_y_width_height`).
    pub fn to_int_rect(&self) -> (i32, i32, i32, i32) {
        let x_int = round_to_even(self.x) as i32;
        let y_int = round_to_even(self.y) as i32;
        let x_max = round_to_even(self.x + self.width) as i32;
        let y_max = round_to_even(self.y + self.height) as i32;
        (x_int, y_int, x_max - x_int, y_max - y_int)
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct PixelRegion {
    x_min: i32,
    y_min: i32,
    x_max: i32,
    y_max: i32,
}

impl PixelRegion {
    fn new(x_min: i32, y_min: i32, x_max: i32, y_max: i32) -> PixelRegion {
        PixelRegion {
            x_min,
            y_min,
            x_max,
            y_max,
        }
    }

    fn width(&self) -> usize {
        (self.x_max - self.x_min).max(0) as usize
    }

    fn height(&self) -> usize {
        (self.y_max - self.y_min).max(0) as usize
    }

    fn is_empty(&self) -> bool {
        self.x_min >= self.x_max || self.y_min >= self.y_max
    }

    fn translated(self, dx: i32, dy: i32) -> PixelRegion {
        PixelRegion::new(
            self.x_min.saturating_add(dx),
            self.y_min.saturating_add(dy),
            self.x_max.saturating_add(dx),
            self.y_max.saturating_add(dy),
        )
    }

    fn clamped(self, width: i32, height: i32) -> PixelRegion {
        if self.is_empty() {
            return PixelRegion::default();
        }
        PixelRegion::new(
            self.x_min.clamp(0, width),
            self.y_min.clamp(0, height),
            self.x_max.clamp(0, width),
            self.y_max.clamp(0, height),
        )
    }
}

fn intersect_regions(a: PixelRegion, b: PixelRegion) -> PixelRegion {
    let a_x_min = a.x_min.min(a.x_max);
    let a_y_min = a.y_min.min(a.y_max);
    let b_x_min = b.x_min.min(b.x_max);
    let b_y_min = b.y_min.min(b.y_max);
    let x_min = a_x_min.max(b_x_min).min(a.x_max.min(b.x_max));
    let y_min = a_y_min.max(b_y_min).min(a.y_max.min(b.y_max));
    let x_max = a.x_max.min(b.x_max);
    let y_max = a.y_max.min(b.y_max);
    PixelRegion::new(x_min, y_min, x_max, y_max)
}

/// Equivalent of Ruffle's PixelRegion::clamp_with_intersection. The returned
/// regions are the destination and source overlap respectively.
fn clamp_with_intersection(
    dest_bounds: PixelRegion,
    dest_point: (i32, i32),
    source_bounds: PixelRegion,
    source_point: (i32, i32),
    size: (i32, i32),
) -> (PixelRegion, PixelRegion) {
    let dest_translated = dest_bounds.translated(-dest_point.0, -dest_point.1);
    let source_translated = source_bounds.translated(-source_point.0, -source_point.1);
    let size_region = PixelRegion::new(0, 0, size.0, size.1);
    let intersection = intersect_regions(
        intersect_regions(dest_translated, source_translated),
        size_region,
    );
    if intersection.is_empty() {
        return (PixelRegion::default(), PixelRegion::default());
    }
    let dest = intersection
        .translated(dest_point.0, dest_point.1)
        .clamped(dest_bounds.x_max, dest_bounds.y_max);
    let source = intersection
        .translated(source_point.0, source_point.1)
        .clamped(source_bounds.x_max, source_bounds.y_max);
    (dest, source)
}

pub fn round_to_even(value: f64) -> f64 {
    value.round_ties_even()
}

/// ToUint32 coercion: truncate toward zero, then wrap modulo 2^32.
/// Non-finite values become 0.
pub fn to_u32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    value.trunc().rem_euclid(4294967296.0) as u32
}

/// ToInt32 coercion with the same truncate-then-wrap rule.
pub fn to_i32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    value.trunc().rem_euclid(4294967296.0) as u32 as i32
}

fn clamp_byte(value: f64) -> u32 {
    value.round().clamp(0.0, 255.0) as u32
}

fn convolution_channel(value: f64, clamp: bool) -> u32 {
    if value.is_nan() {
        return 0;
    }
    if clamp {
        if value <= 0.0 {
            0
        } else if value >= 255.0 {
            255
        } else {
            value.round() as u32
        }
    } else if value.is_finite() {
        (value.round() as i64).rem_euclid(256) as u32
    } else {
        0
    }
}

/// Convert a straight 0xAARRGGBB color to the representation used by the
/// bitmap storage. Opaque bitmaps always use alpha 255, irrespective of the
/// alpha bits in the input color.
fn premultiply_argb(pixel: u32, transparent: bool) -> u32 {
    let a = if transparent { (pixel >> 24) & 0xFF } else { 0xFF };
    let r = ((pixel >> 16) & 0xFF) as u32;
    let g = ((pixel >> 8) & 0xFF) as u32;
    let b = pixel & 0xFF;
    let premultiply = |channel: u32| (channel * a + 127) / 255;
    (a << 24)
        | (premultiply(r) << 16)
        | (premultiply(g) << 8)
        | premultiply(b)
}

/// Ruffle's Flash-compatible inverse of premultiply_argb. The table is
/// intentionally not replaced by a floating-point division: Flash's rounding
/// is observable in the bitmap corpus.
const FLASH_PREMUL_FACTOR: [u32; 256] = [
    0, 16678912, 8339456, 5559638, 4169728, 3335783, 2779819, 2386603, 2086230, 1855488,
    1667892, 1518251, 1391151, 1285234, 1193302, 1111928, 1043895, 981113, 927744, 879275,
    834621, 795535, 759126, 726358, 695839, 668183, 642538, 618737, 596651, 576171, 555964,
    538706, 522104, 506319, 490557, 477321, 464038, 451353, 439544, 428244, 417582, 407500,
    397768, 388535, 379630, 371117, 363179, 355235, 348050, 340965, 334052, 327038, 321269,
    315077, 309159, 303586, 298189, 293092, 287981, 283080, 278251, 273892, 269268, 265179,
    261087, 256971, 253160, 249322, 245508, 242164, 238575, 235245, 231859, 228848, 225785,
    222712, 219616, 216827, 213985, 211432, 208835, 206075, 203750, 201196, 198895, 196223,
    194301, 191987, 189686, 187636, 185559, 183426, 181453, 179444, 177638, 175855, 174054,
    171948, 170489, 168695, 166889, 165365, 163519, 162045, 160508, 158970, 157429, 156150,
    154610, 153081, 151803, 150511, 148986, 147709, 146420, 145116, 143868, 142586, 141545,
    140277, 139194, 137957, 136954, 135676, 134652, 133621, 132604, 131577, 130552, 129527,
    128508, 127476, 126451, 125432, 124670, 123645, 122818, 121847, 121082, 120060, 119288,
    118263, 117502, 116720, 115967, 115195, 114424, 113655, 112893, 112125, 111356, 110563,
    109811, 109048, 108287, 107766, 107004, 106236, 105724, 104953, 104434, 103676, 102904,
    102375, 101879, 101119, 100604, 99834, 99321, 98813, 98112, 97533, 97019, 96509, 95994,
    95486, 94713, 94185, 93689, 93179, 92667, 92149, 91643, 91129, 90621, 90068, 89597,
    89342, 88829, 88318, 87804, 87294, 87034, 86523, 85994, 85499, 85245, 84732, 84222,
    83956, 83450, 82937, 82685, 82173, 81840, 81405, 80889, 80638, 80127, 79862, 79354,
    79103, 78590, 78332, 78077, 77565, 77308, 76795, 76541, 76284, 75766, 75518, 75262,
    74748, 74493, 74238, 73691, 73470, 73214, 72959, 72447, 72189, 71935, 71671, 71166,
    70911, 70651, 70399, 70140, 69886, 69615, 69116, 68861, 68603, 68350, 68093, 67839,
    67576, 67326, 67070, 66813, 66556, 66302, 66046, 65791, 65408,
];

fn unpremultiply_argb(pixel: u32) -> u32 {
    let a = (pixel >> 24) & 0xFF;
    let factor = FLASH_PREMUL_FACTOR[a as usize];
    let unmultiply = |channel: u32| ((channel * factor + 0x8000) >> 16) & 0xFF;
    (a << 24)
        | (unmultiply((pixel >> 16) & 0xFF) << 16)
        | (unmultiply((pixel >> 8) & 0xFF) << 8)
        | unmultiply(pixel & 0xFF)
}

/// The alpha-source copy path in Ruffle uses floating-point division and
/// round(), rather than the exact lookup table used by public getters.
fn unpremultiply_argb_alpha_source(pixel: u32) -> u32 {
    let a = (pixel >> 24) & 0xFF;
    let alpha = a as f64 / 255.0;
    let unmultiply = |channel: u32| ((channel as f64 / alpha).round() as u8) as u32;
    (a << 24)
        | (unmultiply((pixel >> 16) & 0xFF) << 16)
        | (unmultiply((pixel >> 8) & 0xFF) << 8)
        | unmultiply(pixel & 0xFF)
}

#[derive(Clone, Debug)]
struct LehmerRng {
    x: u32,
}

impl LehmerRng {
    fn with_seed(seed: u32) -> LehmerRng {
        LehmerRng { x: seed }
    }

    fn random(&mut self) -> u32 {
        self.x = ((self.x as u64 * 16_807) % 2_147_483_647) as u32;
        self.x
    }

    fn random_range(&mut self, low: u8, high: u8) -> u8 {
        let high = high.max(low);
        let range = (high - low) as u32 + 1;
        (low as u32 + self.random() % range) as u8
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum BitmapDataError {
    /// Error #2015: invalid size or disposed BitmapData.
    InvalidBitmapData,
    InvalidChannel(u32),
    InvalidThresholdOperation(u32),
    IndexOutOfBounds,
    InvalidBlendMode(String),
    InvalidPixelSnapping(String),
}

impl fmt::Display for BitmapDataError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BitmapDataError::InvalidBitmapData => {
                write!(f, "Error #2015: Invalid BitmapData.")
            }
            BitmapDataError::InvalidChannel(value) => {
                write!(f, "Error #2004: Invalid channel mask {value}.")
            }
            BitmapDataError::InvalidThresholdOperation(_) => {
                write!(f, "Error #2005: Parameter 0 is of the incorrect type. Should be type Operation.")
            }
            BitmapDataError::IndexOutOfBounds => {
                write!(f, "Error #2006: The supplied index is out of bounds.")
            }
            BitmapDataError::InvalidBlendMode(value) => {
                write!(f, "Error #2004: Invalid blend mode \"{value}\".")
            }
            BitmapDataError::InvalidPixelSnapping(value) => {
                write!(f, "Error #2004: Invalid pixel snapping \"{value}\".")
            }
        }
    }
}

impl std::error::Error for BitmapDataError {}

fn disposed() -> BitmapDataError {
    BitmapDataError::InvalidBitmapData
}

fn check_size(width: u32, height: u32) -> Result<(), BitmapDataError> {
    if width > 8192 || height > 8192 {
        Err(BitmapDataError::InvalidBitmapData)
    } else {
        Ok(())
    }
}

// ---------------------------------------------------------------------------
// Channel / blend / hit-test / filter enums
// ---------------------------------------------------------------------------

/// `flash.display.BitmapDataChannel` constants.
pub mod BitmapDataChannel {
    pub const RED: u32 = 1;
    pub const GREEN: u32 = 2;
    pub const BLUE: u32 = 4;
    pub const ALPHA: u32 = 8;
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BlendMode {
    Normal,
    Layer,
    Alpha,
    Erase,
    Multiply,
    Screen,
    Darken,
    Lighten,
    Difference,
    Add,
    Subtract,
    Invert,
    Overlay,
    HardLight,
    Over,
    Source,
    Destination,
    DestinationOver,
    DestinationOut,
    SourceOver,
    SourceAtop,
    DestinationAtop,
    Xor,
    EraseOnTop,
    MultiplyOnTop,
    ScreenOnTop,
    AddOnTop,
    SubtractOnTop,
}

impl BlendMode {
    pub fn parse(value: &str) -> Result<BlendMode, BitmapDataError> {
        Ok(match value {
            "normal" => BlendMode::Normal,
            "layer" => BlendMode::Layer,
            "alpha" => BlendMode::Alpha,
            "erase" => BlendMode::Erase,
            "multiply" => BlendMode::Multiply,
            "screen" => BlendMode::Screen,
            "darken" => BlendMode::Darken,
            "lighten" => BlendMode::Lighten,
            "difference" => BlendMode::Difference,
            "add" => BlendMode::Add,
            "subtract" => BlendMode::Subtract,
            "invert" => BlendMode::Invert,
            "overlay" => BlendMode::Overlay,
            "hardlight" => BlendMode::HardLight,
            "over" => BlendMode::Over,
            "source" => BlendMode::Source,
            "destination" => BlendMode::Destination,
            "destination-over" => BlendMode::DestinationOver,
            "destination-out" => BlendMode::DestinationOut,
            "source-over" => BlendMode::SourceOver,
            "source-atop" => BlendMode::SourceAtop,
            "destination-atop" => BlendMode::DestinationAtop,
            "xor" => BlendMode::Xor,
            "erase-on-top" => BlendMode::EraseOnTop,
            "multiply-on-top" => BlendMode::MultiplyOnTop,
            "screen-on-top" => BlendMode::ScreenOnTop,
            "add-on-top" => BlendMode::AddOnTop,
            "subtract-on-top" => BlendMode::SubtractOnTop,
            other => {
                return Err(BitmapDataError::InvalidBlendMode(other.to_string()));
            }
        })
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            BlendMode::Normal => "normal",
            BlendMode::Layer => "layer",
            BlendMode::Alpha => "alpha",
            BlendMode::Erase => "erase",
            BlendMode::Multiply => "multiply",
            BlendMode::Screen => "screen",
            BlendMode::Darken => "darken",
            BlendMode::Lighten => "lighten",
            BlendMode::Difference => "difference",
            BlendMode::Add => "add",
            BlendMode::Subtract => "subtract",
            BlendMode::Invert => "invert",
            BlendMode::Overlay => "overlay",
            BlendMode::HardLight => "hardlight",
            BlendMode::Over => "over",
            BlendMode::Source => "source",
            BlendMode::Destination => "destination",
            BlendMode::DestinationOver => "destination-over",
            BlendMode::DestinationOut => "destination-out",
            BlendMode::SourceOver => "source-over",
            BlendMode::SourceAtop => "source-atop",
            BlendMode::DestinationAtop => "destination-atop",
            BlendMode::Xor => "xor",
            BlendMode::EraseOnTop => "erase-on-top",
            BlendMode::MultiplyOnTop => "multiply-on-top",
            BlendMode::ScreenOnTop => "screen-on-top",
            BlendMode::AddOnTop => "add-on-top",
            BlendMode::SubtractOnTop => "subtract-on-top",
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HitTestType {
    Bitmap,
    Text,
}

impl HitTestType {
    pub fn parse(value: &str) -> Option<HitTestType> {
        match value {
            "bitmap" => Some(HitTestType::Bitmap),
            "text" => Some(HitTestType::Text),
            _ => None,
        }
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            HitTestType::Bitmap => "bitmap",
            HitTestType::Text => "text",
        }
    }
}

/// `flash.display.BitmapFilter` quality for `drawWithQuality`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Smoothness {
    Low,
    Medium,
    High,
}

impl Smoothness {
    pub fn parse(value: &str) -> Option<Smoothness> {
        match value {
            "low" => Some(Smoothness::Low),
            "medium" => Some(Smoothness::Medium),
            "high" => Some(Smoothness::High),
            _ => None,
        }
    }
}

/// `ThresholdOperation` constants (flash.display values).
pub mod ThresholdOperation {
    pub const EQUALS: u32 = 0;
    pub const NOT_EQUALS: u32 = 1;
    pub const LESS_THAN: u32 = 2;
    pub const LESS_EQUALS: u32 = 3;
    pub const GREATER_THAN: u32 = 4;
    pub const GREATER_EQUALS: u32 = 5;
    pub const ADD: u32 = 6;
    pub const SUBTRACT: u32 = 7;
    pub const MULTIPLY: u32 = 8;
    pub const DIVIDE: u32 = 9;
    pub const LIGHTEN: u32 = 10;
    pub const DARKEN: u32 = 11;
    pub const DIFFERENCE: u32 = 12;
    pub const AVERAGE: u32 = 13;
    pub const ADD_MODULO: u32 = 14;
    pub const SUBTRACT_MODULO: u32 = 15;
    pub const MINIMUM: u32 = 16;
    pub const MAXIMUM: u32 = 17;
}

/// `PerlinNoiseDirection` constants.
pub mod PerlinNoiseDirection {
    pub const X_AXIS: u32 = 0;
    pub const Y_AXIS: u32 = 1;
    pub const DIAGONAL: u32 = 2;
}

/// `PixelSnapping` constants.
pub mod pixel_snapping {
    pub const AUTO: &str = "auto";
    pub const ALWAYS: &str = "always";
    pub const NEVER: &str = "never";
}

/// `BitmapEncoding` constants.
pub mod BitmapEncoding {
    pub const JPEG: &str = "jpeg";
    pub const PNG: &str = "png";
}

/// `BitmapEncodingColorSpace` constants.
pub mod BitmapEncodingColorSpace {
    pub const RGB: &str = "rgb";
    pub const CMYK: &str = "cmyk";
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PixelSnapping {
    Auto,
    Always,
    Never,
}

impl PixelSnapping {
    pub fn parse(value: &str) -> Result<PixelSnapping, BitmapDataError> {
        Ok(match value {
            pixel_snapping::AUTO => PixelSnapping::Auto,
            pixel_snapping::ALWAYS => PixelSnapping::Always,
            pixel_snapping::NEVER => PixelSnapping::Never,
            other => {
                return Err(BitmapDataError::InvalidPixelSnapping(other.to_string()));
            }
        })
    }

    pub fn as_str(&self) -> &'static str {
        match self {
            PixelSnapping::Auto => pixel_snapping::AUTO,
            PixelSnapping::Always => pixel_snapping::ALWAYS,
            PixelSnapping::Never => pixel_snapping::NEVER,
        }
    }
}

/// Parameter model for `flash.geom.ColorTransform`, local to
/// this module so the file stays standalone.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct ColorTransformParams {
    pub red_multiplier: f64,
    pub green_multiplier: f64,
    pub blue_multiplier: f64,
    pub alpha_multiplier: f64,
    pub red_offset: f64,
    pub green_offset: f64,
    pub blue_offset: f64,
    pub alpha_offset: f64,
}

fn fixed8_from_f64(value: f64) -> i16 {
    if value.is_nan() {
        0
    } else {
        (value * 256.0) as i16
    }
}

fn fixed_offset_from_f64(value: f64) -> i16 {
    if value.is_nan() { 0 } else { value as i16 }
}

fn color_transform_channel(channel: u32, multiplier: f64, offset: f64) -> u32 {
    let fixed = fixed8_from_f64(multiplier);
    let product = ((fixed as i32 * channel as i32) >> 8) as i16;
    product
        .saturating_add(fixed_offset_from_f64(offset))
        .clamp(0, 255) as u32
}

impl ColorTransformParams {
    pub fn new(
        red_multiplier: f64,
        green_multiplier: f64,
        blue_multiplier: f64,
        alpha_multiplier: f64,
        red_offset: f64,
        green_offset: f64,
        blue_offset: f64,
        alpha_offset: f64,
    ) -> ColorTransformParams {
        ColorTransformParams {
            red_multiplier,
            green_multiplier,
            blue_multiplier,
            alpha_multiplier,
            red_offset,
            green_offset,
            blue_offset,
            alpha_offset,
        }
    }

    pub fn identity() -> ColorTransformParams {
        ColorTransformParams {
            red_multiplier: 1.0,
            green_multiplier: 1.0,
            blue_multiplier: 1.0,
            alpha_multiplier: 1.0,
            red_offset: 0.0,
            green_offset: 0.0,
            blue_offset: 0.0,
            alpha_offset: 0.0,
        }
    }

    /// Apply Ruffle's Fixed8 color-transform arithmetic to a straight
    /// ARGB pixel. Fixed8 multiplication truncates rather than rounding;
    /// fully transparent pixels are left untouched.
    pub fn apply(&self, pixel: u32) -> u32 {
        let a = (pixel >> 24) & 0xFF;
        if a == 0 {
            return pixel;
        }
        let r = (pixel >> 16) & 0xFF;
        let g = (pixel >> 8) & 0xFF;
        let b = pixel & 0xFF;
        (color_transform_channel(a, self.alpha_multiplier, self.alpha_offset) << 24)
            | (color_transform_channel(r, self.red_multiplier, self.red_offset) << 16)
            | (color_transform_channel(g, self.green_multiplier, self.green_offset) << 8)
            | color_transform_channel(b, self.blue_multiplier, self.blue_offset)
    }
}

/// A filter for `apply_filter`: colour matrix or blur. Anything
/// else is treated as an identity no-op by the caller.
#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    ColorMatrix([f32; 20]),
    Blur {
        blur_x: f64,
        blur_y: f64,
        quality: i32,
    },
}

/// Parameters for a CPU convolution filter. Missing matrix entries are
/// treated as zero, matching ConvolutionFilter's padded-matrix behavior.
#[derive(Clone, Debug, PartialEq)]
pub struct ConvolutionFilterParams {
    pub matrix_x: i32,
    pub matrix_y: i32,
    pub matrix: Vec<f64>,
    pub divisor: f64,
    pub bias: f64,
    pub preserve_alpha: bool,
    pub clamp: bool,
    pub color: u32,
    pub alpha: f64,
}

/// Alias using the AS3 filter name.
pub type ConvolutionFilter = ConvolutionFilterParams;

impl ConvolutionFilterParams {
    pub fn new(
        matrix_x: i32,
        matrix_y: i32,
        matrix: Vec<f64>,
        divisor: f64,
        bias: f64,
    ) -> ConvolutionFilterParams {
        ConvolutionFilterParams {
            matrix_x,
            matrix_y,
            matrix,
            divisor,
            bias,
            preserve_alpha: true,
            clamp: true,
            color: 0,
            alpha: 0.0,
        }
    }

    pub fn identity() -> ConvolutionFilterParams {
        ConvolutionFilterParams::new(1, 1, vec![1.0], 1.0, 0.0)
    }
}

impl Default for ConvolutionFilterParams {
    fn default() -> ConvolutionFilterParams {
        ConvolutionFilterParams {
            matrix_x: 0,
            matrix_y: 0,
            matrix: Vec::new(),
            divisor: 1.0,
            bias: 0.0,
            preserve_alpha: true,
            clamp: true,
            color: 0,
            alpha: 0.0,
        }
    }
}

// ---------------------------------------------------------------------------
// BitmapData
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct BitmapData {
    width: u32,
    height: u32,
    transparent: bool,
    pixels: Vec<u32>,
    locked: bool,
    disposed: bool,
    // VM value clones retain identity so self-copy operations can be
    // distinguished from independent BitmapData clones.
    identity: Rc<()>,
}

