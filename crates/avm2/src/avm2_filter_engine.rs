//! Clean-room, std-only CPU pixel filter engine for AS3
//! `flash.filters.BitmapFilter` types, operating on
//! premultiplied 32-bit ARGB buffers (`width`, `height`,
//! `Vec<u32>`), matching Flash/Ruffle semantics where the
//! corpus pins behaviour down.
//!
//! Notes:
//! * `BlurFilter` uses a separable box blur with
//!   quality-dependent passes (1/2/3) approximating Flash's
//!   Gaussian; edges clamp.
//! * `ConvolutionFilter` defaults the divisor to the matrix
//!   sum (or 1 when the sum is 0); with `clamp` off, pixels
//!   outside the source use `color`/`alpha`.
//! * Shadow/glow/bevel filters build an alpha height field,
//!   blur it, and composite highlight/shadow ramps.
//! * `DisplacementMapFilter` samples the map at
//!   `(x - mapPoint.x, y - mapPoint.y)`, maps the chosen
//!   channel through `(value / 255.0) * 2.0 - 1.0`, and
//!   displaces by `value * scale` (default scale 128).
//! * `ShaderFilter` is a hook: a host-supplied closure applied
//!   to the buffer.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_filter_engine.rs`.

use std::fmt;
use std::rc::Rc;

// ---------------------------------------------------------------------------
// Constants
// ---------------------------------------------------------------------------

pub mod bitmap_filter_quality {
    pub const LOW: i32 = 1;
    pub const MEDIUM: i32 = 2;
    pub const HIGH: i32 = 3;
}

pub mod bitmap_filter_type {
    pub const INNER: &str = "inner";
    pub const OUTER: &str = "outer";
}

pub mod displacement_map_filter_mode {
    pub const WRAP: &str = "wrap";
    pub const CLAMP: &str = "clamp";
}

pub mod displacement_map_filter_component {
    pub const RED: i32 = 0;
    pub const GREEN: i32 = 1;
    pub const BLUE: i32 = 2;
    pub const ALPHA: i32 = 3;
}

// ---------------------------------------------------------------------------
// Pixel buffer
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct PixelBuffer {
    pub width: u32,
    pub height: u32,
    /// Premultiplied ARGB pixels, row-major.
    pub pixels: Vec<u32>,
}

impl PixelBuffer {
    pub fn new(width: u32, height: u32) -> Result<PixelBuffer, FilterError> {
        if width == 0 || height == 0 {
            return Err(FilterError::InvalidParameter("buffer dimensions must be > 0"));
        }
        Ok(PixelBuffer {
            width,
            height,
            pixels: vec![0; (width * height) as usize],
        })
    }

    pub fn filled(width: u32, height: u32, pixel: u32) -> Result<PixelBuffer, FilterError> {
        let mut buffer = PixelBuffer::new(width, height)?;
        buffer.pixels.fill(pixel);
        Ok(buffer)
    }

    pub fn from_bgra_bytes(width: u32, height: u32, bytes: &[u8]) -> Result<PixelBuffer, FilterError> {
        if bytes.len() != (width * height * 4) as usize {
            return Err(FilterError::WrongType {
                parameter: "data".to_string(),
                expected: format!("{} bytes, got {}", width * height * 4, bytes.len()),
            });
        }
        let mut pixels = Vec::with_capacity((width * height) as usize);
        for chunk in bytes.chunks_exact(4) {
            pixels.push(
                ((chunk[3] as u32) << 24)
                    | ((chunk[2] as u32) << 16)
                    | ((chunk[1] as u32) << 8)
                    | chunk[0] as u32,
            );
        }
        Ok(PixelBuffer {
            width,
            height,
            pixels,
        })
    }

    pub fn to_bgra_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.pixels.len() * 4);
        for pixel in &self.pixels {
            bytes.push((pixel & 0xFF) as u8);
            bytes.push(((pixel >> 8) & 0xFF) as u8);
            bytes.push(((pixel >> 16) & 0xFF) as u8);
            bytes.push(((pixel >> 24) & 0xFF) as u8);
        }
        bytes
    }

    pub fn get(&self, x: u32, y: u32) -> Result<u32, FilterError> {
        if x >= self.width || y >= self.height {
            return Err(FilterError::IndexOutOfBounds(format!(
                "pixel ({x}, {y}) outside {}x{} buffer",
                self.width, self.height
            )));
        }
        Ok(self.pixels[(y * self.width + x) as usize])
    }

    pub fn set(&mut self, x: u32, y: u32, pixel: u32) -> Result<(), FilterError> {
        if x >= self.width || y >= self.height {
            return Err(FilterError::IndexOutOfBounds(format!(
                "pixel ({x}, {y}) outside {}x{} buffer",
                self.width, self.height
            )));
        }
        self.pixels[(y * self.width + x) as usize] = pixel;
        Ok(())
    }

    fn get_unchecked(&self, x: i32, y: i32) -> u32 {
        if x < 0 || y < 0 || x as u32 >= self.width || y as u32 >= self.height {
            return 0;
        }
        self.pixels[(y as u32 * self.width + x as u32) as usize]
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
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterError {
    InvalidParameter(&'static str),
    WrongType {
        parameter: String,
        expected: String,
    },
    IndexOutOfBounds(String),
}

impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FilterError::InvalidParameter(detail) => {
                write!(f, "Error #2004: One of the parameters is invalid. ({detail})")
            }
            FilterError::WrongType { parameter, expected } => {
                write!(
                    f,
                    "Error #2005: Parameter {parameter} is of the incorrect type. Should be type {expected}."
                )
            }
            FilterError::IndexOutOfBounds(detail) => {
                write!(f, "Error #2006: The supplied index is out of bounds. ({detail})")
            }
        }
    }
}

impl std::error::Error for FilterError {}

fn clamp_byte(value: f32) -> u8 {
    value.round().clamp(0.0, 255.0) as u8
}

fn clamp_f32(value: f32, min: f32, max: f32) -> f32 {
    value.clamp(min, max)
}

fn clamp_blur(value: f32) -> f32 {
    value.clamp(0.0, 255.0)
}

fn clamp_quality(value: i32) -> i32 {
    value.clamp(bitmap_filter_quality::LOW, bitmap_filter_quality::HIGH)
}

fn clamp_alpha(value: f32) -> f32 {
    value.clamp(0.0, 1.0)
}

fn clamp_strength(value: f32) -> f32 {
    value.clamp(0.0, 255.0)
}

fn channels(pixel: u32) -> [f32; 4] {
    [
        ((pixel >> 16) & 0xFF) as f32,
        ((pixel >> 8) & 0xFF) as f32,
        (pixel & 0xFF) as f32,
        ((pixel >> 24) & 0xFF) as f32,
    ]
}

fn pack(channels: [f32; 4]) -> u32 {
    ((clamp_byte(channels[3]) as u32) << 24)
        | ((clamp_byte(channels[0]) as u32) << 16)
        | ((clamp_byte(channels[1]) as u32) << 8)
        | clamp_byte(channels[2]) as u32
}

// ---------------------------------------------------------------------------
// Filter parameter structs
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, PartialEq)]
pub struct ColorMatrixFilter {
    /// 5x4 matrix, row-major: 20 values.
    pub matrix: [f32; 20],
}

impl ColorMatrixFilter {
    pub fn new(matrix: &[f32]) -> Result<ColorMatrixFilter, FilterError> {
        if matrix.len() != 20 {
            return Err(FilterError::WrongType {
                parameter: "matrix".to_string(),
                expected: "20 values".to_string(),
            });
        }
        let mut array = [0.0f32; 20];
        array.copy_from_slice(matrix);
        Ok(ColorMatrixFilter { matrix: array })
    }

