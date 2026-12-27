//! Clean-room parameter models for the AS3 `flash.filters`
//! `BitmapFilter` family and `flash.geom.ColorTransform`.
//!
//! These are *parameter models only*: they reproduce the
//! constructor defaults, field semantics, validation, and
//! clamping of the playerglobal classes (as implemented in
//! Ruffle's `flash/filters/*.as` and `flash/geom/
//! ColorTransform.as`), without rendering anything.
//!
//! Clamping follows the task specification: `blurX`/`blurY`
//! into `[0, 255]`, `quality` into `[1, 15]`, applied in
//! constructors. `ColorMatrixFilter` stores its 5x4 matrix as
//! `f32` (AS3 `Number` arguments are truncated on assignment),
//! and `matrix` get/set always copy the array.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_bitmap_filters.rs`.

use std::fmt;

/// `flash.filters.BitmapFilterQuality` constants.
pub mod quality {
    pub const LOW: i32 = 0;
    pub const MEDIUM: i32 = 1;
    pub const HIGH: i32 = 2;
    pub const MAXIMUM: i32 = 3;
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterError {
    InvalidMatrixLength { expected: usize, got: usize },
    MismatchedGradientArrays { colors: usize, alphas: usize, ratios: usize },
    EmptyGradientArrays,
    InvalidGradientType(String),
    RatioOutOfRange(u32),
}

impl fmt::Display for FilterError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FilterError::InvalidMatrixLength { expected, got } => {
                write!(f, "ColorMatrixFilter matrix must have {expected} elements, got {got}.")
            }
            FilterError::MismatchedGradientArrays {
                colors,
                alphas,
                ratios,
            } => write!(
                f,
                "Gradient filter arrays must have the same length: colors={colors}, alphas={alphas}, ratios={ratios}."
            ),
            FilterError::EmptyGradientArrays => {
                write!(f, "Gradient filter arrays must not be empty.")
            }
            FilterError::InvalidGradientType(value) => {
                write!(f, "Invalid gradient filter type \"{value}\".")
            }
            FilterError::RatioOutOfRange(value) => {
                write!(f, "Gradient ratio {value} out of range [0, 255].")
            }
        }
    }
}

impl std::error::Error for FilterError {}

/// Clamp a blur radius into the AS3 range `[0, 255]`.
pub fn clamp_blur(value: f64) -> f64 {
    value.clamp(0.0, 255.0)
}

/// Clamp a filter quality into `[1, 15]`.
pub fn clamp_quality(value: i32) -> i32 {
    value.clamp(1, 15)
}

/// Clamp an alpha into `[0, 1]`.
pub fn clamp_alpha(value: f64) -> f64 {
    value.clamp(0.0, 1.0)
}

/// Clamp a strength into `[0, 255]` (Flash `strength` range).
pub fn clamp_strength(value: f64) -> f64 {
    value.clamp(0.0, 255.0)
}

// ---------------------------------------------------------------------------
// ColorMatrixFilter
// ---------------------------------------------------------------------------

/// 5x4 color matrix, row-major, offsets in the 5th column:
/// `out_r = m[0]*r + m[1]*g + m[2]*b + m[3]*a + m[4]`, etc.
pub type ColorMatrix = [f32; 20];

pub fn identity_matrix() -> ColorMatrix {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 0.0,
        1.0, 0.0,
    ]
}

/// Grayscale matrix using the Flash-documented luma weights.
pub fn grayscale_matrix() -> ColorMatrix {
    let r = 0.3f32;
    let g = 0.59f32;
    let b = 0.11f32;
    [r, g, b, 0.0, 0.0, r, g, b, 0.0, 0.0, r, g, b, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0]
}

/// Invert all four channels.
pub fn invert_matrix() -> ColorMatrix {
    [
        -1.0, 0.0, 0.0, 0.0, 255.0, 0.0, -1.0, 0.0, 0.0, 255.0, 0.0, 0.0, -1.0, 0.0, 255.0, 0.0,
        0.0, 0.0, -1.0, 255.0,
    ]
}

/// Brighten by `amount` (added to every channel offset).
pub fn brightness_matrix(amount: f32) -> ColorMatrix {
    let mut m = identity_matrix();
    m[4] = amount;
    m[9] = amount;
    m[14] = amount;
    m[19] = amount;
    m
}

