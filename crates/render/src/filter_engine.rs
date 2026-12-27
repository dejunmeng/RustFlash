//! CPU implementation of the SWF / AVM2 display-object filter pipeline.
//!
//! Ground truth is Ruffle (`tools/ruffle_ref`):
//! * filter record layouts and flags: `swf/src/types/*.rs`, mirrored by the
//!   `crate::swf` filter types parsed in `src/swf/parser.rs`,
//! * compositing semantics: `render/wgpu/shaders/filter/*.wgsl`
//!   (`glow.wgsl`, `bevel.wgsl`, `blur.wgsl`, `color_matrix.wgsl`) and the
//!   drop-shadow wrapper `render/wgpu/src/filters/drop_shadow.rs`
//!   ("Drop shadow is just Glow with an offset").
//!
//! `GradientGlow` / `GradientBevel` / `Convolution` have no Ruffle GPU
//! backend (they are unsupported in `render/wgpu/src/filters.rs`), so those
//! follow the Flash authoring model; the ramp/edge conventions are
//! documented on the individual functions.
//!
//! All `apply_*` entry points operate on an [`RgbaBuf`] which may hold
//! straight (non-premultiplied) or premultiplied RGBA8 pixels; the filter
//! math itself runs on premultiplied floats [`Px`] exactly like the shaders
//! (blur and glow/bevel operate premultiplied; convolution and the color
//! matrix operate on straight channels, as in Flash's BitmapFilter model).
//!
//! Blur sampling outside the buffer is transparent (zero), matching Ruffle's
//! padded render targets which are cleared to transparent; callers wanting
//! the full filter spill should pad the buffer first (see
//! [`filter_padding`]).

use crate::swf::{
    BevelFilter, BlurFilter, ColorMatrixFilter, ConvolutionFilter, DropShadowFilter, Filter, Fixed8,
    GlowFilter, GradientFilter, GradientRecord,
};

// ---------------------------------------------------------------------------
// Pixel types
// ---------------------------------------------------------------------------

/// Premultiplied RGBA pixel in floats, components `(r, g, b, a)` in `0..=1`.
/// This is the working format of the Ruffle filter shaders.
pub type Px = [f32; 4];

#[inline]
fn saturate(v: f32) -> f32 {
    v.clamp(0.0, 1.0)
}

/// Convert a straight 0xAARRGGBB color into a premultiplied [`Px`].
pub fn color_px(argb: u32) -> Px {
    let a = ((argb >> 24) & 0xFF) as f32 / 255.0;
    let r = ((argb >> 16) & 0xFF) as f32 / 255.0;
    let g = ((argb >> 8) & 0xFF) as f32 / 255.0;
    let b = (argb & 0xFF) as f32 / 255.0;
    [r * a, g * a, b * a, a]
}

/// RGBA8 pixel buffer. `data` stores RGBA byte rows; `premultiplied`
/// records how the bytes are laid out so the engine accepts both
/// conventions and converts at the filter boundaries.
#[derive(Clone, Debug, PartialEq)]
pub struct RgbaBuf {
    pub width: u32,
    pub height: u32,
    pub data: Vec<u8>,
    pub premultiplied: bool,
}

impl RgbaBuf {
    /// Transparent black buffer with straight (non-premultiplied) alpha.
    pub fn new(width: u32, height: u32) -> Self {
        RgbaBuf {
            width,
            height,
            data: vec![0; (width * height * 4) as usize],
            premultiplied: false,
        }
    }

    /// Transparent black buffer with premultiplied alpha.
    pub fn premultiplied(width: u32, height: u32) -> Self {
        RgbaBuf {
            premultiplied: true,
            ..Self::new(width, height)
        }
    }

    /// Wrap straight (non-premultiplied) RGBA8 rows.
    pub fn from_rgba(width: u32, height: u32, data: Vec<u8>) -> Self {
        RgbaBuf {
            width,
            height,
            data,
            premultiplied: false,
        }
    }

    /// Wrap premultiplied RGBA8 rows.
    pub fn from_premultiplied_rgba(width: u32, height: u32, data: Vec<u8>) -> Self {
        RgbaBuf {
            width,
            height,
            data,
            premultiplied: true,
        }
    }

    /// Uniform buffer filled with one straight RGBA color.
    pub fn filled(width: u32, height: u32, rgba: [u8; 4]) -> Self {
        let mut buf = Self::new(width, height);
        for px in buf.data.chunks_exact_mut(4) {
            px.copy_from_slice(&rgba);
        }
        buf
    }

    pub fn is_premultiplied(&self) -> bool {
        self.premultiplied
    }

    /// Raw stored pixel (in the buffer's own convention).
    pub fn get(&self, x: u32, y: u32) -> [u8; 4] {
        let i = ((y * self.width + x) * 4) as usize;
        [self.data[i], self.data[i + 1], self.data[i + 2], self.data[i + 3]]
    }

    /// Pixel converted to straight (non-premultiplied) RGBA8.
    pub fn get_straight(&self, x: u32, y: u32) -> [u8; 4] {
        let p = self.get(x, y);
        if !self.premultiplied {
            return p;
        }
        let a = p[3] as f32;
        if a <= 0.0 {
            return [0, 0, 0, 0];
        }
        let un = |c: u8| ((c as f32 * 255.0 / a).round().clamp(0.0, 255.0)) as u8;
        [un(p[0]), un(p[1]), un(p[2]), p[3]]
    }

    /// Set a pixel from a straight RGBA color (converted as needed).
    pub fn set_straight(&mut self, x: u32, y: u32, rgba: [u8; 4]) {
        let i = ((y * self.width + x) * 4) as usize;
        if self.premultiplied {
            let a = rgba[3] as f32 / 255.0;
            let pm = |c: u8| ((c as f32 * a).round().clamp(0.0, 255.0)) as u8;
            self.data[i] = pm(rgba[0]);
            self.data[i + 1] = pm(rgba[1]);
            self.data[i + 2] = pm(rgba[2]);
            self.data[i + 3] = rgba[3];
        } else {
            self.data[i..i + 4].copy_from_slice(&rgba);
        }
    }

    /// Convert to premultiplied float pixels (the engine's working format).
    pub fn to_px(&self) -> Vec<Px> {
        let mut out = Vec::with_capacity((self.width * self.height) as usize);
        for c in self.data.chunks_exact(4) {
            let a = f32::from(c[3]) / 255.0;
            if self.premultiplied {
                out.push([
                    f32::from(c[0]) / 255.0,
                    f32::from(c[1]) / 255.0,
                    f32::from(c[2]) / 255.0,
                    a,
                ]);
            } else {
                out.push([
                    f32::from(c[0]) / 255.0 * a,
                    f32::from(c[1]) / 255.0 * a,
                    f32::from(c[2]) / 255.0 * a,
                    a,
                ]);
            }
        }
        out
    }

    /// Write premultiplied float pixels back, converting to the buffer's
    /// own convention with round-to-nearest 8-bit quantization.
    pub fn write_px(&mut self, px: &[Px]) {
        let q = |v: f32| (v * 255.0).round().clamp(0.0, 255.0) as u8;
        for (i, p) in px.iter().enumerate() {
            let o = i * 4;
            if self.premultiplied {
                self.data[o] = q(p[0]);
                self.data[o + 1] = q(p[1]);
                self.data[o + 2] = q(p[2]);
                self.data[o + 3] = q(p[3]);
            } else {
                let a = p[3];
                if a <= 0.0 {
                    self.data[o] = 0;
                    self.data[o + 1] = 0;
                    self.data[o + 2] = 0;
                    self.data[o + 3] = 0;
                } else {
                    self.data[o] = q(p[0] / a);
                    self.data[o + 1] = q(p[1] / a);
                    self.data[o + 2] = q(p[2] / a);
                    self.data[o + 3] = q(a);
                }
            }
        }
    }

    /// Straight channels as floats in `0..=255` (convolution working set).
    fn straight255(&self) -> Vec<[f32; 4]> {
        let mut out = Vec::with_capacity((self.width * self.height) as usize);
        for c in self.data.chunks_exact(4) {
            let a = f32::from(c[3]);
            if self.premultiplied && a > 0.0 {
                out.push([
                    f32::from(c[0]) * 255.0 / a,
                    f32::from(c[1]) * 255.0 / a,
                    f32::from(c[2]) * 255.0 / a,
                    a,
                ]);
            } else if self.premultiplied {
                out.push([0.0, 0.0, 0.0, 0.0]);
            } else {
                out.push([
                    f32::from(c[0]),
                    f32::from(c[1]),
                    f32::from(c[2]),
                    f32::from(c[3]),
                ]);
            }
        }
        out
    }