    pub fn identity() -> ColorMatrixFilter {
        let mut matrix = [0.0f32; 20];
        matrix[0] = 1.0;
        matrix[6] = 1.0;
        matrix[12] = 1.0;
        matrix[18] = 1.0;
        ColorMatrixFilter { matrix }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct ConvolutionFilter {
    pub matrix: Vec<f32>,
    pub matrix_x: i32,
    pub matrix_y: i32,
    pub divisor: f32,
    pub bias: f32,
    pub preserve_alpha: bool,
    pub clamp: bool,
    pub color: u32,
    pub alpha: f32,
}

impl ConvolutionFilter {
    pub fn new(matrix: Vec<f32>, matrix_x: i32, matrix_y: i32) -> Result<ConvolutionFilter, FilterError> {
        if matrix_x <= 0
            || matrix_y <= 0
            || matrix_x % 2 == 0
            || matrix_y % 2 == 0
            || matrix.len() != (matrix_x * matrix_y) as usize
        {
            return Err(FilterError::WrongType {
                parameter: "matrix".to_string(),
                expected: format!("{}x{} values", matrix_x, matrix_y),
            });
        }
        Ok(ConvolutionFilter {
            matrix,
            matrix_x,
            matrix_y,
            divisor: 0.0,
            bias: 0.0,
            preserve_alpha: false,
            clamp: true,
            color: 0,
            alpha: 0.0,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BlurFilter {
    pub blur_x: f32,
    pub blur_y: f32,
    pub quality: i32,
}

impl Default for BlurFilter {
    fn default() -> BlurFilter {
        BlurFilter {
            blur_x: 4.0,
            blur_y: 4.0,
            quality: bitmap_filter_quality::LOW,
        }
    }
}

impl BlurFilter {
    pub fn new(blur_x: f32, blur_y: f32, quality: i32) -> BlurFilter {
        BlurFilter {
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            quality: clamp_quality(quality),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct DropShadowFilter {
    pub distance: f32,
    pub angle: f32,
    pub color: u32,
    pub alpha: f32,
    pub blur_x: f32,
    pub blur_y: f32,
    pub strength: f32,
    pub quality: i32,
    pub inner: bool,
    pub knockout: bool,
    pub hide_object: bool,
}

impl Default for DropShadowFilter {
    fn default() -> DropShadowFilter {
        DropShadowFilter {
            distance: 4.0,
            angle: 45.0,
            color: 0,
            alpha: 1.0,
            blur_x: 4.0,
            blur_y: 4.0,
            strength: 1.0,
            quality: bitmap_filter_quality::LOW,
            inner: false,
            knockout: false,
            hide_object: false,
        }
    }
}

impl DropShadowFilter {
    pub fn new(
        distance: f32,
        angle: f32,
        color: u32,
        alpha: f32,
        blur_x: f32,
        blur_y: f32,
        strength: f32,
        quality: i32,
        inner: bool,
        knockout: bool,
        hide_object: bool,
    ) -> DropShadowFilter {
        DropShadowFilter {
            distance,
            angle,
            color,
            alpha: clamp_alpha(alpha),
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            inner,
            knockout,
            hide_object,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GlowFilter {
    pub color: u32,
    pub alpha: f32,
    pub blur_x: f32,
    pub blur_y: f32,
    pub strength: f32,
    pub quality: i32,
    pub inner: bool,
    pub knockout: bool,
}

impl Default for GlowFilter {
    fn default() -> GlowFilter {
        GlowFilter {
            color: 0xFFFF_FFFF,
            alpha: 1.0,
            blur_x: 6.0,
            blur_y: 6.0,
            strength: 1.0,
            quality: bitmap_filter_quality::LOW,
            inner: false,
            knockout: false,
        }
    }
}

impl GlowFilter {
    pub fn new(
        color: u32,
        alpha: f32,
        blur_x: f32,
        blur_y: f32,
        strength: f32,
        quality: i32,
        inner: bool,
        knockout: bool,
    ) -> GlowFilter {
        GlowFilter {
            color,
            alpha: clamp_alpha(alpha),
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            inner,
            knockout,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BevelFilter {
    pub shadow_color: u32,
    pub highlight_color: u32,
    pub distance: f32,
    pub angle: f32,
    pub strength: f32,
    pub quality: i32,
    pub blur_x: f32,
    pub blur_y: f32,
    pub highlight_alpha: f32,
    pub shadow_alpha: f32,
    pub highlight_ratio: f32,
    pub shadow_ratio: f32,
    pub type_: String,
    pub knockout: bool,
}

impl Default for BevelFilter {
    fn default() -> BevelFilter {
        BevelFilter {
            shadow_color: 0,
            highlight_color: 0xFFFF_FFFF,
            distance: 4.0,
            angle: 45.0,
            strength: 1.0,
            quality: bitmap_filter_quality::LOW,
            blur_x: 4.0,
            blur_y: 4.0,
            highlight_alpha: 1.0,
            shadow_alpha: 1.0,
            highlight_ratio: 0.5,
            shadow_ratio: 0.5,
            type_: bitmap_filter_type::INNER.to_string(),
            knockout: false,
        }
    }
}

impl BevelFilter {
    pub fn new(
        shadow_color: u32,
        highlight_color: u32,
        distance: f32,
        angle: f32,
        strength: f32,
        quality: i32,
        blur_x: f32,
        blur_y: f32,
        highlight_alpha: f32,
        shadow_alpha: f32,
        highlight_ratio: f32,
        shadow_ratio: f32,
        type_: &str,
        knockout: bool,
    ) -> Result<BevelFilter, FilterError> {
        if !matches!(type_, bitmap_filter_type::INNER | bitmap_filter_type::OUTER) {
            return Err(FilterError::InvalidParameter("unknown bevel type"));
        }
        Ok(BevelFilter {
            shadow_color,
            highlight_color,
            distance,
            angle,
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            highlight_alpha: clamp_alpha(highlight_alpha),
            shadow_alpha: clamp_alpha(shadow_alpha),
            highlight_ratio: clamp_f32(highlight_ratio, 0.0, 1.0),
            shadow_ratio: clamp_f32(shadow_ratio, 0.0, 1.0),
            type_: type_.to_string(),
            knockout,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientGlowFilter {
    pub colors: Vec<u32>,
    pub alphas: Vec<f32>,
    pub ratios: Vec<u32>,
    pub distance: f32,
    pub angle: f32,
    pub blur_x: f32,
    pub blur_y: f32,
    pub strength: f32,
    pub quality: i32,
    pub inner: bool,
    pub knockout: bool,
}

impl GradientGlowFilter {
    pub fn new(
        colors: Vec<u32>,
        alphas: Vec<f32>,
        ratios: Vec<u32>,
        distance: f32,
        angle: f32,
        blur_x: f32,
        blur_y: f32,
        strength: f32,
        quality: i32,
        inner: bool,
        knockout: bool,
    ) -> Result<GradientGlowFilter, FilterError> {
        validate_gradient(colors.len(), alphas.len(), ratios.len())?;
        Ok(GradientGlowFilter {
            colors,
            alphas: alphas.into_iter().map(clamp_alpha).collect(),
            ratios,
            distance,
            angle,
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            inner,
            knockout,
        })
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientBevelFilter {
    pub highlight_color: u32,
    pub shadow_color: u32,
    pub colors: Vec<u32>,
    pub alphas: Vec<f32>,
    pub ratios: Vec<u32>,
    pub distance: f32,
    pub angle: f32,
    pub blur_x: f32,
    pub blur_y: f32,
    pub strength: f32,
    pub quality: i32,
    pub highlight_alpha: f32,
    pub shadow_alpha: f32,
    pub type_: String,
    pub knockout: bool,
}

impl GradientBevelFilter {
    pub fn new(
        highlight_color: u32,
        shadow_color: u32,
        colors: Vec<u32>,
        alphas: Vec<f32>,
        ratios: Vec<u32>,
        distance: f32,
        angle: f32,
        blur_x: f32,
        blur_y: f32,
        strength: f32,
        quality: i32,
        highlight_alpha: f32,
        shadow_alpha: f32,
        type_: &str,
        knockout: bool,
    ) -> Result<GradientBevelFilter, FilterError> {
        if !matches!(type_, bitmap_filter_type::INNER | bitmap_filter_type::OUTER) {
            return Err(FilterError::InvalidParameter("unknown bevel type"));
        }
        validate_gradient(colors.len(), alphas.len(), ratios.len())?;
        Ok(GradientBevelFilter {
            highlight_color,
            shadow_color,
            colors,
            alphas: alphas.into_iter().map(clamp_alpha).collect(),
            ratios,
            distance,
            angle,
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            highlight_alpha: clamp_alpha(highlight_alpha),
            shadow_alpha: clamp_alpha(shadow_alpha),
            type_: type_.to_string(),
            knockout,
        })
    }
}

fn validate_gradient(colors: usize, alphas: usize, ratios: usize) -> Result<(), FilterError> {
    if colors == 0 || colors != alphas || colors != ratios {
        return Err(FilterError::InvalidParameter(
            "gradient colors, alphas and ratios must be non-empty and equal in length",
        ));
    }
    Ok(())
}

#[derive(Clone, Debug, PartialEq)]
pub struct DisplacementMapFilter {
    pub map_bitmap: Option<PixelBuffer>,
    pub map_point: (f64, f64),
    pub component_x: i32,
    pub component_y: i32,
    pub mode: String,
    pub scale: f32,
    pub color: u32,
    pub alpha: f32,
}

impl DisplacementMapFilter {
    pub fn new(
        map_bitmap: Option<PixelBuffer>,
        map_point: (f64, f64),
        component_x: i32,
        component_y: i32,
        mode: &str,
        scale: f32,
        color: u32,
        alpha: f32,
    ) -> Result<DisplacementMapFilter, FilterError> {
        if !matches!(mode, displacement_map_filter_mode::WRAP | displacement_map_filter_mode::CLAMP) {
            return Err(FilterError::InvalidParameter("unknown displacement mode"));
        }
        if !(0..=3).contains(&component_x) || !(0..=3).contains(&component_y) {
            return Err(FilterError::InvalidParameter("displacement components must be 0..=3"));
        }
        Ok(DisplacementMapFilter {
            map_bitmap,
            map_point,
            component_x,
            component_y,
            mode: mode.to_string(),
            scale,
            color,
            alpha: clamp_alpha(alpha),
        })
    }
}

pub type ShaderFilterFn = Rc<dyn Fn(&mut PixelBuffer)>;

#[derive(Clone)]
pub struct ShaderFilter {
    pub callback: ShaderFilterFn,
    pub top_extension: i32,
    pub left_extension: i32,
    pub bottom_extension: i32,
    pub right_extension: i32,
}

impl ShaderFilter {
    pub fn new(callback: ShaderFilterFn) -> ShaderFilter {
        ShaderFilter {
            callback,
            top_extension: 0,
            left_extension: 0,
            bottom_extension: 0,
            right_extension: 0,
        }
    }
}

impl fmt::Debug for ShaderFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("ShaderFilter")
            .field("top_extension", &self.top_extension)
            .field("left_extension", &self.left_extension)
            .field("bottom_extension", &self.bottom_extension)
            .field("right_extension", &self.right_extension)
            .finish_non_exhaustive()
    }
}

#[derive(Clone)]
pub enum BitmapFilter {
    ColorMatrix(ColorMatrixFilter),
    Convolution(ConvolutionFilter),
    Blur(BlurFilter),
    DropShadow(DropShadowFilter),
    Glow(GlowFilter),
    Bevel(BevelFilter),
    GradientGlow(GradientGlowFilter),
    GradientBevel(GradientBevelFilter),
    DisplacementMap(DisplacementMapFilter),
    Shader(ShaderFilter),
}

impl fmt::Debug for BitmapFilter {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BitmapFilter::ColorMatrix(filter) => f.debug_tuple("ColorMatrix").field(filter).finish(),
            BitmapFilter::Convolution(filter) => f.debug_tuple("Convolution").field(filter).finish(),
            BitmapFilter::Blur(filter) => f.debug_tuple("Blur").field(filter).finish(),
            BitmapFilter::DropShadow(filter) => f.debug_tuple("DropShadow").field(filter).finish(),
            BitmapFilter::Glow(filter) => f.debug_tuple("Glow").field(filter).finish(),
            BitmapFilter::Bevel(filter) => f.debug_tuple("Bevel").field(filter).finish(),
            BitmapFilter::GradientGlow(filter) => f.debug_tuple("GradientGlow").field(filter).finish(),
            BitmapFilter::GradientBevel(filter) => f.debug_tuple("GradientBevel").field(filter).finish(),
            BitmapFilter::DisplacementMap(filter) => {
                f.debug_tuple("DisplacementMap").field(filter).finish()
            }
            BitmapFilter::Shader(filter) => f.debug_tuple("Shader").field(filter).finish(),
        }
    }
}

// ---------------------------------------------------------------------------
// Kernels
// ---------------------------------------------------------------------------

pub fn apply_color_matrix(source: &PixelBuffer, filter: &ColorMatrixFilter) -> PixelBuffer {
    let m = &filter.matrix;
    let mut result = source.clone();
    for pixel in &mut result.pixels {
        let [r, g, b, a] = channels(*pixel);
        let out = [
            m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4],
            m[5] * r + m[6] * g + m[7] * b + m[8] * a + m[9],
            m[10] * r + m[11] * g + m[12] * b + m[13] * a + m[14],
            m[15] * r + m[16] * g + m[17] * b + m[18] * a + m[19],
        ];
        *pixel = pack(out);
    }
    result
}

pub fn apply_convolution(source: &PixelBuffer, filter: &ConvolutionFilter) -> PixelBuffer {
    let divisor = if filter.divisor != 0.0 {
        filter.divisor
    } else {
        let sum: f32 = filter.matrix.iter().sum();
        if sum == 0.0 {
            1.0
        } else {
            sum
        }
    };
    let radius_x = (filter.matrix_x / 2) as i32;
    let radius_y = (filter.matrix_y / 2) as i32;
    let mut result = source.clone();
    for y in 0..source.height as i32 {
        for x in 0..source.width as i32 {
            let mut sums = [0.0f32; 4];
            let mut index = 0usize;
            for my in -radius_y..=radius_y {
                for mx in -radius_x..=radius_x {
                    let sample = if filter.clamp {
                        source.get_unchecked(
                            (x + mx).clamp(0, source.width as i32 - 1),
                            (y + my).clamp(0, source.height as i32 - 1),
                        )
                    } else {
                        let sx = x + mx;
                        let sy = y + my;
                        if sx < 0 || sy < 0 || sx as u32 >= source.width || sy as u32 >= source.height {
                            // Fill with color/alpha.
                            let color = filter.color;
                            let alpha = filter.alpha;
                            let [r, g, b, _] = channels(color);
                            let _ = alpha;
                            pack([r, g, b, alpha * 255.0])
                        } else {
                            source.get_unchecked(sx, sy)
                        }
                    };
                    let weight = filter.matrix[index];
                    let [r, g, b, a] = channels(sample);
                    sums[0] += weight * r;
                    sums[1] += weight * g;
                    sums[2] += weight * b;
                    sums[3] += weight * a;
                    index += 1;
                }
            }
            let mut out = [
                sums[0] / divisor + filter.bias,
                sums[1] / divisor + filter.bias,
                sums[2] / divisor + filter.bias,
                sums[3] / divisor + filter.bias,
            ];
            if filter.preserve_alpha {
                out[3] = ((source.get_unchecked(x, y) >> 24) & 0xFF) as f32;
            }
            result.pixels[(y as u32 * source.width + x as u32) as usize] = pack(out);
        }
    }
    result
}

fn box_blur_pass(source: &PixelBuffer, radius_x: i32, radius_y: i32) -> PixelBuffer {
    let mut horizontal = source.clone();
    if radius_x > 0 {
        for y in 0..source.height as i32 {
            for x in 0..source.width as i32 {
                let mut sums = [0.0f32; 4];
                for offset in -radius_x..=radius_x {
                    let sx = (x + offset).clamp(0, source.width as i32 - 1);
                    let [r, g, b, a] = channels(source.get_unchecked(sx, y));
                    sums[0] += r;
                    sums[1] += g;
                    sums[2] += b;
                    sums[3] += a;
                }
                let count = (2 * radius_x + 1) as f32;
                horizontal.pixels[(y as u32 * source.width + x as u32) as usize] =
                    pack([sums[0] / count, sums[1] / count, sums[2] / count, sums[3] / count]);
            }
        }
    }
    let mut result = horizontal.clone();
    if radius_y > 0 {
        for y in 0..source.height as i32 {
            for x in 0..source.width as i32 {
                let mut sums = [0.0f32; 4];
                for offset in -radius_y..=radius_y {
                    let sy = (y + offset).clamp(0, source.height as i32 - 1);
                    let [r, g, b, a] = channels(horizontal.get_unchecked(x, sy));
                    sums[0] += r;
                    sums[1] += g;
                    sums[2] += b;
                    sums[3] += a;
                }
                let count = (2 * radius_y + 1) as f32;
                result.pixels[(y as u32 * source.width + x as u32) as usize] =
                    pack([sums[0] / count, sums[1] / count, sums[2] / count, sums[3] / count]);
            }
        }
    }
    result
}

pub fn apply_blur(source: &PixelBuffer, filter: &BlurFilter) -> PixelBuffer {
    let radius_x = (filter.blur_x / 2.0).round() as i32;
    let radius_y = (filter.blur_y / 2.0).round() as i32;
    if radius_x == 0 && radius_y == 0 {
        return source.clone();
    }
    let passes = filter.quality.clamp(1, 3);
    let mut current = source.clone();
    for _ in 0..passes {
        current = box_blur_pass(&current, radius_x, radius_y);
    }
    current
}

fn alpha_field(source: &PixelBuffer) -> Vec<f32> {
    source
        .pixels
        .iter()
        .map(|pixel| ((pixel >> 24) & 0xFF) as f32 / 255.0)
        .collect()
}

fn blur_alpha_field(field: &[f32], width: u32, height: u32, blur_x: f32, blur_y: f32, quality: i32) -> Vec<f32> {
    let radius_x = (blur_x / 2.0).round() as i32;
    let radius_y = (blur_y / 2.0).round() as i32;
    if radius_x == 0 && radius_y == 0 {
        return field.to_vec();
    }
    let passes = quality.clamp(1, 3);
    let mut current = field.to_vec();
    for _ in 0..passes {
        // Horizontal.
        let mut horizontal = current.clone();
        if radius_x > 0 {
            for y in 0..height as i32 {
                for x in 0..width as i32 {
                    let mut sum = 0.0f32;
                    for offset in -radius_x..=radius_x {
                        let sx = (x + offset).clamp(0, width as i32 - 1);
                        sum += current[(y as u32 * width + sx as u32) as usize];
                    }
                    horizontal[(y as u32 * width + x as u32) as usize] = sum / (2 * radius_x + 1) as f32;
                }
            }
        }
        // Vertical.
        let mut next = horizontal.clone();
        if radius_y > 0 {
            for y in 0..height as i32 {
                for x in 0..width as i32 {
                    let mut sum = 0.0f32;
                    for offset in -radius_y..=radius_y {
                        let sy = (y + offset).clamp(0, height as i32 - 1);
                        sum += horizontal[(sy as u32 * width + x as u32) as usize];
                    }
                    next[(y as u32 * width + x as u32) as usize] = sum / (2 * radius_y + 1) as f32;
                }
            }
        }
        current = next;
    }
    current
}

fn composite_over(
    destination: [f32; 4],
    source: [f32; 4],
    source_alpha_scale: f32,
) -> [f32; 4] {
    let sa = (source[3] / 255.0) * source_alpha_scale;
    let da = destination[3] / 255.0;
    let out_a = sa + da * (1.0 - sa);
    let component = |channel: usize| {
        if out_a <= 0.0 {
            0.0
        } else {
            (source[channel] * sa + destination[channel] * da * (1.0 - sa)) / out_a * 255.0
        }
    };
    [
        component(0),
        component(1),
        component(2),
        out_a * 255.0,
    ]
}

fn offset_for(distance: f32, angle_degrees: f32) -> (i32, i32) {
    let radians = angle_degrees.to_radians();
    (
        (distance * radians.cos()).round() as i32,
        (distance * radians.sin()).round() as i32,
    )
}

pub fn apply_drop_shadow(source: &PixelBuffer, filter: &DropShadowFilter) -> PixelBuffer {
    let mut shadow_alpha = blur_alpha_field(
        &alpha_field(source),
        source.width,
        source.height,
        filter.blur_x,
        filter.blur_y,
        filter.quality,
    );
    if filter.inner {
        // Inner shadow: use the complement of the alpha field.
        let complement: Vec<f32> = shadow_alpha.iter().map(|value| 1.0 - value).collect();
        shadow_alpha = blur_alpha_field(&complement, source.width, source.height, filter.blur_x, filter.blur_y, filter.quality);
    }
    let (dx, dy) = offset_for(filter.distance, filter.angle);
    let mut result = if filter.hide_object {
        PixelBuffer::filled(source.width, source.height, 0).unwrap()
    } else {
        source.clone()
    };
    let shadow_color = channels(filter.color);
    for y in 0..source.height as i32 {
        for x in 0..source.width as i32 {
            let sample = if filter.inner {
                shadow_alpha[(y as u32 * source.width + x as u32) as usize]
            } else {
                let sx = x - dx;
                let sy = y - dy;
                if sx < 0 || sy < 0 || sx as u32 >= source.width || sy as u32 >= source.height {
                    0.0
                } else {
                    shadow_alpha[(sy as u32 * source.width + sx as u32) as usize]
                }
            };
            let index = (y as u32 * source.width + x as u32) as usize;
            let mut destination = channels(result.pixels[index]);
            let mut shadow = shadow_color;
            shadow[3] = shadow[3] * sample * filter.alpha * (filter.strength / 255.0).clamp(0.0, 1.0);
            if filter.knockout {
                if sample > 0.0 {
                    destination[3] = 0.0;
                }
            }
            let blended = composite_over(destination, shadow, 1.0);
            result.pixels[index] = pack(blended);
        }
    }
    result
}

pub fn apply_glow(source: &PixelBuffer, filter: &GlowFilter) -> PixelBuffer {
    let mut glow_alpha = blur_alpha_field(
        &alpha_field(source),
        source.width,
        source.height,
        filter.blur_x,
        filter.blur_y,
        filter.quality,
    );
    if filter.inner {
        let complement: Vec<f32> = glow_alpha.iter().map(|value| 1.0 - value).collect();
        glow_alpha = blur_alpha_field(&complement, source.width, source.height, filter.blur_x, filter.blur_y, filter.quality);
    }
    let mut result = source.clone();
    let glow_color = channels(filter.color);
    for index in 0..result.pixels.len() {
        let mut destination = channels(result.pixels[index]);
        if filter.knockout && glow_alpha[index] > 0.0 {
            destination[3] = 0.0;
        }
        let mut glow = glow_color;
        glow[3] = glow[3] * glow_alpha[index] * filter.alpha * (filter.strength / 255.0).clamp(0.0, 1.0);
        result.pixels[index] = pack(composite_over(destination, glow, 1.0));
    }
    result
}

fn gradient_lookup(
    colors: &[u32],
    alphas: &[f32],
    ratios: &[u32],
    t: f32,
) -> [f32; 4] {
    if colors.is_empty() {
        return [0.0, 0.0, 0.0, 0.0];
    }
    let position = t.clamp(0.0, 1.0) * 255.0;
    if position <= ratios[0] as f32 {
        let mut color = channels(colors[0]);
        color[3] = alphas[0] * 255.0;
        return color;
    }
    for segment in 0..colors.len() - 1 {
        let lo = ratios[segment] as f32;
        let hi = ratios[segment + 1] as f32;
        if position <= hi {
            let fraction = if hi > lo {
                (position - lo) / (hi - lo)
            } else {
                1.0
            };
            let a = channels(colors[segment]);
            let b = channels(colors[segment + 1]);
            let mut color = [
                a[0] + (b[0] - a[0]) * fraction,
                a[1] + (b[1] - a[1]) * fraction,
                a[2] + (b[2] - a[2]) * fraction,
                0.0,
            ];
            color[3] = (alphas[segment] + (alphas[segment + 1] - alphas[segment]) * fraction) * 255.0;
            return color;
        }
    }
    let mut color = channels(colors[colors.len() - 1]);
    color[3] = alphas[alphas.len() - 1] * 255.0;
    color
}

fn apply_bevel_common(
    source: &PixelBuffer,
    distance: f32,
    angle: f32,
    strength: f32,
    blur_x: f32,
    blur_y: f32,
    quality: i32,
    knockout: bool,
    highlight: impl Fn(f32) -> [f32; 4],
    shadow: impl Fn(f32) -> [f32; 4],
) -> PixelBuffer {
    let field = blur_alpha_field(
        &alpha_field(source),
        source.width,
        source.height,
        blur_x,
        blur_y,
        quality,
    );
    let (dx, dy) = offset_for(distance, angle);
    let mut result = source.clone();
    for y in 0..source.height as i32 {
        for x in 0..source.width as i32 {
            let index = (y as u32 * source.width + x as u32) as usize;
            let center = field[index];
            let neighbour = if x + dx < 0 || y + dy < 0 || x + dx >= source.width as i32 || y + dy >= source.height as i32 {
                0.0
            } else {
                field[((y + dy) as u32 * source.width + (x + dx) as u32) as usize]
            };
            let slope = ((center - neighbour) * 2.0).clamp(-1.0, 1.0);
            let mut destination = channels(result.pixels[index]);
            if knockout && center > 0.0 {
                destination[3] = 0.0;
            }
            let scale = (strength / 255.0).clamp(0.0, 1.0);
            let blended = if slope > 0.0 {
                let mut color = highlight(slope);
                color[3] *= scale;
                composite_over(destination, color, 1.0)
            } else if slope < 0.0 {
                let mut color = shadow(-slope);
                color[3] *= scale;
                composite_over(destination, color, 1.0)
            } else {
                destination
            };
            result.pixels[index] = pack(blended);
        }
    }
    result
}

pub fn apply_bevel(source: &PixelBuffer, filter: &BevelFilter) -> PixelBuffer {
    apply_bevel_common(
        source,
        filter.distance,
        filter.angle,
        filter.strength,
        filter.blur_x,
        filter.blur_y,
        filter.quality,
        filter.knockout,
        |intensity| {
            let mut color = channels(filter.highlight_color);
            color[3] = color[3] * filter.highlight_alpha * intensity * (filter.highlight_ratio + (1.0 - filter.highlight_ratio));
            color
        },
        |intensity| {
            let mut color = channels(filter.shadow_color);
            color[3] = color[3] * filter.shadow_alpha * intensity * (filter.shadow_ratio + (1.0 - filter.shadow_ratio));
            color
        },
    )
}

pub fn apply_gradient_bevel(source: &PixelBuffer, filter: &GradientBevelFilter) -> PixelBuffer {
    apply_bevel_common(
        source,
        filter.distance,
        filter.angle,
        filter.strength,
        filter.blur_x,
        filter.blur_y,
        filter.quality,
        filter.knockout,
        |intensity| {
            let mut color = gradient_lookup(&filter.colors, &filter.alphas, &filter.ratios, intensity);
            color[3] *= filter.highlight_alpha;
            color
        },
        |intensity| {
            let mut color = gradient_lookup(&filter.colors, &filter.alphas, &filter.ratios, intensity);
            color[3] *= filter.shadow_alpha;
            color
        },
    )
}

pub fn apply_gradient_glow(source: &PixelBuffer, filter: &GradientGlowFilter) -> PixelBuffer {
    let mut glow_alpha = blur_alpha_field(
        &alpha_field(source),
        source.width,
        source.height,
        filter.blur_x,
        filter.blur_y,
        filter.quality,
    );
    if filter.inner {
        let complement: Vec<f32> = glow_alpha.iter().map(|value| 1.0 - value).collect();
        glow_alpha = blur_alpha_field(&complement, source.width, source.height, filter.blur_x, filter.blur_y, filter.quality);
    }
    let mut result = source.clone();
    for index in 0..result.pixels.len() {
        let mut destination = channels(result.pixels[index]);
        if filter.knockout && glow_alpha[index] > 0.0 {
            destination[3] = 0.0;
        }
        let mut glow = gradient_lookup(&filter.colors, &filter.alphas, &filter.ratios, glow_alpha[index]);
        glow[3] *= (filter.strength / 255.0).clamp(0.0, 1.0);
        result.pixels[index] = pack(composite_over(destination, glow, 1.0));
    }
    result
}

pub fn apply_displacement_map(source: &PixelBuffer, filter: &DisplacementMapFilter) -> PixelBuffer {
    let mut result = source.clone();
    let Some(map) = &filter.map_bitmap else {
        return result;
    };
    let (map_x, map_y) = filter.map_point;
    let fill = pack([
        ((filter.color >> 16) & 0xFF) as f32,
        ((filter.color >> 8) & 0xFF) as f32,
        (filter.color & 0xFF) as f32,
        filter.alpha * 255.0,
    ]);
    for y in 0..source.height as i32 {
        for x in 0..source.width as i32 {
            let sample_x = x as f64 - map_x;
            let sample_y = y as f64 - map_y;
            let (sx, sy) = match filter.mode.as_str() {
                displacement_map_filter_mode::WRAP => (
                    sample_x.rem_euclid(map.width as f64) as i32,
                    sample_y.rem_euclid(map.height as f64) as i32,
                ),
                _ => (sample_x as i32, sample_y as i32),
            };
            if sx < 0 || sy < 0 || sx as u32 >= map.width || sy as u32 >= map.height {
                result.pixels[(y as u32 * source.width + x as u32) as usize] = fill;
                continue;
            }
            let map_pixel = map.get_unchecked(sx, sy);
            let channel_value = |component: i32| -> f32 {
                let shift = match component {
                    displacement_map_filter_component::RED => 16,
                    displacement_map_filter_component::GREEN => 8,
                    displacement_map_filter_component::BLUE => 0,
                    _ => 24,
                };
                (((map_pixel >> shift) & 0xFF) as f32 / 255.0) * 2.0 - 1.0
            };
            let dx = (channel_value(filter.component_x) * filter.scale).round() as i32;
            let dy = (channel_value(filter.component_y) * filter.scale).round() as i32;
            let source_pixel = source.get_unchecked(x + dx, y + dy);
            result.pixels[(y as u32 * source.width + x as u32) as usize] = source_pixel;
        }
    }
    result
}

pub fn apply_filter(source: &PixelBuffer, filter: &BitmapFilter) -> PixelBuffer {
    match filter {
        BitmapFilter::ColorMatrix(filter) => apply_color_matrix(source, filter),
        BitmapFilter::Convolution(filter) => apply_convolution(source, filter),
        BitmapFilter::Blur(filter) => apply_blur(source, filter),
        BitmapFilter::DropShadow(filter) => apply_drop_shadow(source, filter),
        BitmapFilter::Glow(filter) => apply_glow(source, filter),
        BitmapFilter::Bevel(filter) => apply_bevel(source, filter),
        BitmapFilter::GradientGlow(filter) => apply_gradient_glow(source, filter),
        BitmapFilter::GradientBevel(filter) => apply_gradient_bevel(source, filter),
        BitmapFilter::DisplacementMap(filter) => apply_displacement_map(source, filter),
        BitmapFilter::Shader(filter) => {
            let mut result = source.clone();
            (filter.callback)(&mut result);
            result
        }
    }
}

/// Compute the output rectangle for `filter` given an input
/// rect (Flash `generateFilterRect`).
pub fn generate_filter_rect(input: Rect, filter: &BitmapFilter) -> Rect {
    let (expand_x, expand_y) = match filter {
        BitmapFilter::ColorMatrix(_) => (0.0, 0.0),
        BitmapFilter::Convolution(filter) => (
            ((filter.matrix_x / 2) as f64),
            ((filter.matrix_y / 2) as f64),
        ),
        BitmapFilter::Blur(filter) => (
            (filter.blur_x as f64 / 2.0).ceil(),
            (filter.blur_y as f64 / 2.0).ceil(),
        ),
        BitmapFilter::DropShadow(filter) => {
            let (dx, dy) = offset_for(filter.distance, filter.angle);
            let ex = dx.abs() as f64 + (filter.blur_x as f64 / 2.0).ceil();
            let ey = dy.abs() as f64 + (filter.blur_y as f64 / 2.0).ceil();
            (ex, ey)
        }
        BitmapFilter::Glow(filter) => (
            (filter.blur_x as f64 / 2.0).ceil(),
            (filter.blur_y as f64 / 2.0).ceil(),
        ),
        BitmapFilter::Bevel(filter) => {
            let (dx, dy) = offset_for(filter.distance, filter.angle);
            (
                dx.abs() as f64 + (filter.blur_x as f64 / 2.0).ceil(),
                dy.abs() as f64 + (filter.blur_y as f64 / 2.0).ceil(),
            )
        }
        BitmapFilter::GradientGlow(filter) => (
            (filter.blur_x as f64 / 2.0).ceil(),
            (filter.blur_y as f64 / 2.0).ceil(),
        ),
        BitmapFilter::GradientBevel(filter) => {
            let (dx, dy) = offset_for(filter.distance, filter.angle);
            (
                dx.abs() as f64 + (filter.blur_x as f64 / 2.0).ceil(),
                dy.abs() as f64 + (filter.blur_y as f64 / 2.0).ceil(),
            )
        }
        BitmapFilter::DisplacementMap(filter) => {
            let scale = filter.scale.abs() as f64;
            (scale, scale)
        }
        BitmapFilter::Shader(filter) => (
            (filter.left_extension + filter.right_extension).max(0) as f64,
            (filter.top_extension + filter.bottom_extension).max(0) as f64,
        ),
    };
    Rect::new(
        input.x - expand_x,
        input.y - expand_y,
        input.width + 2.0 * expand_x,
        input.height + 2.0 * expand_y,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red_buffer(w: u32, h: u32) -> PixelBuffer {
        PixelBuffer::filled(w, h, 0xFFFF_0000).unwrap()
    }

    fn single_red() -> PixelBuffer {
        let mut buffer = PixelBuffer::filled(3, 3, 0).unwrap();
        buffer.set(1, 1, 0xFFFF_0000).unwrap();
        buffer
    }

    #[test]
    fn color_matrix_identity_and_invert() {
        let source = red_buffer(2, 1);
        assert_eq!(apply_color_matrix(&source, &ColorMatrixFilter::identity()), source);
        let invert = ColorMatrixFilter::new(&[
            -1.0, 0.0, 0.0, 0.0, 255.0, 0.0, -1.0, 0.0, 0.0, 255.0, 0.0, 0.0, -1.0, 0.0, 255.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ])
        .unwrap();
        assert_eq!(apply_color_matrix(&source, &invert).pixels, vec![0xFF00_FFFF, 0xFF00_FFFF]);
        assert!(ColorMatrixFilter::new(&[1.0; 19]).is_err());
    }

    #[test]
    fn color_matrix_clamps_offsets() {
        let source = PixelBuffer::filled(1, 1, 0xFF80_8080).unwrap();
        let filter = ColorMatrixFilter::new(&[
            1.0, 0.0, 0.0, 0.0, 200.0, 1.0, 0.0, 0.0, 0.0, -200.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 1.0, 0.0,
        ])
        .unwrap();
        // R: 128 + 200 -> clamp 255; G: 128 - 200 -> clamp 0;
        // B unchanged at 128.
        assert_eq!(apply_color_matrix(&source, &filter).pixels, vec![0xFFFF_0080]);
    }

    #[test]
    fn convolution_identity_and_default_divisor() {
        let source = red_buffer(3, 3);
        let identity = ConvolutionFilter::new(vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0], 3, 3).unwrap();
        assert_eq!(apply_convolution(&source, &identity), source);
        // All-ones 3x3 averages a uniform buffer to itself.
        let average = ConvolutionFilter::new(vec![1.0; 9], 3, 3).unwrap();
        assert_eq!(apply_convolution(&source, &average), source);
    }

    #[test]
    fn convolution_bias_and_preserve_alpha() {
        let source = PixelBuffer::filled(1, 1, 0x8080_8080).unwrap();
        let mut filter = ConvolutionFilter::new(vec![1.0], 1, 1).unwrap();
        filter.bias = 10.0;
        filter.preserve_alpha = true;
        let result = apply_convolution(&source, &filter);
        // 128 + bias 10 = 138 (0x8A); alpha preserved at 128.
        assert_eq!(result.pixels, vec![0x80_8A8A8A]);
    }

    #[test]
    fn convolution_clamp_false_uses_color() {
        let mut source = PixelBuffer::filled(3, 3, 0xFF00_0000).unwrap();
        source.set(1, 1, 0xFFFF_FFFF).unwrap();
        let mut filter = ConvolutionFilter::new(vec![0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0], 3, 3).unwrap();
        filter.clamp = false;
        filter.color = 0xFF00_FF00;
        filter.alpha = 1.0;
        let result = apply_convolution(&source, &filter);
        assert_eq!(result.get(1, 1).unwrap(), 0xFF_FFFF_FF);
        assert_eq!(result.get(0, 0).unwrap(), 0xFF00_0000);
        assert!(ConvolutionFilter::new(vec![1.0; 8], 3, 3).is_err());
    }

    #[test]
    fn blur_zero_is_identity() {
        let source = single_red();
        assert_eq!(apply_blur(&source, &BlurFilter::new(0.0, 0.0, 1)), source);
    }

    #[test]
    fn blur_spreads_and_clamps() {
        let source = single_red();
        let result = apply_blur(&source, &BlurFilter::new(2.0, 2.0, bitmap_filter_quality::LOW));
        // Centre pixel loses intensity to neighbours.
        assert!(((result.get(1, 1).unwrap() >> 16) & 0xFF) < 0xFF);
        assert!(result.get(0, 0).unwrap() != 0);
        let filter = BlurFilter::new(300.0, -1.0, 99);
        assert_eq!(filter.blur_x, 255.0);
        assert_eq!(filter.blur_y, 0.0);
        assert_eq!(filter.quality, 3);
    }

    #[test]
    fn blur_preserves_uniform_buffer() {
        let source = red_buffer(5, 5);
        assert_eq!(apply_blur(&source, &BlurFilter::new(4.0, 4.0, 3)), source);
    }

    #[test]
    fn drop_shadow_offsets_alpha() {
        let source = PixelBuffer::filled(5, 3, 0).unwrap();
        // Opaque square at x=1..=2.
        let mut source = source;
        source.set(1, 1, 0xFFFF_FFFF).unwrap();
        source.set(2, 1, 0xFFFF_FFFF).unwrap();
        let filter = DropShadowFilter::new(2.0, 0.0, 0xFF00_0000, 1.0, 0.0, 0.0, 255.0, 1, false, false, false);
        let result = apply_drop_shadow(&source, &filter);
        // Shadow appears two pixels to the right.
        assert_eq!(result.get(3, 1).unwrap(), 0xFF00_0000);
        assert_eq!(result.get(4, 1).unwrap(), 0xFF00_0000);
        assert_eq!(result.get(1, 1).unwrap(), 0xFF_FFFF_FF);
    }

    #[test]
    fn drop_shadow_hide_object_and_knockout() {
        let mut source = PixelBuffer::filled(3, 1, 0).unwrap();
        source.set(0, 0, 0xFF00_00FF).unwrap();
        let hide = DropShadowFilter::new(1.0, 0.0, 0xFF00_0000, 1.0, 0.0, 0.0, 255.0, 1, false, false, true);
        let result = apply_drop_shadow(&source, &hide);
        assert_eq!(result.get(0, 0).unwrap(), 0);
        assert_eq!(result.get(1, 0).unwrap(), 0xFF00_0000);
        let knockout = DropShadowFilter::new(0.0, 0.0, 0xFF00_0000, 1.0, 0.0, 0.0, 255.0, 1, false, true, false);
        let result = apply_drop_shadow(&source, &knockout);
        assert_eq!(result.get(0, 0).unwrap(), 0xFF00_0000);
    }

    #[test]
    fn glow_tints_with_strength() {
        let source = PixelBuffer::filled(1, 1, 0xFFFF_FFFF).unwrap();
        let glow = GlowFilter::new(0xFF00_00FF, 1.0, 0.0, 0.0, 255.0, 1, false, false);
        let result = apply_glow(&source, &glow);
        // Full-strength blue glow over white -> blue.
        assert_eq!(result.pixels, vec![0xFF00_00FF]);
        let weak = GlowFilter::new(0xFF00_00FF, 1.0, 0.0, 0.0, 0.0, 1, false, false);
        assert_eq!(apply_glow(&source, &weak), source);
    }

    #[test]
    fn bevel_produces_highlight_and_shadow() {
        let mut source = PixelBuffer::filled(5, 3, 0).unwrap();
        source.set(2, 1, 0xFFFF_FFFF).unwrap();
        let bevel = BevelFilter::new(
            0xFF00_0000, 0xFFFF_FFFF, 1.0, 0.0, 255.0, 1, 0.0, 0.0, 1.0, 1.0, 0.5, 0.5, bitmap_filter_type::INNER, false,
        )
        .unwrap();
        let result = apply_bevel(&source, &bevel);
        // Only the pixel adjacent to the alpha edge changes:
        // x=1 sees the white pixel at x=2 and gets the shadow.
        assert_eq!(result.get(1, 1).unwrap(), 0xFF00_0000);
        assert_eq!(result.get(2, 1).unwrap(), 0xFF_FFFF_FF);
        assert_eq!(result.get(3, 1).unwrap(), 0);
        assert!(BevelFilter::new(0, 0, 1.0, 0.0, 1.0, 1, 0.0, 0.0, 1.0, 1.0, 0.5, 0.5, "side", false).is_err());
    }

    #[test]
    fn gradient_filters_interpolate() {
        let source = PixelBuffer::filled(1, 1, 0xFFFF_FFFF).unwrap();
        let glow = GradientGlowFilter::new(
            vec![0xFF00_0000, 0xFF00_00FF],
            vec![1.0, 1.0],
            vec![0, 255],
            0.0,
            45.0,
            0.0,
            0.0,
            255.0,
            1,
            false,
            false,
        )
        .unwrap();
        assert_eq!(apply_gradient_glow(&source, &glow).pixels, vec![0xFF00_00FF]);
        assert!(GradientGlowFilter::new(vec![0], vec![1.0, 1.0], vec![0], 0.0, 0.0, 0.0, 0.0, 1.0, 1, false, false).is_err());
    }

    #[test]
    fn gradient_lookup_midpoint() {
        let color = gradient_lookup(&[0xFF00_0000, 0xFF00_00FF], &[1.0, 1.0], &[0, 255], 0.5);
        assert_eq!(color, [0.0, 0.0, 127.5, 255.0]);
    }

    #[test]
    fn gradient_bevel_applies() {
        let mut source = PixelBuffer::filled(5, 3, 0).unwrap();
        source.set(2, 1, 0xFFFF_FFFF).unwrap();
        let filter = GradientBevelFilter::new(
            0xFFFF_FFFF,
            0xFF00_0000,
            vec![0xFF00_FF00],
            vec![1.0],
            vec![0],
            1.0,
            0.0,
            0.0,
            0.0,
            255.0,
            1,
            1.0,
            1.0,
            bitmap_filter_type::OUTER,
            false,
        )
        .unwrap();
        let result = apply_gradient_bevel(&source, &filter);
        assert_ne!(result.get(1, 1).unwrap(), 0);
    }

    #[test]
    fn displacement_map_shifts_pixels() {
        let mut source = PixelBuffer::filled(3, 1, 0).unwrap();
        source.set(0, 0, 0xFFFF_0000).unwrap();
        source.set(1, 0, 0xFF00_FF00).unwrap();
        source.set(2, 0, 0xFF00_00FF).unwrap();
        // Map: red 255 -> value +1 (dx +1); green 128 ->
        // value ~0 (dy rounds to 0).
        let map = PixelBuffer::filled(3, 1, 0xFF_FF80_FF).unwrap();
        let filter = DisplacementMapFilter::new(
            Some(map),
            (0.0, 0.0),
            displacement_map_filter_component::RED,
            displacement_map_filter_component::GREEN,
            displacement_map_filter_mode::WRAP,
            1.0,
            0,
            0.0,
        )
        .unwrap();
        let result = apply_displacement_map(&source, &filter);
        assert_eq!(result.get(0, 0).unwrap(), 0xFF00_FF00);
        assert_eq!(result.get(1, 0).unwrap(), 0xFF00_00FF);
        // x=2 displaces to source x=3, out of bounds -> 0.
        assert_eq!(result.get(2, 0).unwrap(), 0);
    }

    #[test]
    fn displacement_clamp_uses_fill_color() {
        let source = red_buffer(2, 1);
        let filter = DisplacementMapFilter::new(
            None,
            (0.0, 0.0),
            0,
            0,
            displacement_map_filter_mode::CLAMP,
            1.0,
            0xFF00_00FF,
            1.0,
        )
        .unwrap();
        assert_eq!(apply_displacement_map(&source, &filter), source);
        assert!(DisplacementMapFilter::new(None, (0.0, 0.0), 4, 0, "wrap", 1.0, 0, 0.0).is_err());
        assert!(DisplacementMapFilter::new(None, (0.0, 0.0), 0, 0, "bounce", 1.0, 0, 0.0).is_err());
    }

    #[test]
    fn apply_filter_dispatch_and_shader_hook() {
        let source = red_buffer(2, 2);
        let result = apply_filter(
            &source,
            &BitmapFilter::Shader(ShaderFilter::new(Rc::new(|buffer| {
                for pixel in buffer.pixels.iter_mut() {
                    *pixel = 0xFF00_00FF;
                }
            }))),
        );
        assert_eq!(result.pixels, vec![0xFF00_00FF; 4]);
        let blurred = apply_filter(&source, &BitmapFilter::Blur(BlurFilter::new(0.0, 0.0, 1)));
        assert_eq!(blurred, source);
    }

    #[test]
    fn generate_filter_rect_expands() {
        let input = Rect::new(10.0, 10.0, 20.0, 20.0);
        assert_eq!(
            generate_filter_rect(input, &BitmapFilter::ColorMatrix(ColorMatrixFilter::identity())),
            input
        );
        let rect = generate_filter_rect(input, &BitmapFilter::Blur(BlurFilter::new(4.0, 6.0, 1)));
        assert_eq!(rect, Rect::new(8.0, 7.0, 24.0, 26.0));
        let rect = generate_filter_rect(
            input,
            &BitmapFilter::DropShadow(DropShadowFilter::new(3.0, 0.0, 0, 1.0, 4.0, 4.0, 1.0, 1, false, false, false)),
        );
        assert_eq!(rect, Rect::new(5.0, 8.0, 30.0, 24.0));
    }

    #[test]
    fn buffer_bgra_roundtrip_and_bounds() {
        let mut buffer = PixelBuffer::from_bgra_bytes(1, 2, &[0, 0, 255, 255, 0, 255, 0, 255]).unwrap();
        assert_eq!(buffer.pixels, vec![0xFFFF_0000, 0xFF00_FF00]);
        assert_eq!(buffer.to_bgra_bytes(), vec![0, 0, 255, 255, 0, 255, 0, 255]);
        assert!(buffer.get(2, 0).is_err());
        assert!(buffer.set(0, 2, 0).is_err());
        assert!(PixelBuffer::from_bgra_bytes(2, 2, &[0]).is_err());
        assert!(PixelBuffer::new(0, 1).is_err());
    }

    #[test]
    fn defaults_match_flash() {
        let blur = BlurFilter::default();
        assert_eq!((blur.blur_x, blur.blur_y, blur.quality), (4.0, 4.0, 1));
        let shadow = DropShadowFilter::default();
        assert_eq!(shadow.distance, 4.0);
        assert_eq!(shadow.angle, 45.0);
        let glow = GlowFilter::default();
        assert_eq!(glow.blur_x, 6.0);
        assert_eq!(glow.color, 0xFFFF_FFFF);
    }

    #[test]
    fn convolution_explicit_divisor_and_zero_sum() {
        let source = PixelBuffer::filled(1, 1, 0xFF64_6464).unwrap();
        let mut filter = ConvolutionFilter::new(vec![2.0], 1, 1).unwrap();
        filter.divisor = 2.0;
        assert_eq!(apply_convolution(&source, &filter).pixels, source.pixels);
        let zero_sum = ConvolutionFilter::new(vec![0.0], 1, 1).unwrap();
        assert_eq!(apply_convolution(&source, &zero_sum).pixels, vec![0]);
    }

    #[test]
    fn blur_quality_passes_change_result() {
        let mut source = PixelBuffer::filled(5, 5, 0).unwrap();
        source.set(2, 2, 0xFFFF_0000).unwrap();
        let low = apply_blur(&source, &BlurFilter::new(2.0, 2.0, 1));
        let high = apply_blur(&source, &BlurFilter::new(2.0, 2.0, 3));
        assert_ne!(low.pixels, high.pixels);
    }

    #[test]
    fn glow_knockout_clears_source() {
        let source = PixelBuffer::filled(1, 1, 0xFFFF_FFFF).unwrap();
        let glow = GlowFilter::new(0xFF00_0000, 1.0, 0.0, 0.0, 255.0, 1, false, true);
        assert_eq!(apply_glow(&source, &glow).pixels, vec![0xFF00_0000]);
    }

    #[test]
    fn displacement_map_point_offset() {
        let mut source = PixelBuffer::filled(4, 1, 0).unwrap();
        source.set(3, 0, 0xFF00_00FF).unwrap();
        // Map all black (value -1), scale 1 -> shift -1.
        let map = PixelBuffer::filled(4, 1, 0xFF00_0000).unwrap();
        let filter = DisplacementMapFilter::new(
            Some(map),
            (1.0, 0.0),
            displacement_map_filter_component::RED,
            displacement_map_filter_component::GREEN,
            displacement_map_filter_mode::CLAMP,
            1.0,
            0xFFFF_FFFF,
            1.0,
        )
        .unwrap();
        let result = apply_displacement_map(&source, &filter);
        // x=3 samples map at x=2 -> shift -1 -> source[2] = 0.
        assert_eq!(result.get(3, 0).unwrap(), 0);
        // x=0 samples map at x=-1 -> out of bounds -> fill white.
        assert_eq!(result.get(0, 0).unwrap(), 0xFF_FFFF_FF);
    }

    #[test]
    fn generate_filter_rect_convolution_and_displacement() {
        let input = Rect::new(0.0, 0.0, 10.0, 10.0);
        let convolution = ConvolutionFilter::new(vec![0.0; 9], 3, 3).unwrap();
        assert_eq!(
            generate_filter_rect(input, &BitmapFilter::Convolution(convolution)),
            Rect::new(-1.0, -1.0, 12.0, 12.0)
        );
        let displacement = DisplacementMapFilter::new(None, (0.0, 0.0), 0, 0, "wrap", 5.0, 0, 0.0).unwrap();
        assert_eq!(
            generate_filter_rect(input, &BitmapFilter::DisplacementMap(displacement)),
            Rect::new(-5.0, -5.0, 20.0, 20.0)
        );
    }

    #[test]
    fn color_matrix_grayscale() {
        let source = PixelBuffer::filled(1, 1, 0xFFC8_6464).unwrap();
        let filter = ColorMatrixFilter::new(&[
            0.33, 0.34, 0.33, 0.0, 0.0, 0.33, 0.34, 0.33, 0.0, 0.0, 0.33, 0.34, 0.33, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0,
        ])
        .unwrap();
        let pixel = apply_color_matrix(&source, &filter).pixels[0];
        // 200*0.33 + 100*0.34 + 100*0.33 = 133 (0x85).
        assert_eq!(pixel, 0xFF85_8585);
    }

    #[test]
    fn color_matrix_alpha_offset() {
        let source = PixelBuffer::filled(1, 1, 0x00FF_0000).unwrap();
        let filter = ColorMatrixFilter::new(&[
            1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 128.0,
        ])
        .unwrap();
        assert_eq!(apply_color_matrix(&source, &filter).pixels, vec![0x80FF_0000]);
    }

    #[test]
    fn convolution_sharpen_kernel() {
        let source = PixelBuffer::filled(3, 3, 0xFF64_6464).unwrap();
        let kernel = ConvolutionFilter::new(
            vec![0.0, -1.0, 0.0, -1.0, 5.0, -1.0, 0.0, -1.0, 0.0],
            3,
            3,
        )
        .unwrap();
        // Uniform field: sharpen keeps the centre value.
        assert_eq!(apply_convolution(&source, &kernel), source);
    }

    #[test]
    fn convolution_even_matrix_rejected() {
        assert!(ConvolutionFilter::new(vec![1.0; 4], 2, 2).is_err());
    }

    #[test]
    fn convolution_bias_clamps() {
        let source = PixelBuffer::filled(2, 2, 0xFF00_0000).unwrap();
        let mut kernel = ConvolutionFilter::new(vec![0.0; 9], 3, 3).unwrap();
        kernel.bias = 300.0;
        let result = apply_convolution(&source, &kernel);
        assert_eq!(result.pixels, vec![0xFF_FFFF_FF; 4]);
    }

    #[test]
    fn blur_single_axis() {
        let mut source = PixelBuffer::filled(3, 3, 0).unwrap();
        source.set(1, 1, 0xFFFF_0000).unwrap();
        let result = apply_blur(&source, &BlurFilter::new(2.0, 0.0, 1));
        // Horizontal only: row 1 spreads, other rows stay 0.
        assert_ne!(result.get(0, 1).unwrap(), 0);
        assert_eq!(result.get(0, 0).unwrap(), 0);
        assert_eq!(result.get(1, 0).unwrap(), 0);
    }

    #[test]
    fn drop_shadow_angle_90_degrees() {
        let mut source = PixelBuffer::filled(3, 3, 0).unwrap();
        source.set(1, 0, 0xFFFF_FFFF).unwrap();
        let filter = DropShadowFilter::new(1.0, 90.0, 0xFF00_0000, 1.0, 0.0, 0.0, 255.0, 1, false, false, false);
        let result = apply_drop_shadow(&source, &filter);
        assert_eq!(result.get(1, 1).unwrap(), 0xFF00_0000);
        assert_eq!(result.get(1, 0).unwrap(), 0xFF_FFFF_FF);
    }

    #[test]
    fn glow_inner_uses_complement() {
        let source = PixelBuffer::filled(1, 1, 0xFFFF_FFFF).unwrap();
        let inner = GlowFilter::new(0xFF00_0000, 1.0, 0.0, 0.0, 255.0, 1, true, false);
        // Fully opaque pixel: inner glow has nothing to show.
        assert_eq!(apply_glow(&source, &inner), source);
    }

    #[test]
    fn bevel_outer_and_knockout() {
        let mut source = PixelBuffer::filled(3, 1, 0).unwrap();
        source.set(1, 0, 0xFFFF_FFFF).unwrap();
        let bevel = BevelFilter::new(
            0xFF00_0000, 0xFFFF_FFFF, 1.0, 0.0, 255.0, 1, 0.0, 0.0, 1.0, 1.0, 0.5, 0.5, bitmap_filter_type::OUTER, true,
        )
        .unwrap();
        let result = apply_bevel(&source, &bevel);
        // Knockout clears the source contribution; the highlight
        // is still composited over it.
        assert_eq!(result.get(1, 0).unwrap(), 0xFF_FFFF_FF);
        assert_ne!(result.get(0, 0).unwrap(), 0);
    }

    #[test]
    fn gradient_bevel_validation() {
        assert!(GradientBevelFilter::new(0, 0, vec![0], vec![], vec![0], 0.0, 0.0, 0.0, 0.0, 1.0, 1, 1.0, 1.0, "inner", false).is_err());
        assert!(GradientBevelFilter::new(0, 0, vec![0], vec![1.0], vec![0], 0.0, 0.0, 0.0, 0.0, 1.0, 1, 1.0, 1.0, "weird", false).is_err());
    }

    #[test]
    fn displacement_blue_and_alpha_components() {
        let mut source = PixelBuffer::filled(3, 1, 0).unwrap();
        source.set(0, 0, 0xFFFF_0000).unwrap();
        source.set(1, 0, 0xFF00_FF00).unwrap();
        source.set(2, 0, 0xFF00_00FF).unwrap();
        // Blue 0 -> value -1, scale 1 -> shift -1; green 128
        // -> value ~0 so dy rounds to 0.
        let map = PixelBuffer::filled(3, 1, 0xFF00_8000).unwrap();
        let filter = DisplacementMapFilter::new(
            Some(map),
            (0.0, 0.0),
            displacement_map_filter_component::BLUE,
            displacement_map_filter_component::GREEN,
            displacement_map_filter_mode::WRAP,
            1.0,
            0,
            0.0,
        )
        .unwrap();
        let result = apply_displacement_map(&source, &filter);
        assert_eq!(result.get(1, 0).unwrap(), 0xFFFF_0000);
        assert_eq!(result.get(0, 0).unwrap(), 0);
    }

    #[test]
    fn generate_filter_rect_glow_and_bevel() {
        let input = Rect::new(0.0, 0.0, 10.0, 10.0);
        let glow = GlowFilter::new(0, 1.0, 4.0, 4.0, 1.0, 1, false, false);
        assert_eq!(
            generate_filter_rect(input, &BitmapFilter::Glow(glow)),
            Rect::new(-2.0, -2.0, 14.0, 14.0)
        );
        let bevel = BevelFilter::new(0, 0, 2.0, 0.0, 1.0, 1, 2.0, 2.0, 1.0, 1.0, 0.5, 0.5, "inner", false).unwrap();
        assert_eq!(
            generate_filter_rect(input, &BitmapFilter::Bevel(bevel)),
            Rect::new(-3.0, -1.0, 16.0, 12.0)
        );
    }

    #[test]
    fn shader_filter_extensions_in_rect() {
        let mut shader = ShaderFilter::new(Rc::new(|_| {}));
        shader.left_extension = 2;
        shader.right_extension = 3;
        shader.top_extension = 1;
        shader.bottom_extension = 1;
        assert_eq!(
            generate_filter_rect(Rect::new(0.0, 0.0, 10.0, 10.0), &BitmapFilter::Shader(shader)),
            Rect::new(-5.0, -2.0, 20.0, 14.0)
        );
    }

    #[test]
    fn filter_error_construction() {
        assert_eq!(
            FilterError::WrongType { parameter: "matrix".into(), expected: "20".into() }.to_string(),
            "Error #2005: Parameter matrix is of the incorrect type. Should be type 20."
        );
    }

    #[test]
    fn error_display() {
        assert!(FilterError::InvalidParameter("x").to_string().contains("#2004"));
        assert!(FilterError::IndexOutOfBounds("0".to_string()).to_string().contains("#2006"));
    }
}
