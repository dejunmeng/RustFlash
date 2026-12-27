//! Clean-room model of `flash.display.BitmapData.encode`
//! semantics, for later VM integration. Reference: Ruffle
//! `core/src/avm2/globals/flash/display/bitmap_data.rs`
//! (`encode`) and `core/src/bitmap/operations.rs`, plus the
//! `bitmapdata_encode` corpus test.
//!
//! Integration notes for `src/avm2.rs`:
//! * This module calls `avm2_png_codec::encode_png` /
//!   `encode_jpeg_rgb` via `extern crate avm2_png_codec` so
//!   it compiles standalone with rustc. When wiring both
//!   modules into `src/lib.rs`, replace that import with
//!   `crate::avm2_png_codec::{encode_jpeg_rgb, encode_png}`.
//! * The VM passes the *premultiplied* `0xAARRGGBB` pixel
//!   buffer; `encode_bitmap` un-premultiplies it before
//!   handing bytes to the codecs.
//! * `EncodeError` maps to Flash errors via `error_id()` /
//!   `error_class()`: Disposed -> ArgumentError #2015,
//!   NullRect/NullEncoder -> TypeError #2007,
//!   InvalidEncoder -> ArgumentError #2004,
//!   InvalidRect -> ArgumentError #2006,
//!   QualityOutOfRange -> RangeError #2006,
//!   TooLargeJpeg -> Error #3699.
//!
//! Error precedence (matches Ruffle / corpus "Error
//! precedence" section):
//!   1. disposed
//!   2. null rect
//!   3. null compressor
//!   4. invalid rect (zero/negative width or height, or no
//!      intersection with the bitmap after clipping)
//!   5. invalid compressor type
//!   6. JPEG quality outside `0..=100` (after `to_i32`)
//!   7. clipped JPEG region dimension > 65500
//!
//! PNG color type is decided by the *clipped region*: if any
//! pixel in the encoded region has alpha != 255 the output
//! is colorType 6 (RGBA), otherwise colorType 2 (RGB) — the
//! bitmap's `transparent` flag does not decide it. Un-
//! premultiplying uses the standard rounding formula
//! `(c * 255 + a / 2) / a`, clamped to 255 (Flash uses a
//! brute-force lookup table; values agree except for a few
//! low-alpha edge cases). JPEG ignores alpha and uses the
//! un-premultiplied RGB channels.
//!
//! Standalone testable with:
//!   rustc --edition 2021 --test src/avm2_bitmap_encode.rs
//!       --extern avm2_png_codec=<rlib built from
//!       src/avm2_png_codec.rs> -L dependency=/tmp

use crate::avm2_png_codec::{encode_jpeg_rgb, encode_png};
use std::fmt;

// ---------------------------------------------------------------------------
// Encoder options
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncoderOptions {
    Png { fast_compression: bool },
    Jpeg { quality: i32 },
    /// Any compressor object that is neither
    /// `PNGEncoderOptions` nor `JPEGEncoderOptions`.
    Invalid,
}

impl EncoderOptions {
    pub fn png(fast_compression: bool) -> EncoderOptions {
        EncoderOptions::Png {
            fast_compression,
        }
    }

    pub fn jpeg(quality: i32) -> EncoderOptions {
        EncoderOptions::Jpeg { quality }
    }
}

// ---------------------------------------------------------------------------
// Errors
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodeError {
    /// ArgumentError #2015: Invalid BitmapData.
    Disposed,
    /// TypeError #2007: Parameter rect must be non-null.
    NullRect,
    /// TypeError #2007: Parameter compressor must be non-null.
    NullEncoder,
    /// ArgumentError #2004: One of the parameters is invalid.
    InvalidEncoder,
    /// ArgumentError #2006: Invalid rectangle.
    InvalidRect,
    /// RangeError #2006: JPEG quality out of range.
    QualityOutOfRange,
    /// Error #3699: JPEG dimension exceeds 65500.
    TooLargeJpeg,
}