/// Scale all four channels by `factor`.
pub fn contrast_matrix(factor: f32) -> ColorMatrix {
    let mut m = identity_matrix();
    m[0] = factor;
    m[6] = factor;
    m[12] = factor;
    m[16] = factor;
    m
}

#[derive(Clone, Debug, PartialEq)]
pub struct ColorMatrixFilter {
    matrix: ColorMatrix,
}

impl Default for ColorMatrixFilter {
    fn default() -> ColorMatrixFilter {
        ColorMatrixFilter {
            matrix: identity_matrix(),
        }
    }
}

impl ColorMatrixFilter {
    /// Identity matrix when `matrix` is `None`. `f64` entries
    /// are truncated to `f32` on assignment.
    pub fn new(matrix: Option<Vec<f64>>) -> Result<ColorMatrixFilter, FilterError> {
        match matrix {
            None => Ok(ColorMatrixFilter::default()),
            Some(values) => {
                if values.len() != 20 {
                    return Err(FilterError::InvalidMatrixLength {
                        expected: 20,
                        got: values.len(),
                    });
                }
                let mut matrix = identity_matrix();
                for (slot, value) in matrix.iter_mut().zip(values) {
                    *slot = value as f32;
                }
                Ok(ColorMatrixFilter { matrix })
            }
        }
    }

    /// Returns a copy of the matrix.
    pub fn matrix(&self) -> ColorMatrix {
        self.matrix
    }

    pub fn set_matrix(&mut self, values: &[f64]) -> Result<(), FilterError> {
        if values.len() != 20 {
            return Err(FilterError::InvalidMatrixLength {
                expected: 20,
                got: values.len(),
            });
        }
        for (slot, value) in self.matrix.iter_mut().zip(values) {
            *slot = *value as f32;
        }
        Ok(())
    }

    pub fn clone_filter(&self) -> ColorMatrixFilter {
        ColorMatrixFilter {
            matrix: self.matrix,
        }
    }

    /// Apply the matrix to an `(r, g, b, a)` pixel.
    pub fn apply(&self, pixel: [f32; 4]) -> [f32; 4] {
        let m = &self.matrix;
        let [r, g, b, a] = pixel;
        [
            m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4],
            m[5] * r + m[6] * g + m[7] * b + m[8] * a + m[9],
            m[10] * r + m[11] * g + m[12] * b + m[13] * a + m[14],
            m[15] * r + m[16] * g + m[17] * b + m[18] * a + m[19],
        ]
    }
}

// ---------------------------------------------------------------------------
// BlurFilter
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BlurFilter {
    pub blur_x: f64,
    pub blur_y: f64,
    pub quality: i32,
}

impl Default for BlurFilter {
    fn default() -> BlurFilter {
        BlurFilter {
            blur_x: 4.0,
            blur_y: 4.0,
            quality: 1,
        }
    }
}

impl BlurFilter {
    /// AS3 signature: `BlurFilter(blurX = 4, blurY = 4, quality = 1)`.
    pub fn new(blur_x: f64, blur_y: f64, quality: i32) -> BlurFilter {
        BlurFilter {
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            quality: clamp_quality(quality),
        }
    }

    pub fn clone_filter(&self) -> BlurFilter {
        *self
    }
}

// ---------------------------------------------------------------------------
// DropShadowFilter
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DropShadowFilter {
    pub distance: f64,
    pub angle: f64,
    pub color: u32,
    pub alpha: f64,
    pub blur_x: f64,
    pub blur_y: f64,
    pub strength: f64,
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
            quality: 1,
            inner: false,
            knockout: false,
            hide_object: false,
        }
    }
}