    /// Write straight `0..=255` float channels back in the buffer's own
    /// convention.
    fn write_straight255(&mut self, px: &[[f32; 4]]) {
        let q = |v: f32| v.round().clamp(0.0, 255.0) as u8;
        for (i, p) in px.iter().enumerate() {
            let o = i * 4;
            if self.premultiplied {
                let a = p[3] / 255.0;
                self.data[o] = q(p[0] * a);
                self.data[o + 1] = q(p[1] * a);
                self.data[o + 2] = q(p[2] * a);
                self.data[o + 3] = q(p[3]);
            } else {
                self.data[o] = q(p[0]);
                self.data[o + 1] = q(p[1]);
                self.data[o + 2] = q(p[2]);
                self.data[o + 3] = q(p[3]);
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Blur (port of blur.wgsl + blur.rs)
// ---------------------------------------------------------------------------

/// One directional box-blur pass matching Ruffle's `blur.wgsl`:
/// a fractional box kernel of width `full_size`, with the two extreme
/// samples weighted `alpha`, `2m + 1` full-weight samples in the middle,
/// divided by `full_size` and quantized to 1/255 steps (`floor(x*255)/255`
/// imitates Flash's fixed-point math, exactly like the shader).
///
/// Samples outside the buffer count as transparent (zero).
pub fn blur_box_pass(
    src: &[Px],
    dst: &mut [Px],
    width: u32,
    height: u32,
    full_size: f32,
    horizontal: bool,
) {
    let (w, h) = (width as usize, height as usize);
    if src.len() != w * h || dst.len() != src.len() {
        return;
    }
    if full_size <= 1.0 {
        dst.copy_from_slice(src);
        return;
    }
    let radius = (full_size - 1.0) / 2.0;
    let m = radius.ceil() - 1.0;
    let alpha = ((radius - m) * 255.0).floor() / 255.0;
    let m = m.max(0.0) as i64;
    let alpha = alpha as f64;
    let full = f64::from(full_size);

    let (lines, len) = if horizontal { (h, w) } else { (w, h) };
    let mut prefix = vec![[0.0f64; 4]; len + 1];
    let mut line = vec![[0.0f32; 4]; len];
    for l in 0..lines {
        // Gather one line (row or column).
        for i in 0..len {
            line[i] = if horizontal {
                src[l * w + i]
            } else {
                src[i * w + l]
            };
        }
        for i in 0..len {
            let p = prefix[i];
            let s = line[i];
            prefix[i + 1] = [
                p[0] + f64::from(s[0]),
                p[1] + f64::from(s[1]),
                p[2] + f64::from(s[2]),
                p[3] + f64::from(s[3]),
            ];
        }
        for x in 0..len {
            let xi = x as i64;
            let lo = (xi - m).max(0) as usize;
            let hi = ((xi + m).min(len as i64 - 1)) as usize;
            let mut acc = if lo <= hi {
                let a = prefix[lo];
                let b = prefix[hi + 1];
                [b[0] - a[0], b[1] - a[1], b[2] - a[2], b[3] - a[3]]
            } else {
                [0.0; 4]
            };
            let end_lo = xi - m - 1;
            let end_hi = xi + m + 1;
            if end_lo >= 0 {
                let s = line[end_lo as usize];
                acc[0] += f64::from(s[0]) * alpha;
                acc[1] += f64::from(s[1]) * alpha;
                acc[2] += f64::from(s[2]) * alpha;
                acc[3] += f64::from(s[3]) * alpha;
            }
            if (end_hi as usize) < len {
                let s = line[end_hi as usize];
                acc[0] += f64::from(s[0]) * alpha;
                acc[1] += f64::from(s[1]) * alpha;
                acc[2] += f64::from(s[2]) * alpha;
                acc[3] += f64::from(s[3]) * alpha;
            }
            let q = |v: f64| ((v / full * 255.0).floor() / 255.0) as f32;
            let out = [q(acc[0]), q(acc[1]), q(acc[2]), q(acc[3])];
            if horizontal {
                dst[l * w + x] = out;
            } else {
                dst[x * w + l] = out;
            }
        }
    }
}

/// Run `passes` blur iterations (each: one horizontal pass with `blur_x`,
/// one vertical pass with `blur_y`, both skipped when `<= 1`), matching
/// Ruffle's `BlurFilter::apply` loop and the shaders' kernel math.
pub fn blur_px(src: &[Px], width: u32, height: u32, blur_x: f32, blur_y: f32, passes: u8) -> Vec<Px> {
    let mut a = src.to_vec();
    let mut b = vec![[0.0; 4]; a.len()];
    for _ in 0..passes {
        if blur_x > 1.0 {
            blur_box_pass(&a, &mut b, width, height, blur_x, true);
            std::mem::swap(&mut a, &mut b);
        }
        if blur_y > 1.0 {
            blur_box_pass(&a, &mut b, width, height, blur_y, false);
            std::mem::swap(&mut a, &mut b);
        }
    }
    a
}

/// Bilinear sample of a premultiplied buffer at integer-grid coordinates
/// (integer values hit pixel centers exactly); outside reads transparent,
/// matching the shaders' out-of-source blur reads.
fn sample_px_bilinear(buf: &[Px], width: u32, height: u32, gx: f32, gy: f32) -> Px {
    if width == 0 || height == 0 {
        return [0.0; 4];
    }
    let x0 = gx.floor();
    let y0 = gy.floor();
    let fx = gx - x0;
    let fy = gy - y0;
    let mut acc = [0.0f32; 4];
    for j in 0..2i64 {
        for i in 0..2i64 {
            let xi = x0 as i64 + i;
            let yi = y0 as i64 + j;
            if xi < 0 || yi < 0 || xi >= width as i64 || yi >= height as i64 {
                continue;
            }
            let wx = if i == 0 { 1.0 - fx } else { fx };
            let wy = if j == 0 { 1.0 - fy } else { fy };
            let wt = wx * wy;
            if wt == 0.0 {
                continue;
            }
            let p = buf[(yi as u32 * width + xi as u32) as usize];
            for k in 0..4 {
                acc[k] += p[k] * wt;
            }
        }
    }
    acc
}

fn sample_alpha_bilinear(buf: &[Px], width: u32, height: u32, gx: f32, gy: f32) -> f32 {
    sample_px_bilinear(buf, width, height, gx, gy)[3]
}

// ---------------------------------------------------------------------------
// Gradient ramp (GradientGlow / GradientBevel color mapping)
// ---------------------------------------------------------------------------

/// Sample a filter gradient ramp at `t` (`0..=1` maps to ratio `0..=255`).
/// Returns straight RGBA in `0..=1`. Colors are interpolated in straight
/// space between the surrounding records by ratio; before the first record
/// the first color is used, after the last record the last one.
pub fn sample_gradient(records: &[GradientRecord], t: f32) -> [f32; 4] {
    if records.is_empty() {
        return [0.0; 4];
    }
    let to_px = |c: u32| -> [f32; 4] {
        [
            ((c >> 16) & 0xFF) as f32 / 255.0,
            ((c >> 8) & 0xFF) as f32 / 255.0,
            (c & 0xFF) as f32 / 255.0,
            ((c >> 24) & 0xFF) as f32 / 255.0,
        ]
    };
    let r = saturate(t) * 255.0;
    if r <= f32::from(records[0].ratio) {
        return to_px(records[0].color);
    }
    let last = records.len() - 1;
    if r >= f32::from(records[last].ratio) {
        return to_px(records[last].color);
    }
    for w in records.windows(2) {
        let (a, b) = (w[0], w[1]);
        let (ra, rb) = (f32::from(a.ratio), f32::from(b.ratio));
        if r >= ra && r <= rb {
            let frac = if rb > ra { (r - ra) / (rb - ra) } else { 0.0 };
            let ca = to_px(a.color);
            let cb = to_px(b.color);
            return [
                ca[0] + (cb[0] - ca[0]) * frac,
                ca[1] + (cb[1] - ca[1]) * frac,
                ca[2] + (cb[2] - ca[2]) * frac,
                ca[3] + (cb[3] - ca[3]) * frac,
            ];
        }
    }
    to_px(records[last].color)
}

/// Gradient ramp position for a blurred-alpha field value `f` (the
/// pre-strength coverage: blurred alpha for outer glow, `1 - blur` for
/// inner glow, `|blur_left - blur_right|` for bevel bands).
///
/// Convention (Flash: the gradient runs across the effect band, ratio 0 at
/// the object edge and 255 at the band's far end). The edge sits at
/// `f = 0.5`, so the position is `1 - 2f` everywhere; the glow helpers
/// below express that in terms of the blurred coverage `b`.
fn gradient_position(b: f32, inner: bool) -> f32 {
    if inner {
        saturate(2.0 * b - 1.0) // field = 1 - b
    } else {
        saturate(1.0 - 2.0 * b) // field = b
    }
}

fn gradient_color_px(records: &[GradientRecord], t: f32) -> Px {
    let c = sample_gradient(records, t);
    [c[0] * c[3], c[1] * c[3], c[2] * c[3], c[3]]
}

// ---------------------------------------------------------------------------
// Glow / drop shadow (port of glow.wgsl + drop_shadow.rs)
// ---------------------------------------------------------------------------

/// Shared core of GlowFilter and DropShadowFilter: exactly the fragment
/// math of `glow.wgsl`, with the blurred alpha sampled at
/// `pixel + blur_offset` (drop shadow passes `(-dx, -dy)`, which shifts the
/// shadow by `(+dx, +dy)`).
///
/// `color_at` receives the blurred coverage `b` and returns the (possibly
/// gradient) filter color as premultiplied [`Px`].
#[allow(clippy::too_many_arguments)]
fn glow_composite(
    src: &[Px],
    blurred: &[Px],
    width: u32,
    height: u32,
    blur_offset: (f32, f32),
    strength: f32,
    inner: bool,
    knockout: bool,
    composite_source: bool,
    color_at: &dyn Fn(f32) -> Px,
) -> Vec<Px> {
    let mut out = vec![[0.0; 4]; src.len()];
    for y in 0..height {
        for x in 0..width {
            let i = (y * width + x) as usize;
            let b = sample_alpha_bilinear(
                blurred,
                width,
                height,
                x as f32 + blur_offset.0,
                y as f32 + blur_offset.1,
            );
            let dest = src[i];
            let field = if inner { 1.0 - b } else { b };
            let s = saturate(field * strength);
            let c = color_at(b);
            let alpha = c[3] * s;
            let rgb = [c[0] * s, c[1] * s, c[2] * s];
            out[i] = if inner {
                if knockout || !composite_source {
                    // [NA] Yes it's intentional that !composite_source is
                    // different for inner/outer. Just Flash things.
                    [
                        rgb[0] * dest[3],
                        rgb[1] * dest[3],
                        rgb[2] * dest[3],
                        alpha * dest[3],
                    ]
                } else {
                    [
                        rgb[0] * dest[3] + dest[0] * (1.0 - alpha),
                        rgb[1] * dest[3] + dest[1] * (1.0 - alpha),
                        rgb[2] * dest[3] + dest[2] * (1.0 - alpha),
                        alpha * dest[3] + dest[3] * (1.0 - alpha),
                    ]
                }
            } else if knockout {
                [
                    rgb[0] * (1.0 - dest[3]),
                    rgb[1] * (1.0 - dest[3]),
                    rgb[2] * (1.0 - dest[3]),
                    alpha * (1.0 - dest[3]),
                ]
            } else if composite_source {
                [
                    rgb[0] * (1.0 - dest[3]) + dest[0],
                    rgb[1] * (1.0 - dest[3]) + dest[1],
                    rgb[2] * (1.0 - dest[3]) + dest[2],
                    alpha * (1.0 - dest[3]) + dest[3],
                ]
            } else {
                [rgb[0], rgb[1], rgb[2], alpha]
            };
        }
    }
    out
}

/// Blur the source and return the premultiplied result used for the alpha
/// height field (`Ruffle`: `BlurFilter` on the source texture, or the source
/// itself when the blur is a no-op).
fn blurred_alpha_field(src: &[Px], w: u32, h: u32, blur_x: f32, blur_y: f32, passes: u8) -> Vec<Px> {
    blur_px(src, w, h, blur_x, blur_y, passes)
}

/// Apply a `BlurFilter` in place.
pub fn apply_blur(buf: &mut RgbaBuf, f: &BlurFilter) {
    if f.impotent() {
        return;
    }
    let src = buf.to_px();
    let out = blur_px(&src, buf.width, buf.height, f.blur_x.to_f32(), f.blur_y.to_f32(), f.num_passes());
    buf.write_px(&out);
}

/// Apply a `GlowFilter` in place (glow.wgsl).
pub fn apply_glow(buf: &mut RgbaBuf, f: &GlowFilter) {
    let src = buf.to_px();
    let blurred = blurred_alpha_field(
        &src,
        buf.width,
        buf.height,
        f.blur_x.to_f32(),
        f.blur_y.to_f32(),
        f.num_passes(),
    );
    let color = color_px(f.color);
    let out = glow_composite(
        &src,
        &blurred,
        buf.width,
        buf.height,
        (0.0, 0.0),
        f.strength.to_f32(),
        f.is_inner(),
        f.is_knockout(),
        f.composite_source(),
        &|_| color,
    );
    buf.write_px(&out);
}

/// Apply a `DropShadowFilter` in place: "Drop shadow is just Glow with an
/// offset" (drop_shadow.rs), the shadow shifted by
/// `(cos(angle) * distance, sin(angle) * distance)`.
pub fn apply_drop_shadow(buf: &mut RgbaBuf, f: &DropShadowFilter) {
    let src = buf.to_px();
    let blurred = blurred_alpha_field(
        &src,
        buf.width,
        buf.height,
        f.blur_x.to_f32(),
        f.blur_y.to_f32(),
        f.num_passes(),
    );
    let angle = f.angle.to_f32();
    let distance = f.distance.to_f32();
    let dx = angle.cos() * distance;
    let dy = angle.sin() * distance;
    let color = color_px(f.color);
    let out = glow_composite(
        &src,
        &blurred,
        buf.width,
        buf.height,
        (-dx, -dy),
        f.strength.to_f32(),
        f.is_inner(),
        f.is_knockout(),
        f.composite_source(),
        &|_| color,
    );
    buf.write_px(&out);
}

/// Apply a `GradientGlowFilter` in place. Same core as [`apply_glow`], but
/// the glow color comes from the filter's ramp: the ramp runs across the
/// effect band with ratio 0 at the object edge and 255 at the band's far
/// end (see [`gradient_position`]; Ruffle has no GPU implementation for
/// gradient filters, so this follows the Flash authoring model).
pub fn apply_gradient_glow(buf: &mut RgbaBuf, f: &GradientFilter) {
    let src = buf.to_px();
    let blurred = blurred_alpha_field(
        &src,
        buf.width,
        buf.height,
        f.blur_x.to_f32(),
        f.blur_y.to_f32(),
        f.num_passes(),
    );
    let inner = f.is_inner();
    let records = f.colors.as_slice();
    let out = glow_composite(
        &src,
        &blurred,
        buf.width,
        buf.height,
        (0.0, 0.0),
        f.strength.to_f32(),
        inner,
        f.is_knockout(),
        f.composite_source(),
        &|b| gradient_color_px(records, gradient_position(b, inner)),
    );
    buf.write_px(&out);
}

// ---------------------------------------------------------------------------
// Bevel / gradient bevel (port of bevel.wgsl + bevel.rs)
// ---------------------------------------------------------------------------

/// Shared core of BevelFilter and GradientBevelFilter: the fragment math of
/// `bevel.wgsl`. The blurred alpha is sampled at `pixel + offset` (the
/// "left"/highlight side) and `pixel - offset` (the "right"/shadow side),
/// with `offset = (cos(angle) * distance, sin(angle) * distance)`.
///
/// `highlight_at` / `shadow_at` map a ramp position to premultiplied
/// colors; plain bevels use constant closures.
#[allow(clippy::too_many_arguments)]
fn bevel_composite(
    src: &[Px],
    blurred: &[Px],
    width: u32,
    height: u32,
    offset: (f32, f32),
    strength: f32,
    inner: bool,
    outer: bool,
    knockout: bool,
    composite_source: bool,
    highlight_at: &dyn Fn(f32) -> Px,
    shadow_at: &dyn Fn(f32) -> Px,
) -> Vec<Px> {
    let _ = composite_source; // bevel.wgsl never branches on it, but Flash sets the flag
    let mut out = vec![[0.0; 4]; src.len()];
    for y in 0..height {
        for x in 0..width {
            let i = (y * width + x) as usize;
            let bl = sample_alpha_bilinear(
                blurred,
                width,
                height,
                x as f32 + offset.0,
                y as f32 + offset.1,
            );
            let br = sample_alpha_bilinear(
                blurred,
                width,
                height,
                x as f32 - offset.0,
                y as f32 - offset.1,
            );
            let diff_h = bl - br;
            let diff_s = br - bl;
            let highlight_alpha = saturate(diff_h * strength);
            let shadow_alpha = saturate(diff_s * strength);
            // Ramp position: same edge-anchored mapping as the glow ramp,
            // with the band field |blur_left - blur_right| in place of the
            // blurred coverage (ratio 0 at the object edge).
            let h = highlight_at(saturate(1.0 - 2.0 * diff_h.abs()));
            let s = shadow_at(saturate(1.0 - 2.0 * diff_s.abs()));
            let glow = [
                h[0] * highlight_alpha + s[0] * shadow_alpha,
                h[1] * highlight_alpha + s[1] * shadow_alpha,
                h[2] * highlight_alpha + s[2] * shadow_alpha,
                h[3] * highlight_alpha + s[3] * shadow_alpha,
            ];
            let dest = src[i];
            let inv_ga = 1.0 - glow[3];
            out[i] = if inner && outer {
                // "full" bevel
                if knockout {
                    glow
                } else {
                    [
                        dest[0] * inv_ga + glow[0],
                        dest[1] * inv_ga + glow[1],
                        dest[2] * inv_ga + glow[2],
                        dest[3] * inv_ga + glow[3],
                    ]
                }
            } else if inner {
                if knockout {
                    [
                        glow[0] * dest[3],
                        glow[1] * dest[3],
                        glow[2] * dest[3],
                        glow[3] * dest[3],
                    ]
                } else {
                    [
                        glow[0] * dest[3] + dest[0] * inv_ga,
                        glow[1] * dest[3] + dest[1] * inv_ga,
                        glow[2] * dest[3] + dest[2] * inv_ga,
                        glow[3] * dest[3] + dest[3] * inv_ga,
                    ]
                }
            } else if knockout {
                [
                    glow[0] * (1.0 - dest[3]),
                    glow[1] * (1.0 - dest[3]),
                    glow[2] * (1.0 - dest[3]),
                    glow[3] * (1.0 - dest[3]),
                ]
            } else {
                [
                    dest[0] + glow[0] * (1.0 - dest[3]),
                    dest[1] + glow[1] * (1.0 - dest[3]),
                    dest[2] + glow[2] * (1.0 - dest[3]),
                    dest[3] + glow[3] * (1.0 - dest[3]),
                ]
            };
        }
    }
    out
}

/// Apply a `BevelFilter` in place (bevel.wgsl). `angle`/`distance` offset
/// the highlight/shadow sides exactly like the shader: the highlight band
/// sits where `blur(p + offset) > blur(p - offset)`, the shadow band on the
/// opposite side (so for `angle = 0` the shadow is on the `+x` side).
pub fn apply_bevel(buf: &mut RgbaBuf, f: &BevelFilter) {
    let src = buf.to_px();
    let blurred = blurred_alpha_field(
        &src,
        buf.width,
        buf.height,
        f.blur_x.to_f32(),
        f.blur_y.to_f32(),
        f.num_passes(),
    );
    let angle = f.angle.to_f32();
    let distance = f.distance.to_f32();
    let off = (angle.cos() * distance, angle.sin() * distance);
    let highlight = color_px(f.highlight_color);
    let shadow = color_px(f.shadow_color);
    // Flags -> shader bevel_type: ON_TOP is "full" = inner *and* outer
    // (bevel.wgsl: outer = type==0||type==2, inner = type==1||type==2).
    let inner = f.is_inner() || f.is_on_top();
    let outer = f.is_outer() || f.is_on_top();
    let out = bevel_composite(
        &src,
        &blurred,
        buf.width,
        buf.height,
        off,
        f.strength.to_f32(),
        inner,
        outer,
        f.is_knockout(),
        f.composite_source(),
        &|_| highlight,
        &|_| shadow,
    );
    buf.write_px(&out);
}

/// Apply a `GradientBevelFilter` in place. Same core as [`apply_bevel`],
/// but the highlight/shadow colors come from the filter's ramp, sampled at
/// the normalized distance across each band (ratio 0 at the object edge,
/// 255 at the band's far end). Ruffle has no GPU implementation for
/// gradient filters, so the ramp mapping follows the Flash authoring model.
pub fn apply_gradient_bevel(buf: &mut RgbaBuf, f: &GradientFilter) {
    let src = buf.to_px();
    let blurred = blurred_alpha_field(
        &src,
        buf.width,
        buf.height,
        f.blur_x.to_f32(),
        f.blur_y.to_f32(),
        f.num_passes(),
    );
    let angle = f.angle.to_f32();
    let distance = f.distance.to_f32();
    let off = (angle.cos() * distance, angle.sin() * distance);
    let records = f.colors.as_slice();
    let inner = f.is_inner() || f.is_on_top();
    let outer = f.is_outer() || f.is_on_top();
    let out = bevel_composite(
        &src,
        &blurred,
        buf.width,
        buf.height,
        off,
        f.strength.to_f32(),
        inner,
        outer,
        f.is_knockout(),
        f.composite_source(),
        &|t| gradient_color_px(records, t),
        &|t| gradient_color_px(records, t),
    );
    buf.write_px(&out);
}

// ---------------------------------------------------------------------------
// Color matrix (port of color_matrix.wgsl)
// ---------------------------------------------------------------------------

/// Apply a `ColorMatrixFilter` in place. Exact port of `color_matrix.wgsl`:
/// the premultiplied pixel is unmultiplied (`rgb / a`, transparent black for
/// `a == 0` so offsets still apply), the 4x5 matrix is applied to straight
/// `(r, g, b, a)` with offsets divided by 255, each channel is clamped to
/// `0..=1` and the result is re-premultiplied.
pub fn apply_color_matrix(buf: &mut RgbaBuf, f: &ColorMatrixFilter) {
    let mut px = buf.to_px();
    let m = &f.matrix;
    for p in &mut px {
        let a = p[3];
        let (r, g, b) = if a > 0.0 {
            (p[0] / a, p[1] / a, p[2] / a)
        } else {
            (0.0, 0.0, 0.0)
        };
        let or = saturate(m[0] * r + m[1] * g + m[2] * b + m[3] * a + m[4] / 255.0);
        let og = saturate(m[5] * r + m[6] * g + m[7] * b + m[8] * a + m[9] / 255.0);
        let ob = saturate(m[10] * r + m[11] * g + m[12] * b + m[13] * a + m[14] / 255.0);
        let oa = saturate(m[15] * r + m[16] * g + m[17] * b + m[18] * a + m[19] / 255.0);
        *p = [or * oa, og * oa, ob * oa, oa];
    }
    buf.write_px(&px);
}

// ---------------------------------------------------------------------------
// Convolution
// ---------------------------------------------------------------------------

/// Apply a `ConvolutionFilter` in place on straight channels (`0..=255`),
/// per the Flash `ConvolutionFilter` model (Ruffle has no GPU backend for
/// it): for each output pixel
/// `out = clamp(sum(kernel * src) / divisor + bias, 0, 255)`, where the
/// kernel is anchored at `(cols / 2, rows / 2)`.
///
/// * `divisor == 0` is treated as `1`.
/// * with `clamp`, samples outside the buffer use edge-clamped pixels,
///   otherwise `default_color`;
/// * with `preserve_alpha` the source alpha passes through unchanged.
pub fn apply_convolution(buf: &mut RgbaBuf, f: &ConvolutionFilter) {
    let cols = f.num_matrix_cols.max(1) as i32;
    let rows = f.num_matrix_rows.max(1) as i32;
    let (w, h) = (buf.width as i32, buf.height as i32);
    if w == 0 || h == 0 {
        return;
    }
    let divisor = if f.divisor == 0.0 { 1.0 } else { f.divisor };
    let src = buf.straight255();
    let mut out = src.clone();
    let cx = cols / 2;
    let cy = rows / 2;
    let dc = f.default_color;
    let default = [
        ((dc >> 16) & 0xFF) as f32,
        ((dc >> 8) & 0xFF) as f32,
        (dc & 0xFF) as f32,
        ((dc >> 24) & 0xFF) as f32,
    ];
    for y in 0..h {
        for x in 0..w {
            let mut sum = [0.0f32; 4];
            for ky in 0..rows {
                for kx in 0..cols {
                    let sx = x + kx - cx;
                    let sy = y + ky - cy;
                    let sample = if sx >= 0 && sy >= 0 && sx < w && sy < h {
                        src[(sy * w + sx) as usize]
                    } else if f.is_clamped() {
                        let ex = sx.clamp(0, w - 1);
                        let ey = sy.clamp(0, h - 1);
                        src[(ey * w + ex) as usize]
                    } else {
                        default
                    };
                    let k = f
                        .matrix
                        .get((ky * cols + kx) as usize)
                        .copied()
                        .unwrap_or(0.0);
                    for ch in 0..4 {
                        if ch == 3 && f.is_preserve_alpha() {
                            continue;
                        }
                        sum[ch] += k * sample[ch];
                    }
                }
            }
            let i = (y * w + x) as usize;
            for ch in 0..4 {
                if ch == 3 && f.is_preserve_alpha() {
                    out[i][3] = src[i][3];
                } else {
                    out[i][ch] = (sum[ch] / divisor + f.bias).clamp(0.0, 255.0);
                }
            }
        }
    }
    buf.write_straight255(&out);
}

// ---------------------------------------------------------------------------
// Dispatch / chains
// ---------------------------------------------------------------------------

/// Apply one filter in place.
pub fn apply_filter(buf: &mut RgbaBuf, filter: &Filter) {
    match filter {
        Filter::DropShadow(f) => apply_drop_shadow(buf, f),
        Filter::Blur(f) => apply_blur(buf, f),
        Filter::Glow(f) => apply_glow(buf, f),
        Filter::Bevel(f) => apply_bevel(buf, f),
        Filter::GradientGlow(f) => apply_gradient_glow(buf, f),
        Filter::Convolution(f) => apply_convolution(buf, f),
        Filter::ColorMatrix(f) => apply_color_matrix(buf, f),
        Filter::GradientBevel(f) => apply_gradient_bevel(buf, f),
    }
}

/// Whether a filter has no visible effect and can be skipped (mirrors
/// Ruffle's `Filter::impotent`).
pub fn filter_impotent(filter: &Filter) -> bool {
    match filter {
        Filter::Blur(f) => f.impotent(),
        Filter::ColorMatrix(f) => f.impotent(),
        _ => false,
    }
}

/// Apply a filter list in place, chained: each filter sees the output of
/// the previous one (matches Ruffle's filter pass chaining). Impotent
/// filters are skipped.
pub fn apply_filters(buf: &mut RgbaBuf, filters: &[Filter]) {
    for f in filters {
        if filter_impotent(f) {
            continue;
        }
        apply_filter(buf, f);
    }
}

// ---------------------------------------------------------------------------
// Filter padding (Ruffle calculate_dest_rect, in whole pixels)
// ---------------------------------------------------------------------------

/// Accumulative blur-size growth per pass (Ruffle `swf/src/types/blur_filter.rs`).
const PASS_SCALES: [f64; 15] = [
    1.0, 2.1, 2.7, 3.1, 3.5, 3.8, 4.0, 4.2, 4.4, 4.6, 5.0, 6.0, 6.0, 7.0, 7.0,
];

fn blur_extent(blur_x: f32, blur_y: f32, passes: u8) -> (f64, f64) {
    let idx = passes.clamp(1, 15) as usize - 1;
    let s = PASS_SCALES[idx];
    (
        (s * f64::from(blur_x)).max(0.0),
        (s * f64::from(blur_y)).max(0.0),
    )
}

fn pad4(l: f64, t: f64, r: f64, b: f64) -> (u32, u32, u32, u32) {
    (
        l.ceil().max(0.0) as u32,
        t.ceil().max(0.0) as u32,
        r.ceil().max(0.0) as u32,
        b.ceil().max(0.0) as u32,
    )
}

/// Extra pixels a filter needs around the source, as
/// `(left, top, right, bottom)`, following Ruffle's `calculate_dest_rect`
/// implementations (blur growth by pass count, distance/angle offsets for
/// shadow/bevel). Gradient filters fall outside Ruffle's rects (they are
/// unimplemented there); this returns the physically needed bevel/glow
/// padding for them so output is not clipped.
pub fn filter_padding(filter: &Filter) -> (u32, u32, u32, u32) {
    match filter {
        Filter::Blur(f) => {
            let (x, y) = blur_extent(f.blur_x.to_f32(), f.blur_y.to_f32(), f.num_passes().max(1));
            pad4(x, y, x, y)
        }
        Filter::Glow(f) => {
            let (x, y) = blur_extent(f.blur_x.to_f32(), f.blur_y.to_f32(), f.num_passes());
            pad4(x, y, x, y)
        }
        Filter::DropShadow(f) => {
            let (x, y) = blur_extent(f.blur_x.to_f32(), f.blur_y.to_f32(), f.num_passes());
            let angle = f.angle.to_f32();
            let distance = f.distance.to_f32();
            let dx = f64::from(angle.cos() * distance);
            let dy = f64::from(angle.sin() * distance);
            let (mut l, mut t, mut r, mut b) = (x, y, x, y);
            if dx < 0.0 {
                l += -dx;
            } else {
                r += dx;
            }
            if dy < 0.0 {
                t += -dy;
            } else {
                b += dy;
            }
            pad4(l, t, r, b)
        }
        Filter::Bevel(f) => {
            let (x, y) = blur_extent(f.blur_x.to_f32(), f.blur_y.to_f32(), f.num_passes());
            let angle = f.angle.to_f32();
            let distance = f.distance.to_f32();
            let dx = f64::from(angle.cos() * distance).abs();
            let dy = f64::from(angle.sin() * distance).abs();
            // Ruffle's bevel rect grows both sides by |offset|.
            pad4(x + dx, y + dy, x + dx, y + dy)
        }
        Filter::GradientGlow(f) | Filter::GradientBevel(f) => {
            let (x, y) = blur_extent(f.blur_x.to_f32(), f.blur_y.to_f32(), f.num_passes());
            let angle = f.angle.to_f32();
            let distance = f.distance.to_f32();
            let dx = f64::from(angle.cos() * distance).abs();
            let dy = f64::from(angle.sin() * distance).abs();
            pad4(x + dx, y + dy, x + dx, y + dy)
        }
        Filter::ColorMatrix(_) | Filter::Convolution(_) => (0, 0, 0, 0),
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------
#[cfg(test)]
mod tests {
    use super::*;
    use crate::swf::Fixed16;

    const RED: u32 = 0xFFFF_0000;
    const GREEN: u32 = 0xFF00_FF00;
    const BLUE: u32 = 0xFF00_00FF;

    fn fx16(v: f32) -> Fixed16 {
        Fixed16::from_f32(v)
    }
    fn fx8(v: f32) -> Fixed8 {
        Fixed8::from_f32(v)
    }

    /// 7x7 buffer with an opaque white 3x3 square at rows/cols 2..=4.
    fn square_buf() -> RgbaBuf {
        let mut b = RgbaBuf::new(7, 7);
        for y in 2..5 {
            for x in 2..5 {
                b.set_straight(x, y, [255, 255, 255, 255]);
            }
        }
        b
    }

    fn glow_flags(inner: bool, knockout: bool, composite: bool) -> u8 {
        let mut f = 1; // one pass
        if inner {
            f |= crate::swf::filter_flags::INNER_SHADOW;
        }
        if knockout {
            f |= crate::swf::filter_flags::KNOCKOUT;
        }
        if composite {
            f |= crate::swf::filter_flags::COMPOSITE_SOURCE;
        }
        f
    }

    // ---------------- pixel conversions ----------------

    #[test]
    fn premultiply_round_trip() {
        let mut b = RgbaBuf::new(1, 1);
        b.set_straight(0, 0, [255, 128, 64, 200]);
        let px = b.to_px();
        assert!((px[0][0] - 200.0 / 255.0).abs() < 1e-6);
        assert!((px[0][3] - 200.0 / 255.0).abs() < 1e-6);
        b.write_px(&px);
        assert_eq!(b.get(0, 0), [255, 128, 64, 200]);

        // Fully transparent pixels carry no color either way.
        let mut t = RgbaBuf::new(1, 1);
        t.set_straight(0, 0, [12, 34, 56, 0]);
        let px = t.to_px();
        assert_eq!(px[0], [0.0; 4]);
    }

    #[test]
    fn premultiplied_buffer_converts_like_straight() {
        let mut s = RgbaBuf::new(1, 1);
        s.set_straight(0, 0, [255, 128, 64, 200]);
        let mut p = RgbaBuf::premultiplied(1, 1);
        p.set_straight(0, 0, [255, 128, 64, 200]);
        assert_eq!(s.to_px()[0][0], p.to_px()[0][0], "same premultiplied value");
        assert_eq!(p.get_straight(0, 0), [255, 128, 64, 200]);
    }

    // ---------------- blur ----------------

    #[test]
    fn blur_identity_when_impotent() {
        let mut b = square_buf();
        let before = b.clone();
        let f = BlurFilter {
            blur_x: fx16(1.0),
            blur_y: fx16(1.0),
            flags: 0b11111 << 3, // 31 passes
        };
        assert!(f.impotent());
        apply_blur(&mut b, &f);
        assert_eq!(b, before);
    }

    #[test]
    fn blur_box3_impulse() {
        // 5x1 impulse; box kernel [1 1 1]/3 spreads it to three pixels.
        let mut b = RgbaBuf::new(5, 1);
        b.set_straight(2, 0, [255, 255, 255, 255]);
        let f = BlurFilter {
            blur_x: fx16(3.0),
            blur_y: fx16(1.0),
            flags: 1 << 3, // one pass
        };
        apply_blur(&mut b, &f);
        assert_eq!(b.get(0, 0)[3], 0);
        assert_eq!(b.get(1, 0)[3], 85);
        assert_eq!(b.get(2, 0)[3], 85);
        assert_eq!(b.get(3, 0)[3], 85);
        assert_eq!(b.get(4, 0)[3], 0);
        // Straight color stays white where alpha > 0.
        assert_eq!(b.get_straight(2, 0), [255, 255, 255, 85]);
    }

    #[test]
    fn blur_horizontal_only() {
        let mut b = RgbaBuf::new(5, 3);
        b.set_straight(2, 1, [255, 255, 255, 255]);
        let f = BlurFilter {
            blur_x: fx16(3.0),
            blur_y: fx16(1.0), // <= 1: vertical pass skipped
            flags: 1 << 3,
        };
        apply_blur(&mut b, &f);
        assert_eq!(b.get(1, 0)[3], 0, "no vertical spread");
        assert_eq!(b.get(1, 1)[3], 85);
        assert_eq!(b.get(1, 2)[3], 0);
    }

    #[test]
    fn blur_two_passes_spreads_farther() {
        let mut one = RgbaBuf::new(7, 1);
        one.set_straight(3, 0, [255, 255, 255, 255]);
        let mut two = one.clone();
        let mk = |passes: u8| BlurFilter {
            blur_x: fx16(3.0),
            blur_y: fx16(1.0),
            flags: passes << 3,
        };
        apply_blur(&mut one, &mk(1));
        apply_blur(&mut two, &mk(2));
        assert_eq!(one.get(1, 0)[3], 0);
        assert_eq!(two.get(1, 0)[3] > 0, true, "second pass reaches x=1");
        // Energy is preserved on an infinite stencil: sums match for the
        // interior-ish widths.
        let sum = |b: &RgbaBuf| -> u32 { (0..7).map(|x| u32::from(b.get(x, 0)[3])).sum() };
        assert!(sum(&two) <= sum(&one));
    }

    #[test]
    fn blur_wide_kernel_is_box() {
        // blur 5 -> kernel [1 1 1 1 1]/5 on a flat field: unchanged.
        let mut b = RgbaBuf::filled(9, 9, [10, 20, 30, 255]);
        let f = BlurFilter {
            blur_x: fx16(5.0),
            blur_y: fx16(5.0),
            flags: 1 << 3,
        };
        apply_blur(&mut b, &f);
        // Interior of a flat field is unchanged.
        assert_eq!(b.get(4, 4), [10, 20, 30, 255]);
    }

    // ---------------- glow ----------------

    #[test]
    fn glow_outer_composite_source_keeps_object() {
        let mut b = square_buf();
        let f = GlowFilter {
            color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        };
        apply_glow(&mut b, &f);
        // Edge-adjacent pixel: red at alpha 85 (box-3 blur of the square).
        assert_eq!(b.get_straight(1, 3), [255, 0, 0, 85]);
        // Object pixels are composited back unchanged (glow sits behind).
        assert_eq!(b.get_straight(3, 3), [255, 255, 255, 255]);
        // Corner-adjacent pixel: 28/255 (verified against the two-pass math).
        assert_eq!(b.get_straight(1, 1)[3], 28);
    }

    #[test]
    fn glow_hide_object_replaces_source() {
        let mut b = square_buf();
        let f = GlowFilter {
            color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, false), // no COMPOSITE_SOURCE
        };
        apply_glow(&mut b, &f);
        // Inner pixels have blur = 1 -> fully glow color, object gone.
        assert_eq!(b.get_straight(3, 3), [255, 0, 0, 255]);
    }

    #[test]
    fn glow_knockout_punches_hole() {
        let mut b = square_buf();
        let f = GlowFilter {
            color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            strength: fx8(1.0),
            flags: glow_flags(false, true, true),
        };
        apply_glow(&mut b, &f);
        // Knockout: the object area becomes transparent...
        assert_eq!(b.get(3, 3)[3], 0);
        // ...while the surrounding glow remains.
        assert_eq!(b.get_straight(1, 3), [255, 0, 0, 85]);
    }

    #[test]
    fn glow_inner_composite_blends_edge() {
        let mut b = square_buf();
        let f = GlowFilter {
            color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            strength: fx8(1.0),
            flags: glow_flags(true, false, true),
        };
        apply_glow(&mut b, &f);
        // Center untouched (blur = 1 -> inner field 0).
        assert_eq!(b.get_straight(3, 3), [255, 255, 255, 255]);
        // Inner edge pixel: blur = 2/3 -> inner alpha = 1/3 -> white mixed
        // with 1/3 red: (255, 170, 170).
        assert_eq!(b.get_straight(2, 3), [255, 170, 170, 255]);
        // Inner glow never draws outside the object.
        assert_eq!(b.get(1, 3)[3], 0);
    }

    #[test]
    fn glow_strength_scales_effect() {
        let mut b = square_buf();
        let f = GlowFilter {
            color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            strength: fx8(0.5),
            flags: glow_flags(false, false, true),
        };
        apply_glow(&mut b, &f);
        // alpha = color.a * sat(blur * 0.5) = 85/255 * 0.5 -> 42.5 -> 43.
        assert_eq!(b.get_straight(1, 3)[3], 43);
    }

    // ---------------- drop shadow ----------------

    #[test]
    fn drop_shadow_offsets_in_angle_direction() {
        let mut b = RgbaBuf::new(5, 5);
        b.set_straight(2, 2, [255, 255, 255, 255]);
        let f = DropShadowFilter {
            color: 0xFF00_0000, // opaque black
            blur_x: fx16(1.0),
            blur_y: fx16(1.0),
            angle: fx16(0.0),
            distance: fx16(2.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        };
        apply_drop_shadow(&mut b, &f);
        // angle 0 -> shadow shifted +2 in x.
        assert_eq!(b.get_straight(4, 2), [0, 0, 0, 255]);
        // Source stays composited.
        assert_eq!(b.get_straight(2, 2), [255, 255, 255, 255]);
        assert_eq!(b.get(3, 2)[3], 0, "nothing between source and shadow");
    }

    #[test]
    fn drop_shadow_fractional_distance_blends_bilinear() {
        let mut b = RgbaBuf::new(5, 5);
        b.set_straight(2, 2, [255, 255, 255, 255]);
        let f = DropShadowFilter {
            color: 0xFF00_0000,
            blur_x: fx16(1.0),
            blur_y: fx16(1.0),
            angle: fx16(0.0),
            distance: fx16(1.5),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        };
        apply_drop_shadow(&mut b, &f);
        // Sampled at x - 1.5: pixels (3,2) and (4,2) each get 50%.
        assert_eq!(b.get_straight(3, 2)[3], 128);
        assert_eq!(b.get_straight(4, 2)[3], 128);
        assert_eq!(b.get_straight(3, 2)[0], 0, "black shadow");
    }

    #[test]
    fn drop_shadow_hide_object_and_knockout() {
        let mk = |knockout: bool| DropShadowFilter {
            color: 0xFF00_0000,
            blur_x: fx16(1.0),
            blur_y: fx16(1.0),
            angle: fx16(0.0),
            distance: fx16(2.0),
            strength: fx8(1.0),
            flags: glow_flags(false, knockout, false),
        };
        let mut b = RgbaBuf::new(5, 5);
        b.set_straight(2, 2, [255, 255, 255, 255]);
        apply_drop_shadow(&mut b, &mk(false));
        assert_eq!(b.get(2, 2)[3], 0, "hideObject removes the source");
        assert_eq!(b.get_straight(4, 2), [0, 0, 0, 255], "shadow still there");

        let mut b = RgbaBuf::new(5, 5);
        b.set_straight(2, 2, [255, 255, 255, 255]);
        apply_drop_shadow(&mut b, &mk(true));
        assert_eq!(b.get(2, 2)[3], 0, "knockout removes the source");
        assert_eq!(b.get_straight(4, 2), [0, 0, 0, 255], "shadow still there");
    }

    // ---------------- bevel ----------------

    #[test]
    fn bevel_outer_highlight_and_shadow_sides() {
        let mut b = square_buf();
        let f = BevelFilter {
            highlight_color: GREEN,
            shadow_color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            angle: fx16(0.0), // offset +x: shadow band on the +x side
            distance: fx16(1.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true), // outer
        };
        apply_bevel(&mut b, &f);
        // Highlight band on the -x side (blur(p+1) > blur(p-1) there).
        assert_eq!(b.get_straight(1, 3), [0, 255, 0, 170]);
        // Shadow band on the +x side.
        assert_eq!(b.get_straight(5, 3), [255, 0, 0, 170]);
        // Outer bevel sits behind: interior pixels unchanged.
        assert_eq!(b.get_straight(3, 3), [255, 255, 255, 255]);
    }

    #[test]
    fn bevel_full_tints_interior_edge() {
        let mut b = square_buf();
        let f = BevelFilter {
            highlight_color: GREEN,
            shadow_color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            angle: fx16(0.0),
            distance: fx16(1.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true) | crate::swf::filter_flags::ON_TOP, // full
        };
        apply_bevel(&mut b, &f);
        // Interior edge pixel: h_alpha = 2/3 -> white mixed with green:
        // (85, 255, 85) via dest*(1-glow.a) + glow.
        assert_eq!(b.get_straight(2, 3), [85, 255, 85, 255]);
        // Full bevel also draws outside.
        assert_eq!(b.get_straight(1, 3), [0, 255, 0, 170]);
    }

    #[test]
    fn bevel_inner_only_draws_inside() {
        let mut b = square_buf();
        let f = BevelFilter {
            highlight_color: GREEN,
            shadow_color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            angle: fx16(0.0),
            distance: fx16(1.0),
            strength: fx8(1.0),
            flags: glow_flags(true, false, true), // inner
        };
        apply_bevel(&mut b, &f);
        assert_eq!(b.get(1, 3)[3], 0, "inner bevel draws nothing outside");
        assert_eq!(b.get_straight(2, 3), [85, 255, 85, 255], "edge tinted inside");
        assert_eq!(b.get_straight(3, 3), [255, 255, 255, 255], "center untouched");
    }

    #[test]
    fn bevel_knockout_keeps_only_bevel() {
        let mut b = square_buf();
        let f = BevelFilter {
            highlight_color: GREEN,
            shadow_color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            angle: fx16(0.0),
            distance: fx16(1.0),
            strength: fx8(1.0),
            flags: glow_flags(false, true, true), // outer + knockout
        };
        apply_bevel(&mut b, &f);
        assert_eq!(b.get_straight(1, 3), [0, 255, 0, 170], "bevel survives");
        assert_eq!(b.get(3, 3)[3], 0, "object knocked out");
    }

    // ---------------- gradient glow / bevel ----------------

    #[test]
    fn gradient_sample_interpolates() {
        let ramp = vec![
            GradientRecord { ratio: 0, color: RED },
            GradientRecord { ratio: 255, color: BLUE },
        ];
        assert_eq!(sample_gradient(&ramp, 0.0), [1.0, 0.0, 0.0, 1.0]);
        assert_eq!(sample_gradient(&ramp, 1.0), [0.0, 0.0, 1.0, 1.0]);
        let mid = sample_gradient(&ramp, 0.5);
        assert!((mid[0] - 0.5).abs() < 1e-6 && (mid[2] - 0.5).abs() < 1e-6);
        // Single record is constant; empty is transparent.
        let one = vec![GradientRecord { ratio: 7, color: GREEN }];
        assert_eq!(sample_gradient(&one, 0.3), [0.0, 1.0, 0.0, 1.0]);
        assert_eq!(sample_gradient(&[], 0.5), [0.0; 4]);
    }

    #[test]
    fn gradient_glow_ramp_runs_edge_to_extent() {
        // 5x5 white square at rows/cols 3..=7 of an 11x11 buffer, blur 5.
        let mut b = RgbaBuf::new(11, 11);
        for y in 3..8 {
            for x in 3..8 {
                b.set_straight(x, y, [255, 255, 255, 255]);
            }
        }
        let f = GradientFilter {
            colors: vec![
                GradientRecord { ratio: 0, color: RED },
                GradientRecord { ratio: 255, color: BLUE },
            ],
            blur_x: fx16(5.0),
            blur_y: fx16(5.0),
            angle: fx16(0.0),
            distance: fx16(0.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        };
        apply_gradient_glow(&mut b, &f);
        // Pixel just outside the top edge: blur = 0.4 -> ramp position 0.2,
        // alpha 0.4: red-dominant.
        let near = b.get_straight(5, 2);
        assert_eq!(near[3], 102);
        assert!(near[0] > near[2], "near the edge: red over blue: {near:?}");
        // One pixel farther out: blur = 0.2 -> ramp position 0.6,
        // alpha 0.2: blue-dominant.
        let far = b.get_straight(5, 1);
        assert_eq!(far[3], 51);
        assert!(far[2] > far[0], "far from the edge: blue over red: {far:?}");
    }

    #[test]
    fn gradient_bevel_uses_ramp_on_both_sides() {
        let mut b = square_buf();
        let f = GradientFilter {
            colors: vec![
                GradientRecord { ratio: 0, color: GREEN },
                GradientRecord { ratio: 255, color: BLUE },
            ],
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            angle: fx16(0.0),
            distance: fx16(1.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        };
        apply_gradient_bevel(&mut b, &f);
        // Highlight band on the -x side, shadow band on the +x side, both
        // colored from the ramp (green near the edge, more blue outward).
        let left = b.get_straight(1, 3);
        let right = b.get_straight(5, 3);
        assert!(left[1] > left[2], "left band green-dominant: {left:?}");
        assert!(right[1] > right[2], "right band green-dominant: {right:?}");
        assert!(left[3] > 0 && right[3] > 0);
    }

    // ---------------- color matrix ----------------

    #[test]
    fn color_matrix_identity_is_noop() {
        let mut b = square_buf();
        let before = b.clone();
        apply_color_matrix(&mut b, &ColorMatrixFilter::default());
        assert_eq!(b, before);
        assert!(ColorMatrixFilter::default().impotent());
    }

    #[test]
    fn color_matrix_offsets_and_clamps() {
        let mut b = RgbaBuf::new(1, 1);
        b.set_straight(0, 0, [100, 100, 100, 255]);
        let mut m = [0.0f32; 20];
        // Identity plus +255 red offset (offsets are /255 in the shader).
        m[0] = 1.0;
        m[4] = 255.0;
        m[6] = 1.0;
        m[12] = 1.0;
        m[18] = 1.0;
        apply_color_matrix(&mut b, &ColorMatrixFilter { matrix: m });
        assert_eq!(b.get(0, 0), [255, 100, 100, 255], "red clamps to 255");
    }

    #[test]
    fn color_matrix_works_on_premultiplied_buffers() {
        let mut b = RgbaBuf::premultiplied(1, 1);
        b.set_straight(0, 0, [255, 128, 64, 200]);
        let mut m = [0.0f32; 20];
        // Swap red and blue.
        m[2] = 1.0;
        m[6] = 1.0;
        m[10] = 1.0;
        m[18] = 1.0;
        apply_color_matrix(&mut b, &ColorMatrixFilter { matrix: m });
        assert_eq!(b.get_straight(0, 0), [64, 128, 255, 200]);
    }

    // ---------------- convolution ----------------

    #[test]
    fn convolution_identity_is_noop() {
        let mut b = square_buf();
        let before = b.clone();
        let f = ConvolutionFilter {
            num_matrix_cols: 1,
            num_matrix_rows: 1,
            matrix: vec![1.0],
            divisor: 1.0,
            bias: 0.0,
            default_color: 0,
            flags: crate::swf::filter_flags::CLAMP
                | crate::swf::filter_flags::PRESERVE_ALPHA,
        };
        apply_convolution(&mut b, &f);
        assert_eq!(b, before);
    }

    #[test]
    fn convolution_box_averages() {
        // 5x5 with one opaque white pixel; 3x3 box divides by 9.
        let mut b = RgbaBuf::new(5, 5);
        b.set_straight(2, 2, [255, 255, 255, 255]);
        let f = ConvolutionFilter {
            num_matrix_cols: 3,
            num_matrix_rows: 3,
            matrix: vec![1.0; 9],
            divisor: 9.0,
            bias: 0.0,
            default_color: 0,
            flags: crate::swf::filter_flags::CLAMP,
        };
        apply_convolution(&mut b, &f);
        // Center = 255/9 = 28 (rounded).
        assert_eq!(b.get(2, 2), [28, 28, 28, 28]);
        // Neighbours along the axis also get 255/9 (alpha convolved too).
        assert_eq!(b.get(1, 2)[0], 28);
        assert_eq!(b.get(0, 2)[0], 0, "two cells away is zero");
    }

    #[test]
    fn convolution_preserve_alpha() {
        let mut b = RgbaBuf::new(3, 3);
        b.set_straight(1, 1, [255, 255, 255, 255]);
        let f = ConvolutionFilter {
            num_matrix_cols: 3,
            num_matrix_rows: 3,
            matrix: vec![1.0; 9],
            divisor: 9.0,
            bias: 0.0,
            default_color: 0,
            flags: crate::swf::filter_flags::CLAMP
                | crate::swf::filter_flags::PRESERVE_ALPHA,
        };
        apply_convolution(&mut b, &f);
        assert_eq!(b.get(1, 1)[3], 255, "alpha passes through");
        assert_eq!(b.get(1, 1)[0], 28, "rgb still convolved");
    }

    #[test]
    fn convolution_uses_default_color_outside() {
        // 3x3 with only the center pixel opaque white; clamp off uses
        // default_color (opaque red) for the eight out-of-buffer samples at
        // output (0,0).
        let mut b = RgbaBuf::new(3, 3);
        b.set_straight(1, 1, [255, 255, 255, 255]);
        let f = ConvolutionFilter {
            num_matrix_cols: 3,
            num_matrix_rows: 3,
            matrix: vec![1.0; 9],
            divisor: 9.0,
            bias: 0.0,
            default_color: RED,
            flags: 0,
        };
        apply_convolution(&mut b, &f);
        // 5 red samples + 1 white = 6/9 per channel of white's channels:
        // r = 6/9*255 = 170, g = b = 1/9*255 = 28, alpha = 170.
        assert_eq!(b.get(0, 0), [170, 28, 28, 170]);
    }

    #[test]
    fn convolution_zero_divisor_acts_as_one() {
        let mut b = RgbaBuf::new(1, 1);
        b.set_straight(0, 0, [100, 100, 100, 255]);
        let f = ConvolutionFilter {
            num_matrix_cols: 1,
            num_matrix_rows: 1,
            matrix: vec![1.0],
            divisor: 0.0,
            bias: 0.0,
            default_color: 0,
            flags: crate::swf::filter_flags::CLAMP,
        };
        apply_convolution(&mut b, &f);
        assert_eq!(b.get(0, 0), [100, 100, 100, 255]);
    }

    // ---------------- chains / parity / padding ----------------

    #[test]
    fn apply_filters_chains_in_order() {
        let mut b = RgbaBuf::new(1, 1);
        b.set_straight(0, 0, [100, 100, 100, 255]);
        let mut m = [0.0f32; 20];
        m[0] = 1.0;
        m[4] = 255.0; // red offset
        m[6] = 1.0;
        m[12] = 1.0;
        m[18] = 1.0;
        let glow = Filter::Glow(Box::new(GlowFilter {
            color: RED,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        }));
        let cm = Filter::ColorMatrix(Box::new(ColorMatrixFilter { matrix: m }));
        apply_filters(&mut b, &[glow, cm]);
        // 1x1 fully opaque: glow adds nothing behind, matrix lifts red.
        assert_eq!(b.get(0, 0), [255, 100, 100, 255]);
    }

    #[test]
    fn premultiplied_and_straight_buffers_agree() {
        let shadow = DropShadowFilter {
            color: 0xFF00_0000,
            blur_x: fx16(3.0),
            blur_y: fx16(3.0),
            angle: fx16(0.0),
            distance: fx16(2.0),
            strength: fx8(1.0),
            flags: glow_flags(false, false, true),
        };
        let mut s = square_buf();
        let mut p = RgbaBuf::premultiplied(7, 7);
        for y in 0..7 {
            for x in 0..7 {
                p.set_straight(x, y, s.get(x, y));
            }
        }
        apply_drop_shadow(&mut s, &shadow);
        apply_drop_shadow(&mut p, &shadow);
        for y in 0..7 {
            for x in 0..7 {
                assert_eq!(
                    s.get_straight(x, y),
                    p.get_straight(x, y),
                    "pixel ({x},{y})"
                );
            }
        }
    }

    #[test]
    fn filter_padding_matches_ruffle_dest_rects() {
        let blur = Filter::Blur(Box::new(BlurFilter {
            blur_x: fx16(4.0),
            blur_y: fx16(2.0),
            flags: 1 << 3, // 1 pass -> PASS_SCALES[0] = 1.0
        }));
        assert_eq!(filter_padding(&blur), (4, 2, 4, 2));

        let shadow = Filter::DropShadow(Box::new(DropShadowFilter {
            color: 0,
            blur_x: fx16(2.0),
            blur_y: fx16(2.0),
            angle: fx16(0.0),
            distance: fx16(5.0),
            strength: fx8(1.0),
            flags: 1,
        }));
        // Blur growth 2 everywhere, offset +5 to the right.
        assert_eq!(filter_padding(&shadow), (2, 2, 7, 2));

        let cm = Filter::ColorMatrix(Box::new(ColorMatrixFilter::default()));
        assert_eq!(filter_padding(&cm), (0, 0, 0, 0));
    }

    #[test]
    fn filter_dispatch_applies_each_kind() {
        // Smoke: every variant runs and leaves a sane buffer.
        let mut b = square_buf();
        let filters = vec![
            Filter::DropShadow(Box::new(DropShadowFilter {
                color: 0x8000_0000,
                blur_x: fx16(2.0),
                blur_y: fx16(2.0),
                angle: fx16(0.5),
                distance: fx16(1.5),
                strength: fx8(1.0),
                flags: glow_flags(false, false, true),
            })),
            Filter::Blur(Box::new(BlurFilter {
                blur_x: fx16(2.5),
                blur_y: fx16(2.5),
                flags: 2 << 3,
            })),
            Filter::Glow(Box::new(GlowFilter {
                color: 0x80FF_FF00,
                blur_x: fx16(2.0),
                blur_y: fx16(2.0),
                strength: fx8(2.0),
                flags: glow_flags(true, false, true),
            })),
            Filter::Bevel(Box::new(BevelFilter {
                highlight_color: GREEN,
                shadow_color: 0x80FF_0000,
                blur_x: fx16(2.0),
                blur_y: fx16(2.0),
                angle: fx16(1.0),
                distance: fx16(1.0),
                strength: fx8(1.0),
                flags: glow_flags(false, false, true) | crate::swf::filter_flags::ON_TOP,
            })),
            Filter::GradientGlow(Box::new(GradientFilter {
                colors: vec![
                    GradientRecord { ratio: 0, color: RED },
                    GradientRecord { ratio: 255, color: BLUE },
                ],
                blur_x: fx16(2.0),
                blur_y: fx16(2.0),
                angle: fx16(0.0),
                distance: fx16(0.0),
                strength: fx8(1.0),
                flags: glow_flags(false, false, true),
            })),
            Filter::GradientBevel(Box::new(GradientFilter {
                colors: vec![
                    GradientRecord { ratio: 0, color: GREEN },
                    GradientRecord { ratio: 255, color: BLUE },
                ],
                blur_x: fx16(2.0),
                blur_y: fx16(2.0),
                angle: fx16(0.0),
                distance: fx16(1.0),
                strength: fx8(1.0),
                flags: glow_flags(false, false, true),
            })),
            Filter::Convolution(Box::new(ConvolutionFilter {
                num_matrix_cols: 3,
                num_matrix_rows: 3,
                matrix: vec![1.0 / 9.0; 9],
                divisor: 1.0,
                bias: 0.0,
                default_color: 0x4000_0000,
                flags: crate::swf::filter_flags::CLAMP,
            })),
            Filter::ColorMatrix(Box::new(ColorMatrixFilter::default())),
        ];
        apply_filters(&mut b, &filters);
        // Center pixel survives as some opaque-ish pixel (no NaN / panic).
        let p = b.get(3, 3);
        assert!(p[3] > 0, "still visible: {p:?}");
    }
}