impl EncodeError {
    pub fn error_id(&self) -> u16 {
        match self {
            EncodeError::Disposed => 2015,
            EncodeError::NullRect | EncodeError::NullEncoder => 2007,
            EncodeError::InvalidEncoder => 2004,
            EncodeError::InvalidRect => 2006,
            EncodeError::QualityOutOfRange => 2006,
            EncodeError::TooLargeJpeg => 3699,
        }
    }

    pub fn error_class(&self) -> &'static str {
        match self {
            EncodeError::Disposed => "ArgumentError",
            EncodeError::NullRect | EncodeError::NullEncoder => "TypeError",
            EncodeError::InvalidEncoder => "ArgumentError",
            EncodeError::InvalidRect => "ArgumentError",
            EncodeError::QualityOutOfRange => "RangeError",
            EncodeError::TooLargeJpeg => "Error",
        }
    }
}

impl fmt::Display for EncodeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}: Error #{}",
            self.error_class(),
            self.error_id()
        )
    }
}

impl std::error::Error for EncodeError {}

// ---------------------------------------------------------------------------
// Encoding
// ---------------------------------------------------------------------------

/// Maximum JPEG dimension accepted by Flash's encoder
/// (libjpeg limit), checked against the *clipped* region.
pub const JPEG_MAX_DIMENSION: u32 = 65500;

/// Encode the clipped sub-rectangle of a premultiplied
/// `0xAARRGGBB` bitmap.
///
/// `rect` is `(x, y, width, height)` as Flash `Rectangle`
/// floats; `None` models a null rect argument. `transparent`
/// is the bitmap's `transparent` flag — kept for signature
/// compatibility but not used to choose the PNG color type
/// (the encoded region's pixels decide it).
pub fn encode_bitmap(
    disposed: bool,
    width: u32,
    height: u32,
    transparent: bool,
    pixels: &[u32],
    rect: Option<(f64, f64, f64, f64)>,
    encoder: Option<&EncoderOptions>,
) -> Result<Vec<u8>, EncodeError> {
    let _ = transparent; // color type is decided by region pixels.
    if disposed {
        return Err(EncodeError::Disposed);
    }
    let (rect_x, rect_y, rect_w, rect_h) = rect.ok_or(EncodeError::NullRect)?;
    let encoder = encoder.ok_or(EncodeError::NullEncoder)?;

    // Rectangle coordinates convert with truncation toward
    // zero, matching Ruffle's get_rectangle_x_y_width_height.
    let x = rect_x as i32;
    let y = rect_y as i32;
    let w = rect_w as i32;
    let h = rect_h as i32;
    if w <= 0 || h <= 0 {
        return Err(EncodeError::InvalidRect);
    }
    let x1 = x.max(0);
    let y1 = y.max(0);
    let x2 = (x + w).min(width as i32);
    let y2 = (y + h).min(height as i32);
    if x2 <= x1 || y2 <= y1 {
        return Err(EncodeError::InvalidRect);
    }
    let out_width = (x2 - x1) as u32;
    let out_height = (y2 - y1) as u32;

    match encoder {
        EncoderOptions::Invalid => return Err(EncodeError::InvalidEncoder),
        EncoderOptions::Jpeg { quality } => {
            if !(0..=100).contains(quality) {
                return Err(EncodeError::QualityOutOfRange);
            }
            if out_width > JPEG_MAX_DIMENSION || out_height > JPEG_MAX_DIMENSION {
                return Err(EncodeError::TooLargeJpeg);
            }
        }
        EncoderOptions::Png { .. } => {}
    }

    if pixels.len() < (width as usize) * (height as usize) {
        return Err(EncodeError::InvalidRect);
    }

    let mut straight: Vec<u32> = Vec::with_capacity((out_width * out_height) as usize);
    let mut has_alpha = false;
    for row in y1..y2 {
        for col in x1..x2 {
            let premultiplied = pixels[(row as usize) * width as usize + col as usize];
            if premultiplied >> 24 != 0xFF {
                has_alpha = true;
            }
            straight.push(unpremultiply(premultiplied));
        }
    }

    match encoder {
        EncoderOptions::Png { fast_compression } => encode_png(
            out_width,
            out_height,
            &straight,
            has_alpha,
            *fast_compression,
        )
        .map_err(|_| EncodeError::InvalidRect),
        EncoderOptions::Jpeg { quality } => {
            let mut rgb = Vec::with_capacity((out_width * out_height * 3) as usize);
            for &pixel in &straight {
                rgb.push(((pixel >> 16) & 0xFF) as u8);
                rgb.push(((pixel >> 8) & 0xFF) as u8);
                rgb.push((pixel & 0xFF) as u8);
            }
            Ok(encode_jpeg_rgb(out_width, out_height, &rgb, *quality as u8))
        }
        EncoderOptions::Invalid => unreachable!(),
    }
}