impl DropShadowFilter {
    /// AS3 order: distance, angle, color, alpha, blurX, blurY,
    /// strength, quality, inner, knockout, hideObject.
    pub fn new(
        distance: f64,
        angle: f64,
        color: u32,
        alpha: f64,
        blur_x: f64,
        blur_y: f64,
        strength: f64,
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

    pub fn clone_filter(&self) -> DropShadowFilter {
        *self
    }
}

// ---------------------------------------------------------------------------
// GlowFilter
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GlowFilter {
    pub color: u32,
    pub alpha: f64,
    pub blur_x: f64,
    pub blur_y: f64,
    pub strength: f64,
    pub quality: i32,
    pub inner: bool,
    pub knockout: bool,
}

impl Default for GlowFilter {
    fn default() -> GlowFilter {
        GlowFilter {
            color: 0xFF00_00,
            alpha: 1.0,
            blur_x: 6.0,
            blur_y: 6.0,
            strength: 2.0,
            quality: 1,
            inner: false,
            knockout: false,
        }
    }
}

impl GlowFilter {
    /// AS3 order: color, alpha, blurX, blurY, strength, quality,
    /// inner, knockout.
    pub fn new(
        color: u32,
        alpha: f64,
        blur_x: f64,
        blur_y: f64,
        strength: f64,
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

    pub fn clone_filter(&self) -> GlowFilter {
        *self
    }
}

// ---------------------------------------------------------------------------
// BevelFilter
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BevelType {
    Inner,
    Outer,
    Full,
}

impl BevelType {
    pub fn as_str(&self) -> &'static str {
        match self {
            BevelType::Inner => "inner",
            BevelType::Outer => "outer",
            BevelType::Full => "full",
        }
    }

    pub fn parse(value: &str) -> Result<BevelType, FilterError> {
        match value {
            "inner" => Ok(BevelType::Inner),
            "outer" => Ok(BevelType::Outer),
            "full" => Ok(BevelType::Full),
            _ => Err(FilterError::InvalidGradientType(value.to_string())),
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct BevelFilter {
    pub distance: f64,
    pub angle: f64,
    pub highlight_color: u32,
    pub highlight_alpha: f64,
    pub shadow_color: u32,
    pub shadow_alpha: f64,
    pub blur_x: f64,
    pub blur_y: f64,
    pub strength: f64,
    pub quality: i32,
    pub filter_type: BevelType,
    pub knockout: bool,
}

impl Default for BevelFilter {
    fn default() -> BevelFilter {
        BevelFilter {
            distance: 4.0,
            angle: 45.0,
            highlight_color: 0xFF_FFFF,
            highlight_alpha: 1.0,
            shadow_color: 0x000000,
            shadow_alpha: 1.0,
            blur_x: 4.0,
            blur_y: 4.0,
            strength: 1.0,
            quality: 1,
            filter_type: BevelType::Inner,
            knockout: false,
        }
    }
}

impl BevelFilter {
    /// AS3 order: distance, angle, highlightColor, highlightAlpha,
    /// shadowColor, shadowAlpha, blurX, blurY, strength, quality,
    /// type, knockout.
    pub fn new(
        distance: f64,
        angle: f64,
        highlight_color: u32,
        highlight_alpha: f64,
        shadow_color: u32,
        shadow_alpha: f64,
        blur_x: f64,
        blur_y: f64,
        strength: f64,
        quality: i32,
        filter_type: BevelType,
        knockout: bool,
    ) -> BevelFilter {
        BevelFilter {
            distance,
            angle,
            highlight_color,
            highlight_alpha: clamp_alpha(highlight_alpha),
            shadow_color,
            shadow_alpha: clamp_alpha(shadow_alpha),
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            filter_type,
            knockout,
        }
    }

    pub fn clone_filter(&self) -> BevelFilter {
        self.clone()
    }
}

// ---------------------------------------------------------------------------
// Gradient filters
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GradientFilterType {
    Inner,
    Outer,
    ForColorTransform,
}

impl GradientFilterType {
    pub fn as_str(&self) -> &'static str {
        match self {
            GradientFilterType::Inner => "inner",
            GradientFilterType::Outer => "outer",
            GradientFilterType::ForColorTransform => "forColorTransform",
        }
    }

    pub fn parse(value: &str) -> Result<GradientFilterType, FilterError> {
        match value {
            "inner" => Ok(GradientFilterType::Inner),
            "outer" => Ok(GradientFilterType::Outer),
            "forColorTransform" => Ok(GradientFilterType::ForColorTransform),
            _ => Err(FilterError::InvalidGradientType(value.to_string())),
        }
    }
}

fn validate_gradient_arrays(
    colors: &[u32],
    alphas: &[f64],
    ratios: &[u32],
) -> Result<(), FilterError> {
    if colors.is_empty() && alphas.is_empty() && ratios.is_empty() {
        return Err(FilterError::EmptyGradientArrays);
    }
    if colors.len() != alphas.len() || alphas.len() != ratios.len() {
        return Err(FilterError::MismatchedGradientArrays {
            colors: colors.len(),
            alphas: alphas.len(),
            ratios: ratios.len(),
        });
    }
    for &ratio in ratios {
        if ratio > 255 {
            return Err(FilterError::RatioOutOfRange(ratio));
        }
    }
    Ok(())
}

fn default_gradient_colors() -> Vec<u32> {
    vec![0xFF00_00, 0x00FF_00, 0x0000FF]
}

fn default_gradient_alphas() -> Vec<f64> {
    vec![1.0, 1.0, 1.0]
}

fn default_gradient_ratios() -> Vec<u32> {
    vec![0, 128, 255]
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientGlowFilter {
    pub distance: f64,
    pub angle: f64,
    pub colors: Vec<u32>,
    pub alphas: Vec<f64>,
    pub ratios: Vec<u32>,
    pub blur_x: f64,
    pub blur_y: f64,
    pub strength: f64,
    pub quality: i32,
    pub filter_type: GradientFilterType,
    pub knockout: bool,
}

impl Default for GradientGlowFilter {
    fn default() -> GradientGlowFilter {
        GradientGlowFilter {
            distance: 4.0,
            angle: 45.0,
            colors: default_gradient_colors(),
            alphas: default_gradient_alphas(),
            ratios: default_gradient_ratios(),
            blur_x: 4.0,
            blur_y: 4.0,
            strength: 1.0,
            quality: 1,
            filter_type: GradientFilterType::Inner,
            knockout: false,
        }
    }
}

impl GradientGlowFilter {
    /// AS3 order: distance, angle, colors, alphas, ratios,
    /// blurX, blurY, strength, quality, type, knockout.
    pub fn new(
        distance: f64,
        angle: f64,
        colors: Vec<u32>,
        alphas: Vec<f64>,
        ratios: Vec<u32>,
        blur_x: f64,
        blur_y: f64,
        strength: f64,
        quality: i32,
        filter_type: GradientFilterType,
        knockout: bool,
    ) -> Result<GradientGlowFilter, FilterError> {
        validate_gradient_arrays(&colors, &alphas, &ratios)?;
        Ok(GradientGlowFilter {
            distance,
            angle,
            colors,
            alphas: alphas
                .into_iter()
                .map(clamp_alpha)
                .collect(),
            ratios,
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            filter_type,
            knockout,
        })
    }

    pub fn clone_filter(&self) -> GradientGlowFilter {
        self.clone()
    }
}

#[derive(Clone, Debug, PartialEq)]
pub struct GradientBevelFilter {
    pub distance: f64,
    pub angle: f64,
    pub colors: Vec<u32>,
    pub alphas: Vec<f64>,
    pub ratios: Vec<u32>,
    pub blur_x: f64,
    pub blur_y: f64,
    pub strength: f64,
    pub quality: i32,
    pub filter_type: GradientFilterType,
    pub knockout: bool,
}

impl Default for GradientBevelFilter {
    fn default() -> GradientBevelFilter {
        GradientBevelFilter {
            distance: 4.0,
            angle: 45.0,
            colors: default_gradient_colors(),
            alphas: default_gradient_alphas(),
            ratios: default_gradient_ratios(),
            blur_x: 4.0,
            blur_y: 4.0,
            strength: 1.0,
            quality: 1,
            filter_type: GradientFilterType::Inner,
            knockout: false,
        }
    }
}

impl GradientBevelFilter {
    pub fn new(
        distance: f64,
        angle: f64,
        colors: Vec<u32>,
        alphas: Vec<f64>,
        ratios: Vec<u32>,
        blur_x: f64,
        blur_y: f64,
        strength: f64,
        quality: i32,
        filter_type: GradientFilterType,
        knockout: bool,
    ) -> Result<GradientBevelFilter, FilterError> {
        validate_gradient_arrays(&colors, &alphas, &ratios)?;
        Ok(GradientBevelFilter {
            distance,
            angle,
            colors,
            alphas: alphas.into_iter().map(clamp_alpha).collect(),
            ratios,
            blur_x: clamp_blur(blur_x),
            blur_y: clamp_blur(blur_y),
            strength: clamp_strength(strength),
            quality: clamp_quality(quality),
            filter_type,
            knockout,
        })
    }

    pub fn clone_filter(&self) -> GradientBevelFilter {
        self.clone()
    }
}

// ---------------------------------------------------------------------------
// ColorTransform
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ColorTransform {
    pub red_multiplier: f64,
    pub green_multiplier: f64,
    pub blue_multiplier: f64,
    pub alpha_multiplier: f64,
    pub red_offset: f64,
    pub green_offset: f64,
    pub blue_offset: f64,
    pub alpha_offset: f64,
}

impl Default for ColorTransform {
    fn default() -> ColorTransform {
        ColorTransform {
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
}

impl ColorTransform {
    /// AS3 order: redMultiplier, greenMultiplier, blueMultiplier,
    /// alphaMultiplier, redOffset, greenOffset, blueOffset,
    /// alphaOffset.
    pub fn new(
        red_multiplier: f64,
        green_multiplier: f64,
        blue_multiplier: f64,
        alpha_multiplier: f64,
        red_offset: f64,
        green_offset: f64,
        blue_offset: f64,
        alpha_offset: f64,
    ) -> ColorTransform {
        ColorTransform {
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

    /// RGB color packed from the three channel offsets, each
    /// truncated to an integer first (AS3 `<<` semantics).
    pub fn color(&self) -> u32 {
        ((self.red_offset as i32) << 16) as u32
            | ((self.green_offset as i32) << 8) as u32
            | (self.blue_offset as i32) as u32
    }

    pub fn set_color(&mut self, new_color: u32) {
        self.red_multiplier = 0.0;
        self.green_multiplier = 0.0;
        self.blue_multiplier = 0.0;
        self.red_offset = ((new_color >> 16) & 0xFF) as f64;
        self.green_offset = ((new_color >> 8) & 0xFF) as f64;
        self.blue_offset = (new_color & 0xFF) as f64;
    }

    /// Compose so that applying `self` then `second` equals the
    /// combined transform (AS3 order).
    pub fn concat(&mut self, second: &ColorTransform) {
        self.alpha_offset += self.alpha_multiplier * second.alpha_offset;
        self.alpha_multiplier *= second.alpha_multiplier;
        self.red_offset += self.red_multiplier * second.red_offset;
        self.red_multiplier *= second.red_multiplier;
        self.green_offset += self.green_multiplier * second.green_offset;
        self.green_multiplier *= second.green_multiplier;
        self.blue_offset += self.blue_multiplier * second.blue_offset;
        self.blue_multiplier *= second.blue_multiplier;
    }

    pub fn apply(&self, pixel: [f64; 4]) -> [f64; 4] {
        [
            pixel[0] * self.red_multiplier + self.red_offset,
            pixel[1] * self.green_multiplier + self.green_offset,
            pixel[2] * self.blue_multiplier + self.blue_offset,
            pixel[3] * self.alpha_multiplier + self.alpha_offset,
        ]
    }

    pub fn clone_filter(&self) -> ColorTransform {
        *self
    }

    pub fn equals(&self, other: &ColorTransform) -> bool {
        self == other
    }
}

impl fmt::Display for ColorTransform {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "(redMultiplier={}, greenMultiplier={}, blueMultiplier={}, alphaMultiplier={}, redOffset={}, greenOffset={}, blueOffset={}, alphaOffset={})",
            self.red_multiplier,
            self.green_multiplier,
            self.blue_multiplier,
            self.alpha_multiplier,
            self.red_offset,
            self.green_offset,
            self.blue_offset,
            self.alpha_offset
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // ---- ColorMatrixFilter ----

    #[test]
    fn color_matrix_default_is_identity() {
        let filter = ColorMatrixFilter::new(None).unwrap();
        assert_eq!(filter.matrix(), identity_matrix());
        assert_eq!(filter.apply([10.0, 20.0, 30.0, 40.0]), [10.0, 20.0, 30.0, 40.0]);
    }

    #[test]
    fn color_matrix_truncates_to_f32() {
        let values: Vec<f64> = (0..20).map(|i| i as f64 + 0.5).collect();
        let filter = ColorMatrixFilter::new(Some(values)).unwrap();
        assert_eq!(filter.matrix()[0], 0.5f32);
        assert_eq!(filter.matrix()[19], 19.5f32);
        // f64 -> f32 rounding, not exact decimal preservation.
        let mut values = vec![0.1f64; 20];
        values[0] = 1.1;
        let filter = ColorMatrixFilter::new(Some(values)).unwrap();
        assert_eq!(filter.matrix()[0], 1.1f32);
    }

    #[test]
    fn color_matrix_rejects_wrong_length() {
        assert!(matches!(
            ColorMatrixFilter::new(Some(vec![1.0; 19])),
            Err(FilterError::InvalidMatrixLength { expected: 20, got: 19 })
        ));
        let mut filter = ColorMatrixFilter::new(None).unwrap();
        assert!(filter.set_matrix(&[1.0; 21]).is_err());
        // Failed set leaves the matrix untouched.
        assert_eq!(filter.matrix(), identity_matrix());
    }

    #[test]
    fn color_matrix_getter_returns_copy() {
        let mut filter = ColorMatrixFilter::new(None).unwrap();
        let mut copy = filter.matrix();
        copy[0] = 99.0;
        let _ = copy;
        assert_eq!(filter.matrix()[0], 1.0);
        // set_matrix copies too: mutating the source slice
        // afterwards has no effect.
        let mut values = vec![1.0f64; 20];
        filter.set_matrix(&values).unwrap();
        values[0] = 42.0;
        assert_eq!(filter.matrix()[0], 1.0);
    }

    #[test]
    fn color_matrix_apply_and_helpers() {
        let filter = ColorMatrixFilter {
            matrix: grayscale_matrix(),
        };
        let out = filter.apply([100.0, 100.0, 100.0, 255.0]);
        assert!((out[0] - 100.0).abs() < 1e-3);
        let filter = ColorMatrixFilter {
            matrix: invert_matrix(),
        };
        assert_eq!(filter.apply([0.0, 255.0, 10.0, 255.0]), [255.0, 0.0, 245.0, 0.0]);
        let filter = ColorMatrixFilter {
            matrix: brightness_matrix(10.0),
        };
        assert_eq!(filter.apply([1.0, 2.0, 3.0, 4.0]), [11.0, 12.0, 13.0, 14.0]);
        let filter = ColorMatrixFilter {
            matrix: contrast_matrix(2.0),
        };
        assert_eq!(filter.apply([1.0, 2.0, 3.0, 4.0]), [2.0, 4.0, 6.0, 8.0]);
        let clone = filter.clone_filter();
        assert_eq!(clone, filter);
    }

    // ---- BlurFilter ----

    #[test]
    fn blur_defaults_and_clamping() {
        let filter = BlurFilter::default();
        assert_eq!((filter.blur_x, filter.blur_y, filter.quality), (4.0, 4.0, 1));
        let filter = BlurFilter::new(300.0, -5.0, 99);
        assert_eq!((filter.blur_x, filter.blur_y, filter.quality), (255.0, 0.0, 15));
        let filter = BlurFilter::new(10.0, 20.0, 0);
        assert_eq!(filter.quality, 1);
        assert_eq!(BlurFilter::new(1.0, 2.0, 3).clone_filter(), BlurFilter::new(1.0, 2.0, 3));
    }

    // ---- DropShadowFilter ----

    #[test]
    fn dropshadow_defaults() {
        let filter = DropShadowFilter::default();
        assert_eq!(
            (
                filter.distance,
                filter.angle,
                filter.color,
                filter.alpha,
                filter.blur_x,
                filter.blur_y,
                filter.strength,
                filter.quality
            ),
            (4.0, 45.0, 0, 1.0, 4.0, 4.0, 1.0, 1)
        );
        assert!(!filter.inner && !filter.knockout && !filter.hide_object);
    }

    #[test]
    fn dropshadow_clamps_and_clone() {
        let filter = DropShadowFilter::new(4.0, 45.0, 0x112233, 2.0, 999.0, -1.0, 300.0, 99, true, true, true);
        assert_eq!(filter.alpha, 1.0);
        assert_eq!(filter.blur_x, 255.0);
        assert_eq!(filter.blur_y, 0.0);
        assert_eq!(filter.strength, 255.0);
        assert_eq!(filter.quality, 15);
        assert_eq!(filter.clone_filter(), filter);
    }

    // ---- GlowFilter ----

    #[test]
    fn glow_defaults_and_clamps() {
        let filter = GlowFilter::default();
        assert_eq!(filter.color, 0xFF00_00);
        assert_eq!((filter.alpha, filter.blur_x, filter.blur_y, filter.strength, filter.quality), (1.0, 6.0, 6.0, 2.0, 1));
        let filter = GlowFilter::new(0x00FF00, -1.0, 300.0, 300.0, -2.0, 0, true, false);
        assert_eq!(filter.alpha, 0.0);
        assert_eq!(filter.strength, 0.0);
        assert_eq!(filter.quality, 1);
        assert!(filter.inner && !filter.knockout);
        assert_eq!(filter.clone_filter(), filter);
    }

    // ---- BevelFilter ----

    #[test]
    fn bevel_defaults() {
        let filter = BevelFilter::default();
        assert_eq!(filter.distance, 4.0);
        assert_eq!(filter.angle, 45.0);
        assert_eq!(filter.highlight_color, 0xFF_FFFF);
        assert_eq!(filter.highlight_alpha, 1.0);
        assert_eq!(filter.shadow_color, 0x000000);
        assert_eq!(filter.shadow_alpha, 1.0);
        assert_eq!((filter.blur_x, filter.blur_y, filter.strength, filter.quality), (4.0, 4.0, 1.0, 1));
        assert_eq!(filter.filter_type, BevelType::Inner);
        assert!(!filter.knockout);
    }

    #[test]
    fn bevel_type_parse_and_clamps() {
        assert_eq!(BevelType::parse("inner"), Ok(BevelType::Inner));
        assert_eq!(BevelType::parse("outer"), Ok(BevelType::Outer));
        assert_eq!(BevelType::parse("full"), Ok(BevelType::Full));
        assert!(BevelType::parse("bogus").is_err());
        let filter = BevelFilter::new(4.0, 45.0, 0xFFFFFF, 5.0, 0, -1.0, 300.0, 300.0, 1.0, 16, BevelType::Outer, true);
        assert_eq!(filter.highlight_alpha, 1.0);
        assert_eq!(filter.shadow_alpha, 0.0);
        assert_eq!(filter.blur_x, 255.0);
        assert_eq!(filter.quality, 15);
        assert_eq!(filter.clone_filter(), filter);
    }

    // ---- GradientGlowFilter ----

    #[test]
    fn gradient_glow_defaults() {
        let filter = GradientGlowFilter::default();
        assert_eq!(filter.colors, vec![0xFF00_00, 0x00FF_00, 0x0000FF]);
        assert_eq!(filter.alphas, vec![1.0, 1.0, 1.0]);
        assert_eq!(filter.ratios, vec![0, 128, 255]);
        assert_eq!((filter.distance, filter.angle, filter.blur_x, filter.blur_y, filter.strength, filter.quality), (4.0, 45.0, 4.0, 4.0, 1.0, 1));
        assert_eq!(filter.filter_type, GradientFilterType::Inner);
    }

    #[test]
    fn gradient_glow_validation() {
        assert!(matches!(
            GradientGlowFilter::new(4.0, 45.0, vec![0xFF0000], vec![1.0, 1.0], vec![0], 4.0, 4.0, 1.0, 1, GradientFilterType::Inner, false),
            Err(FilterError::MismatchedGradientArrays { .. })
        ));
        assert!(matches!(
            GradientGlowFilter::new(4.0, 45.0, vec![], vec![], vec![], 4.0, 4.0, 1.0, 1, GradientFilterType::Inner, false),
            Err(FilterError::EmptyGradientArrays)
        ));
        assert!(matches!(
            GradientGlowFilter::new(4.0, 45.0, vec![0xFF0000], vec![1.0], vec![256], 4.0, 4.0, 1.0, 1, GradientFilterType::Inner, false),
            Err(FilterError::RatioOutOfRange(256))
        ));
        let filter = GradientGlowFilter::new(4.0, 45.0, vec![0xFF0000], vec![2.0], vec![0], 300.0, 4.0, 1.0, 99, GradientFilterType::Outer, true).unwrap();
        assert_eq!(filter.alphas, vec![1.0]);
        assert_eq!(filter.blur_x, 255.0);
        assert_eq!(filter.quality, 15);
        assert_eq!(filter.clone_filter(), filter);
    }

    #[test]
    fn gradient_type_parse() {
        assert_eq!(GradientFilterType::parse("forColorTransform"), Ok(GradientFilterType::ForColorTransform));
        assert!(GradientFilterType::parse("full").is_err());
        assert_eq!(GradientFilterType::ForColorTransform.as_str(), "forColorTransform");
    }

    // ---- GradientBevelFilter ----

    #[test]
    fn gradient_bevel_defaults() {
        let filter = GradientBevelFilter::default();
        assert_eq!(filter.colors, vec![0xFF00_00, 0x00FF_00, 0x0000FF]);
        assert_eq!(filter.filter_type, GradientFilterType::Inner);
        assert_eq!(filter.alphas, vec![1.0, 1.0, 1.0]);
        assert_eq!(filter.ratios, vec![0, 128, 255]);
    }

    #[test]
    fn gradient_bevel_new_valid() {
        let filter = GradientBevelFilter::new(
            2.0, 90.0, vec![0xFF_FFFF, 0x000000], vec![0.5, 1.0], vec![0, 255], 8.0, 8.0, 2.0, 2,
            GradientFilterType::Outer, false,
        )
        .unwrap();
        assert_eq!(filter.colors, vec![0xFF_FFFF, 0x000000]);
        assert_eq!(filter.alphas, vec![0.5, 1.0]);
        assert_eq!(filter.filter_type, GradientFilterType::Outer);
        assert_eq!(filter.clone_filter(), filter);
        assert!(GradientBevelFilter::new(4.0, 45.0, vec![1], vec![1.0], vec![300], 4.0, 4.0, 1.0, 1, GradientFilterType::Inner, false).is_err());
    }

    // ---- ColorTransform ----

    #[test]
    fn colortransform_defaults_and_apply() {
        let ct = ColorTransform::default();
        assert_eq!((ct.red_multiplier, ct.alpha_multiplier, ct.red_offset), (1.0, 1.0, 0.0));
        assert_eq!(ct.apply([10.0, 20.0, 30.0, 40.0]), [10.0, 20.0, 30.0, 40.0]);
        let ct = ColorTransform::new(2.0, 2.0, 2.0, 0.5, 5.0, 5.0, 5.0, 1.0);
        assert_eq!(ct.apply([10.0, 20.0, 30.0, 40.0]), [25.0, 45.0, 65.0, 21.0]);
    }

    #[test]
    fn colortransform_color_getter_setter() {
        let ct = ColorTransform::new(1.0, 1.0, 1.0, 1.0, 255.0, 128.0, 0.0, 0.0);
        assert_eq!(ct.color(), 0xFF80_00);
        let mut ct = ColorTransform::default();
        ct.set_color(0x112233);
        assert_eq!((ct.red_multiplier, ct.green_multiplier, ct.blue_multiplier), (0.0, 0.0, 0.0));
        assert_eq!((ct.red_offset, ct.green_offset, ct.blue_offset), (17.0, 34.0, 51.0));
        assert_eq!(ct.color(), 0x112233);
    }

    #[test]
    fn colortransform_concat() {
        let mut first = ColorTransform::new(2.0, 2.0, 2.0, 2.0, 10.0, 10.0, 10.0, 10.0);
        let second = ColorTransform::new(3.0, 3.0, 3.0, 3.0, 1.0, 2.0, 3.0, 4.0);
        first.concat(&second);
        assert_eq!(first.red_multiplier, 6.0);
        assert_eq!(first.red_offset, 10.0 + 2.0 * 1.0);
        assert_eq!(first.green_offset, 10.0 + 2.0 * 2.0);
        assert_eq!(first.alpha_multiplier, 6.0);
        assert_eq!(first.alpha_offset, 10.0 + 2.0 * 4.0);
        // AS3 concat: `second` is applied first, then `this`.
        let pixel = [1.0, 2.0, 3.0, 4.0];
        let sequential = ColorTransform::new(2.0, 2.0, 2.0, 2.0, 10.0, 10.0, 10.0, 10.0)
            .apply(second.apply(pixel));
        assert_eq!(first.apply(pixel), sequential);
    }

    #[test]
    fn colortransform_tostring_and_equals() {
        let ct = ColorTransform::default();
        assert_eq!(
            ct.to_string(),
            "(redMultiplier=1, greenMultiplier=1, blueMultiplier=1, alphaMultiplier=1, redOffset=0, greenOffset=0, blueOffset=0, alphaOffset=0)"
        );
        assert!(ct.equals(&ColorTransform::default()));
        assert!(!ct.equals(&ColorTransform::new(2.0, 1.0, 1.0, 1.0, 0.0, 0.0, 0.0, 0.0)));
    }

    #[test]
    fn clamp_helpers() {
        assert_eq!(clamp_blur(-1.0), 0.0);
        assert_eq!(clamp_blur(256.0), 255.0);
        assert_eq!(clamp_blur(12.5), 12.5);
        assert_eq!(clamp_quality(0), 1);
        assert_eq!(clamp_quality(16), 15);
        assert_eq!(quality::MEDIUM, 1);
        assert_eq!(quality::MAXIMUM, 3);
    }
}