/// Un-premultiply a premultiplied `0xAARRGGBB` pixel to
/// straight alpha. Alpha 0 yields fully transparent black.
pub fn unpremultiply(premultiplied: u32) -> u32 {
    let a = premultiplied >> 24;
    if a == 0 {
        return 0;
    }
    let unpremultiply_channel = |channel: u32| -> u32 {
        ((channel * 255 + a / 2) / a).min(255)
    };
    (a << 24)
        | (unpremultiply_channel((premultiplied >> 16) & 0xFF) << 16)
        | (unpremultiply_channel((premultiplied >> 8) & 0xFF) << 8)
        | unpremultiply_channel(premultiplied & 0xFF)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn opaque_pixels(width: usize, height: usize) -> Vec<u32> {
        (0..width * height)
            .map(|i| {
                0xFF00_0000
                    | (((i * 37) % 256) as u32) << 16
                    | (((i * 91) % 256) as u32) << 8
                    | ((i * 53) % 256) as u32
            })
            .collect()
    }

    fn png_color_type(bytes: &[u8]) -> u8 {
        // IHDR: signature(8) + len(4) + type(4) + w(4) + h(4)
        // + bitDepth(1) + colorType(1)
        bytes[25]
    }

    fn png_dims(bytes: &[u8]) -> (u32, u32) {
        (
            u32::from_be_bytes(bytes[16..20].try_into().unwrap()),
            u32::from_be_bytes(bytes[20..24].try_into().unwrap()),
        )
    }

    fn encode_png_rect(
        pixels: &[u32],
        width: u32,
        height: u32,
        rect: Option<(f64, f64, f64, f64)>,
    ) -> Result<Vec<u8>, EncodeError> {
        encode_bitmap(false, width, height, true, pixels, rect, Some(&EncoderOptions::png(false)))
    }

    #[test]
    fn png_full_and_subrect() {
        let pixels = opaque_pixels(20, 20);
        let full = encode_png_rect(&pixels, 20, 20, Some((0.0, 0.0, 20.0, 20.0))).unwrap();
        assert_eq!(png_dims(&full), (20, 20));
        assert_eq!(png_color_type(&full), 2); // all opaque
        let sub = encode_png_rect(&pixels, 20, 20, Some((2.0, 3.0, 5.0, 7.0))).unwrap();
        assert_eq!(png_dims(&sub), (5, 7));
    }

    #[test]
    fn png_color_type_decided_by_region_alpha() {
        let mut pixels = vec![0xFF00_00FFu32; 64]; // 8x8, all opaque
        let full = encode_png_rect(&pixels, 8, 8, Some((0.0, 0.0, 8.0, 8.0))).unwrap();
        assert_eq!(png_color_type(&full), 2);
        pixels[7 * 8 + 7] = 0x0000_0000; // transparent at (7,7)
        let sub = encode_png_rect(&pixels, 8, 8, Some((0.0, 0.0, 4.0, 4.0))).unwrap();
        assert_eq!(png_color_type(&sub), 2); // (7,7) outside subrect
        let full = encode_png_rect(&pixels, 8, 8, Some((0.0, 0.0, 8.0, 8.0))).unwrap();
        assert_eq!(png_color_type(&full), 6);
        pixels[7 * 8 + 7] = 0xFEFF_0000; // alpha 254 still non-opaque
        let full = encode_png_rect(&pixels, 8, 8, Some((0.0, 0.0, 8.0, 8.0))).unwrap();
        assert_eq!(png_color_type(&full), 6);
    }

    #[test]
    fn rect_clipping_partial_and_negative_origin() {
        let pixels = opaque_pixels(20, 20);
        let partial = encode_png_rect(&pixels, 20, 20, Some((15.0, 15.0, 20.0, 20.0))).unwrap();
        assert_eq!(png_dims(&partial), (5, 5));
        let negative = encode_png_rect(&pixels, 20, 20, Some((-5.0, -5.0, 10.0, 10.0))).unwrap();
        assert_eq!(png_dims(&negative), (5, 5));
    }

    #[test]
    fn rect_validation_errors() {
        let pixels = opaque_pixels(20, 20);
        for rect in [
            (0.0, 0.0, 0.0, 5.0),
            (0.0, 0.0, 5.0, 0.0),
            (0.0, 0.0, -5.0, 5.0),
            (10.0, 0.0, -5.0, 5.0),
            (100.0, 100.0, 10.0, 10.0),
        ] {
            assert_eq!(
                encode_png_rect(&pixels, 20, 20, Some(rect)),
                Err(EncodeError::InvalidRect),
                "rect {rect:?}"
            );
        }
    }

    #[test]
    fn jpeg_quality_bounds() {
        let pixels = opaque_pixels(4, 4);
        for quality in [0, 1, 100] {
            let encoded = encode_bitmap(
                false,
                4,
                4,
                false,
                &pixels,
                Some((0.0, 0.0, 4.0, 4.0)),
                Some(&EncoderOptions::jpeg(quality)),
            )
            .unwrap();
            assert_eq!(&encoded[0..2], &[0xFF, 0xD8]);
        }
        for quality in [101, -1, 2147483647] {
            assert_eq!(
                encode_bitmap(
                    false,
                    4,
                    4,
                    false,
                    &pixels,
                    Some((0.0, 0.0, 4.0, 4.0)),
                    Some(&EncoderOptions::jpeg(quality)),
                ),
                Err(EncodeError::QualityOutOfRange),
                "quality {quality}"
            );
        }
    }

    #[test]
    fn jpeg_too_large() {
        let pixels = vec![0xFF00_FF00u32; 65501];
        assert_eq!(
            encode_bitmap(
                false,
                65501,
                1,
                false,
                &pixels,
                Some((0.0, 0.0, 65501.0, 1.0)),
                Some(&EncoderOptions::jpeg(80)),
            ),
            Err(EncodeError::TooLargeJpeg)
        );
        // 65500 is allowed (codec will encode a huge row).
        let pixels = vec![0xFF00_FF00u32; 65500];
        let encoded = encode_bitmap(
            false,
            65500,
            1,
            false,
            &pixels,
            Some((0.0, 0.0, 65500.0, 1.0)),
            Some(&EncoderOptions::jpeg(80)),
        )
        .unwrap();
        assert_eq!(&encoded[0..2], &[0xFF, 0xD8]);
    }

    #[test]
    fn error_precedence() {
        let pixels = opaque_pixels(20, 20);
        let rect = Some((0.0, 0.0, 5.0, 5.0));
        // Disposed wins over everything.
        assert_eq!(
            encode_bitmap(true, 20, 20, false, &pixels, None, None),
            Err(EncodeError::Disposed)
        );
        assert_eq!(
            encode_bitmap(true, 20, 20, false, &pixels, rect, Some(&EncoderOptions::jpeg(101))),
            Err(EncodeError::Disposed)
        );
        // Null rect wins over compressor problems.
        assert_eq!(
            encode_bitmap(false, 20, 20, false, &pixels, None, Some(&EncoderOptions::jpeg(101))),
            Err(EncodeError::NullRect)
        );
        assert_eq!(
            encode_bitmap(false, 20, 20, false, &pixels, None, None),
            Err(EncodeError::NullRect)
        );
        assert_eq!(
            encode_bitmap(false, 20, 20, false, &pixels, None, Some(&EncoderOptions::Invalid)),
            Err(EncodeError::NullRect)
        );
        // Null compressor wins over rect validation.
        assert_eq!(
            encode_bitmap(
                false,
                20,
                20,
                false,
                &pixels,
                Some((10.0, 0.0, -5.0, 5.0)),
                None
            ),
            Err(EncodeError::NullEncoder)
        );
        // Invalid rect wins over invalid compressor / quality.
        assert_eq!(
            encode_bitmap(
                false,
                20,
                20,
                false,
                &pixels,
                Some((10.0, 0.0, -5.0, 5.0)),
                Some(&EncoderOptions::Invalid)
            ),
            Err(EncodeError::InvalidRect)
        );
        assert_eq!(
            encode_bitmap(
                false,
                20,
                20,
                false,
                &pixels,
                Some((10.0, 0.0, -5.0, 5.0)),
                Some(&EncoderOptions::jpeg(101))
            ),
            Err(EncodeError::InvalidRect)
        );
        assert_eq!(
            encode_bitmap(
                false,
                20,
                20,
                false,
                &pixels,
                Some((100.0, 100.0, 5.0, 5.0)),
                Some(&EncoderOptions::Invalid)
            ),
            Err(EncodeError::InvalidRect)
        );
        // Invalid compressor with a valid rect.
        assert_eq!(
            encode_bitmap(false, 20, 20, false, &pixels, rect, Some(&EncoderOptions::Invalid)),
            Err(EncodeError::InvalidEncoder)
        );
        // Quality wins over too-large.
        let huge = vec![0xFF00_FF00u32; 65501];
        assert_eq!(
            encode_bitmap(
                false,
                65501,
                1,
                false,
                &huge,
                Some((0.0, 0.0, 65501.0, 1.0)),
                Some(&EncoderOptions::jpeg(101))
            ),
            Err(EncodeError::QualityOutOfRange)
        );
    }

    #[test]
    fn error_ids_and_classes() {
        assert_eq!((EncodeError::Disposed.error_id(), EncodeError::Disposed.error_class()), (2015, "ArgumentError"));
        assert_eq!((EncodeError::NullRect.error_id(), EncodeError::NullRect.error_class()), (2007, "TypeError"));
        assert_eq!((EncodeError::NullEncoder.error_id(), EncodeError::NullEncoder.error_class()), (2007, "TypeError"));
        assert_eq!((EncodeError::InvalidEncoder.error_id(), EncodeError::InvalidEncoder.error_class()), (2004, "ArgumentError"));
        assert_eq!((EncodeError::InvalidRect.error_id(), EncodeError::InvalidRect.error_class()), (2006, "ArgumentError"));
        assert_eq!((EncodeError::QualityOutOfRange.error_id(), EncodeError::QualityOutOfRange.error_class()), (2006, "RangeError"));
        assert_eq!((EncodeError::TooLargeJpeg.error_id(), EncodeError::TooLargeJpeg.error_class()), (3699, "Error"));
    }

    #[test]
    fn unpremultiply_roundtrip() {
        assert_eq!(unpremultiply(0xFF12_3456), 0xFF12_3456);
        assert_eq!(unpremultiply(0x0000_0000), 0x0000_0000);
        // Alpha 128, premultiplied channel 64 -> ~128 straight.
        let straight = unpremultiply(0x8040_0000);
        assert!((straight >> 16 & 0xFF) >= 127 && (straight >> 16 & 0xFF) <= 129);
        assert_eq!(straight >> 24, 0x80);
    }

    #[test]
    fn png_fast_and_default_both_decode() {
        let pixels = opaque_pixels(9, 9);
        for fast in [false, true] {
            let encoded = encode_bitmap(
                false,
                9,
                9,
                false,
                &pixels,
                Some((0.0, 0.0, 9.0, 9.0)),
                Some(&EncoderOptions::png(fast)),
            )
            .unwrap();
            assert_eq!(png_color_type(&encoded), 2);
            assert_eq!(&encoded[0..8], &crate::avm2_png_codec::PNG_SIGNATURE);
        }
    }
}
