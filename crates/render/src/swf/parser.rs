use crate::geom::{ColorTransform, Matrix, SRect};
use std::collections::HashMap;
use std::rc::Rc;
use std::sync::Arc;

// ---------------------------------------------------------------------------
// Bit-level reader (little-endian fields, MSB-first bit fields)
// ---------------------------------------------------------------------------
pub struct Reader<'a> {
    pub data: &'a [u8],
    pub pos: usize,
    bit_buf: u32,
    bit_count: u32,
}

impl<'a> Reader<'a> {
    pub fn new(data: &'a [u8]) -> Self {
        Self { data, pos: 0, bit_buf: 0, bit_count: 0 }
    }
    #[inline]
    pub fn align(&mut self) {
        self.bit_buf = 0;
        self.bit_count = 0;
    }
    #[inline]
    pub fn remaining(&self) -> usize {
        self.data.len().saturating_sub(self.pos)
    }
    pub fn read_ubits(&mut self, n: u32) -> u32 {
        if n == 0 {
            return 0;
        }
        let mut result: u32 = 0;
        let mut remaining = n;
        while remaining > 0 {
            if self.bit_count == 0 {
                let b = if self.pos < self.data.len() { self.data[self.pos] } else { 0 };
                self.pos += 1;
                self.bit_buf = b as u32;
                self.bit_count = 8;
            }
            let take = remaining.min(self.bit_count);
            let shift = self.bit_count - take;
            let bits = (self.bit_buf >> shift) & ((1u32 << take) - 1);
            result = (result << take) | bits;
            self.bit_count -= take;
            remaining -= take;
        }
        result
    }
    pub fn read_sbits(&mut self, n: u32) -> i32 {
        if n == 0 {
            return 0;
        }
        if n >= 32 {
            return self.read_ubits(n) as i32;
        }
        let v = self.read_ubits(n);
        if (v & (1u32 << (n - 1))) != 0 {
            (v | (!0u32 << n)) as i32
        } else {
            v as i32
        }
    }
    pub fn read_u8(&mut self) -> u8 {
        self.align();
        let b = if self.pos < self.data.len() { self.data[self.pos] } else { 0 };
        self.pos += 1;
        b
    }
    pub fn read_i8(&mut self) -> i8 {
        self.read_u8() as i8
    }
    pub fn read_u16(&mut self) -> u16 {
        let a = self.read_u8() as u16;
        let b = self.read_u8() as u16;
        a | (b << 8)
    }
    pub fn read_i16(&mut self) -> i16 {
        self.read_u16() as i16
    }
    pub fn read_u32(&mut self) -> u32 {
        let a = self.read_u16() as u32;
        let b = self.read_u16() as u32;
        a | (b << 16)
    }
    pub fn read_f32(&mut self) -> f32 {
        f32::from_bits(self.read_u32())
    }
    pub fn read_fixed8(&mut self) -> Fixed8 {
        Fixed8(self.read_i16())
    }
    pub fn read_fixed16(&mut self) -> Fixed16 {
        Fixed16(self.read_u32() as i32)
    }
    pub fn read_bytes(&mut self, n: usize) -> &'a [u8] {
        self.align();
        let start = self.pos.min(self.data.len());
        let end = (self.pos + n).min(self.data.len());
        self.pos = end;
        &self.data[start..end]
    }
    pub fn read_cstr(&mut self) -> String {
        self.align();
        let start = self.pos.min(self.data.len());
        let mut end = start;
        while end < self.data.len() && self.data[end] != 0 {
            end += 1;
        }
        self.pos = if end < self.data.len() { end + 1 } else { end };
        String::from_utf8_lossy(&self.data[start..end]).into_owned()
    }
    pub fn read_rgb(&mut self) -> u32 {
        let r = self.read_u8() as u32;
        let g = self.read_u8() as u32;
        let b = self.read_u8() as u32;
        0xFF00_0000 | (r << 16) | (g << 8) | b
    }
    pub fn read_rgba(&mut self) -> u32 {
        let r = self.read_u8() as u32;
        let g = self.read_u8() as u32;
        let b = self.read_u8() as u32;
        let a = self.read_u8() as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }
    pub fn read_rect(&mut self) -> SRect {
        self.align();
        let nbits = self.read_ubits(5);
        let xmin = self.read_sbits(nbits);
        let xmax = self.read_sbits(nbits);
        let ymin = self.read_sbits(nbits);
        let ymax = self.read_sbits(nbits);
        self.align();
        SRect::new(xmin, ymin, xmax, ymax)
    }
    pub fn read_matrix(&mut self) -> Matrix {
        self.align();
        let mut m = Matrix::identity();
        let has_scale = self.read_ubits(1);
        if has_scale != 0 {
            let n = self.read_ubits(5);
            m.a = self.read_sbits(n);
            m.d = self.read_sbits(n);
        }
        let has_rotate = self.read_ubits(1);
        if has_rotate != 0 {
            let n = self.read_ubits(5);
            m.b = self.read_sbits(n);
            m.c = self.read_sbits(n);
        }
        let n = self.read_ubits(5);
        m.tx = self.read_sbits(n);
        m.ty = self.read_sbits(n);
        self.align();
        m
    }
    pub fn read_cxform(&mut self, with_alpha: bool) -> ColorTransform {
        self.align();
        let has_add = self.read_ubits(1);
        let has_mult = self.read_ubits(1);
        let n = self.read_ubits(4);
        let mut cx = ColorTransform::identity();
        // SwfDotNet exposes terms as signed shorts; the multiplication terms are
        // 8.8 fixed values, add terms are signed integers.
        if has_mult != 0 {
            cx.ra = self.read_sbits(n) as i16;
            cx.ga = self.read_sbits(n) as i16;
            cx.ba = self.read_sbits(n) as i16;
            if with_alpha {
                cx.aa = self.read_sbits(n) as i16;
            }
        }
        if has_add != 0 {
            cx.rb = self.read_sbits(n) as i16;
            cx.gb = self.read_sbits(n) as i16;
            cx.bb = self.read_sbits(n) as i16;
            if with_alpha {
                cx.ab = self.read_sbits(n) as i16;
            }
        }
        self.align();
        cx.calc_flags();
        cx
    }
}

// ---------------------------------------------------------------------------
// Fixed-point scalars (SWF FIXED8 = 8.8 signed, FIXED = 16.16 signed)
// ---------------------------------------------------------------------------
/// SWF `FIXED8`: signed 8.8 fixed point (filter strength, miter limit,
/// gradient focal points). Keeps the raw bits so parsing is lossless.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed8(pub i16);

impl Fixed8 {
    pub const ZERO: Fixed8 = Fixed8(0);
    #[inline]
    pub fn from_bits(bits: i16) -> Self {
        Fixed8(bits)
    }
    #[inline]
    pub fn bits(self) -> i16 {
        self.0
    }
    #[inline]
    pub fn to_f32(self) -> f32 {
        f32::from(self.0) / 256.0
    }
    #[inline]
    pub fn to_f64(self) -> f64 {
        f64::from(self.0) / 256.0
    }
    /// Construct from a float, rounding to the nearest 1/256 step.
    #[inline]
    pub fn from_f32(v: f32) -> Self {
        Fixed8((v * 256.0).round().clamp(-32768.0, 32767.0) as i16)
    }
}

/// SWF `FIXED` (16.16): signed 16.16 fixed point (filter blur / angle /
/// distance). Keeps the raw bits so parsing is lossless.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Fixed16(pub i32);

impl Fixed16 {
    pub const ZERO: Fixed16 = Fixed16(0);
    #[inline]
    pub fn from_bits(bits: i32) -> Self {
        Fixed16(bits)
    }
    #[inline]
    pub fn bits(self) -> i32 {
        self.0
    }
    #[inline]
    pub fn to_f32(self) -> f32 {
        self.0 as f32 / 65536.0
    }
    #[inline]
    pub fn to_f64(self) -> f64 {
        self.0 as f64 / 65536.0
    }
    /// Construct from a float, rounding to the nearest 1/65536 step.
    #[inline]
    pub fn from_f32(v: f32) -> Self {
        Fixed16((v as f64 * 65536.0).round().clamp(-2147483648.0, 2147483647.0) as i32)
    }
}

// ---------------------------------------------------------------------------
// Character definitions
// ---------------------------------------------------------------------------
#[derive(Clone, Debug)]
pub enum FillStyle {
    Solid(u32),
    LinearGradient { matrix: Matrix, ramp: Vec<(u8, u32)> },
    RadialGradient { matrix: Matrix, ramp: Vec<(u8, u32)> },
    Bitmap { id: u16, matrix: Matrix, style: u8 },
}

/// Line end cap style (LineStyle2 StartCapStyle / EndCapStyle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineCap {
    Round,
    None,
    Square,
}

impl LineCap {
    pub fn from_u8(v: u8) -> LineCap {
        match v {
            1 => LineCap::None,
            2 => LineCap::Square,
            _ => LineCap::Round,
        }
    }
}

/// Line join style (LineStyle2 JoinStyle).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LineJoin {
    Round,
    Bevel,
    Miter,
}

impl LineJoin {
    pub fn from_u8(v: u8) -> LineJoin {
        match v {
            1 => LineJoin::Bevel,
            2 => LineJoin::Miter,
            _ => LineJoin::Round,
        }
    }
}

/// LineStyle2 record extras (DefineShape4 / DefineMorphShape2).
/// Flag semantics match SWF19 "LINESTYLE2" and Ruffle's `LineStyleFlag`.
#[derive(Clone, Debug)]
pub struct LineStyle2 {
    pub start_cap: LineCap,
    pub end_cap: LineCap,
    pub join: LineJoin,
    /// Miter limit factor (FIXED8), only meaningful when `join == Miter`.
    pub miter_limit: Fixed8,
    /// NoHScaleFlag: stroke thickness does not scale horizontally.
    pub no_hscale: bool,
    /// NoVScaleFlag: stroke thickness does not scale vertically.
    pub no_vscale: bool,
    pub pixel_hinting: bool,
    /// NoCloseFlag: stroke is not closed automatically.
    pub no_close: bool,
    /// HasFillFlag: non-solid line fill (gradient / bitmap). When None the
    /// stroke is solid (`LineStyle::color`).
    pub fill: Option<FillStyle>,
}

#[derive(Clone, Debug)]
pub struct LineStyle {
    pub width: i32,
    pub color: u32,
    /// LineStyle2 record data; None for classic LineStyle1 records.
    pub style2: Option<Box<LineStyle2>>,
}

#[derive(Clone, Copy, Debug)]
pub enum EdgeRec {
    Straight { dx: i32, dy: i32 },
    Curved { cdx: i32, cdy: i32, adx: i32, ady: i32 },
}

#[derive(Clone, Debug)]
pub struct StyleRec {
    pub move_to: Option<(i32, i32)>,
    pub fill0: Option<u32>,
    pub fill1: Option<u32>,
    pub line: Option<u32>,
    pub new_styles: Option<(Vec<FillStyle>, Vec<LineStyle>)>,
}

#[derive(Clone, Debug)]
pub enum ShapeRecord {
    Edge(EdgeRec),
    Style(StyleRec),
    End,
}

#[derive(Clone, Debug)]
pub struct ShapeDef {
    pub id: u16,
    pub version: u8, // shape version 1..=4
    pub bounds: SRect,
    pub edge_bounds: SRect,
    pub fills: Vec<FillStyle>,
    pub lines: Vec<LineStyle>,
    pub records: Vec<ShapeRecord>,
}

#[derive(Clone, Debug)]
pub enum MorphFill {
    Solid { start: u32, end: u32 },
    Gradient {
        style: u8,
        start_mat: Matrix,
        end_mat: Matrix,
        ramp: Vec<(u8, u32, u8, u32)>,
        /// Focal gradient (style 0x13) start focal point (FIXED8); zero otherwise.
        start_focal: Fixed8,
        /// Focal gradient (style 0x13) end focal point (FIXED8); zero otherwise.
        end_focal: Fixed8,
    },
    Bitmap { id: u16, style: u8, start_mat: Matrix, end_mat: Matrix },
}

/// MorphLineStyle2 record extras (DefineMorphShape2). Same flag layout as
/// `LineStyle2`, but solid colors and fills come in start/end pairs.
#[derive(Clone, Debug)]
pub struct MorphLineStyle2 {
    pub start_cap: LineCap,
    pub end_cap: LineCap,
    pub join: LineJoin,
    pub miter_limit: Fixed8,
    pub no_hscale: bool,
    pub no_vscale: bool,
    pub pixel_hinting: bool,
    pub no_close: bool,
    /// HasFillFlag: morph fill pair instead of solid start/end colors.
    pub fill: Option<MorphFill>,
}

#[derive(Clone, Debug)]
pub struct MorphLine {
    pub start_width: i32,
    pub end_width: i32,
    pub start_color: u32,
    pub end_color: u32,
    /// MorphLineStyle2 record data; None for classic MorphLineStyle1 records.
    pub style2: Option<Box<MorphLineStyle2>>,
}

#[derive(Clone, Debug)]
pub struct MorphDef {
    pub id: u16,
    pub start_bounds: SRect,
    pub end_bounds: SRect,
    pub start_edge_bounds: SRect,
    pub end_edge_bounds: SRect,
    /// DefineMorphShape2 flags byte (0 for DefineMorphShape1).
    pub flags: u8,
    /// Raw Offset field (byte offset from the Offset field itself to the
    /// first EndEdge record), kept verbatim for lossless round-trips.
    pub offset: u32,
    pub fills: Vec<MorphFill>,
    pub lines: Vec<MorphLine>,
    pub start_records: Vec<ShapeRecord>,
    pub end_records: Vec<ShapeRecord>,
}

#[derive(Clone, Debug)]
pub struct TextRecord {
    pub font_id: Option<u16>,
    pub color: Option<u32>,
    pub x_offset: Option<i16>,
    pub y_offset: Option<i16>,
    pub height: Option<u16>,
    pub glyphs: Vec<(u16, i16)>,
}

#[derive(Clone, Debug)]
pub struct TextDef {
    pub id: u16,
    pub bounds: SRect,
    pub matrix: Matrix,
    pub records: Vec<TextRecord>,
    pub alpha: bool,
}

#[derive(Clone, Debug)]
pub struct FontDef {
    pub id: u16,
    pub name: String,
    pub glyphs: Vec<Vec<ShapeRecord>>,
    pub codes: Vec<u16>,
    pub advances: Vec<u16>,
    pub ascent: i16,
    pub descent: i16,
    pub leading: i16,
    /// Font design units per em: 1024 for DefineFont/DefineFont2, 20480 for DefineFont3.
    pub em: u16,
    pub bold: bool,
    pub italic: bool,
}

#[derive(Clone, Debug)]
pub enum BitmapDef {
    Jpeg { id: u16, data: Vec<u8>, tables: bool, alpha: Option<Vec<u8>> },
    Lossless { id: u16, format: u8, width: u16, height: u16, data: Vec<u8>, alpha: bool },
}

impl BitmapDef {
    pub fn id(&self) -> u16 {
        match self {
            BitmapDef::Jpeg { id, .. } | BitmapDef::Lossless { id, .. } => *id,
        }
    }
}

#[derive(Clone, Debug)]
pub struct ButtonRecord {
    pub char_id: u16,
    pub depth: u16,
    pub matrix: Matrix,
    pub cxform: ColorTransform,
    pub up: bool,
    pub over: bool,
    pub down: bool,
    pub hit_test: bool,
}

#[derive(Clone, Debug)]
pub struct ButtonDef {
    pub id: u16,
    pub records: Vec<ButtonRecord>,
    pub actions: Vec<(u16, Rc<Vec<u8>>)>, // (conditions, action bytes) for Button2 cond actions
    pub sounds: ButtonSounds,
}

#[derive(Clone, Debug)]
pub struct SpriteDef {
    pub id: u16,
    pub frame_count: u16,
    pub tags: Vec<Tag>,
}

#[derive(Clone, Debug)]
pub struct EditTextDef {
    pub id: u16,
    pub bounds: SRect,
    pub font_id: Option<u16>,
    pub font_class: Option<String>,
    pub font_height: u16,
    pub text_color: u32,
    pub align: u8,
    pub left_margin: u16,
    pub right_margin: u16,
    pub indent: u16,
    pub leading: i16,
    pub variable_name: String,
    pub initial_text: String,
    pub has_text: bool,
    pub word_wrap: bool,
    pub multiline: bool,
    pub password: bool,
    pub border: bool,
    pub no_select: bool,
    pub read_only: bool,
    pub was_static: bool,
    pub auto_size: bool,
    pub use_outlines: bool,
    pub has_layout: bool,
    pub has_max: bool,
    pub max_length: u16,
    pub html: bool,
    /// CSMTextSettings (tag 74), when present for this character.
    pub advanced_rendering: bool,
    pub grid_fit: u8,
    pub thickness: f32,
    pub sharpness: f32,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct SoundEnvelopePoint {
    pub mark44: u32,
    pub level0: u16,
    pub level1: u16,
}

#[derive(Clone, Debug)]
pub struct SoundInfo {
    pub sync_stop: bool,
    pub sync_no_multiple: bool,
    pub in_point44: u32,
    pub out_point44: u32,
    pub loops: u16,
    pub envelope: Vec<SoundEnvelopePoint>,
}

impl Default for SoundInfo {
    fn default() -> Self {
        Self {
            sync_stop: false,
            sync_no_multiple: false,
            in_point44: 0,
            out_point44: 0x7FFF_FFFF,
            loops: 0,
            envelope: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SoundDef {
    pub id: u16,
    /// Raw SWF SOUNDFORMAT byte (compression in high nibble, rate bits 2..3, 16-bit bit 1, stereo bit 0).
    pub format: u8,
    pub n_samples: u32,
    pub delay: u16,
    pub data: Vec<u8>,
}

impl SoundDef {
    pub fn compression(&self) -> u8 {
        self.format & 0xF0
    }
    pub fn rate(&self) -> u32 {
        const RATES: [u32; 4] = [5512, 11025, 22050, 44100];
        RATES[((self.format >> 2) & 3) as usize]
    }
    pub fn stereo(&self) -> bool {
        self.format & 1 != 0
    }
    pub fn sample_size(&self) -> u8 {
        if self.format & 2 != 0 { 16 } else { 8 }
    }
}

#[derive(Clone, Debug, Default)]
pub struct ButtonSound {
    pub char_id: u16,
    pub info: SoundInfo,
}

#[derive(Clone, Debug, Default)]
pub struct ButtonSounds {
    pub up: Option<ButtonSound>,
    pub over: Option<ButtonSound>,
    pub down: Option<ButtonSound>,
    pub hit: Option<ButtonSound>,
}

#[derive(Clone, Debug)]
pub struct SoundStreamHead {
    pub format: u8,
    pub sample_count: u16,
    pub delay: u16,
}

#[derive(Clone, Debug)]
pub enum Character {
    Shape(Rc<ShapeDef>),
    Morph(Rc<MorphDef>),
    Text(Rc<TextDef>),
    Font(Arc<FontDef>),
    Bitmap(Rc<BitmapDef>),
    Sprite(Rc<SpriteDef>),
    Button(Rc<ButtonDef>),
    EditText(Rc<EditTextDef>),
    Sound(Rc<SoundDef>),
}

// PlaceObject flags (raw PlaceObject2 bits, re-packed the same way SwfDotNet does)
pub const PLACE_CLIP_ACTIONS: u8 = 0x01;
pub const PLACE_CLIP_DEPTH: u8 = 0x02;
pub const PLACE_NAME: u8 = 0x04;
pub const PLACE_RATIO: u8 = 0x08;
pub const PLACE_CXFORM: u8 = 0x10;
pub const PLACE_MATRIX: u8 = 0x20;
pub const PLACE_CHARACTER: u8 = 0x40;
pub const PLACE_MOVE: u8 = 0x80;

#[derive(Clone, Debug)]
pub struct PlaceTag {
    /// Low byte of the PlaceObject2/3/4 flags (same bit layout as PlaceObject2).
    pub flags: u8,
    /// High byte of the PlaceObject3/4 flags (filter list, blend mode,
    /// cacheAsBitmap, class name, image, visible, opaque background).
    pub flags_hi: u8,
    pub depth: u16,
    pub character_id: Option<u16>,
    /// PlaceObject3/4 class name, placed when HasClassName (or HasImage
    /// without HasCharacter) is set.
    pub class_name: Option<String>,
    pub matrix: Option<Matrix>,
    pub cxform: Option<ColorTransform>,
    pub ratio: Option<u16>,
    pub name: Option<String>,
    pub clip_depth: Option<u16>,
    /// PlaceObject3/4 filter list (typed); None when HasFilterList is clear.
    pub filters: Option<Vec<Filter>>,
    pub blend_mode: Option<u8>,
    pub cache_as_bitmap: Option<bool>,
    pub visible: Option<bool>,
    pub background_color: Option<u32>,
}

/// PlaceObject3 high flag bits (second flags byte).
pub const PLACE2_HAS_FILTER_LIST: u8 = 0x01;
pub const PLACE2_HAS_BLEND_MODE: u8 = 0x02;
pub const PLACE2_HAS_CACHE_AS_BITMAP: u8 = 0x04;
pub const PLACE2_HAS_CLASS_NAME: u8 = 0x08;
pub const PLACE2_HAS_IMAGE: u8 = 0x10;
pub const PLACE2_HAS_VISIBLE: u8 = 0x20;
pub const PLACE2_OPAQUE_BACKGROUND: u8 = 0x40;

// ---------------------------------------------------------------------------
// Filter list records (PlaceObject3/4, SWF19 "Filter list")
// ---------------------------------------------------------------------------
// Flag bit positions per filter record, matching Ruffle's swf types.
pub mod filter_flags {
    /// DropShadow / Glow: 1<<7 (DropShadow calls it INNER_SHADOW).
    pub const INNER_SHADOW: u8 = 1 << 7;
    /// DropShadow / Glow / Bevel / Gradient*: 1<<6.
    pub const KNOCKOUT: u8 = 1 << 6;
    /// DropShadow / Glow / Bevel / Gradient*: 1<<5. When clear the source
    /// object is hidden (`hide_object`).
    pub const COMPOSITE_SOURCE: u8 = 1 << 5;
    /// Bevel / Gradient*: 1<<4 (bevel type "full").
    pub const ON_TOP: u8 = 1 << 4;
    /// Blur passes mask (DropShadow / Glow / Blur quality): low 5 bits.
    pub const PASSES: u8 = 0b11111;
    /// Blur filter passes live in bits 7..3 (see BlurFilter::num_passes).
    pub const BLUR_PASSES_SHIFT: u32 = 3;
    /// Bevel / Gradient* passes mask: low 4 bits.
    pub const PASSES4: u8 = 0b1111;
    /// Convolution: 1<<1.
    pub const CLAMP: u8 = 1 << 1;
    /// Convolution: 1<<0.
    pub const PRESERVE_ALPHA: u8 = 1 << 0;
}

/// DropShadowFilter record (filter id 0).
#[derive(Clone, Debug, PartialEq)]
pub struct DropShadowFilter {
    /// 0xAARRGGBB.
    pub color: u32,
    pub blur_x: Fixed16,
    pub blur_y: Fixed16,
    /// Radians (FIXED 16.16).
    pub angle: Fixed16,
    pub distance: Fixed16,
    pub strength: Fixed8,
    pub flags: u8,
}

impl DropShadowFilter {
    pub fn is_inner(&self) -> bool {
        self.flags & filter_flags::INNER_SHADOW != 0
    }
    pub fn is_knockout(&self) -> bool {
        self.flags & filter_flags::KNOCKOUT != 0
    }
    pub fn composite_source(&self) -> bool {
        self.flags & filter_flags::COMPOSITE_SOURCE != 0
    }
    /// Ruffle `hide_object`: the source object is not composited.
    pub fn hide_object(&self) -> bool {
        !self.composite_source()
    }
    pub fn num_passes(&self) -> u8 {
        self.flags & filter_flags::PASSES
    }
}

/// BlurFilter record (filter id 1).
#[derive(Clone, Debug, PartialEq)]
pub struct BlurFilter {
    pub blur_x: Fixed16,
    pub blur_y: Fixed16,
    pub flags: u8,
}

impl BlurFilter {
    /// Passes/quality: bits 7..3.
    pub fn num_passes(&self) -> u8 {
        (self.flags & (filter_flags::PASSES << filter_flags::BLUR_PASSES_SHIFT))
            >> filter_flags::BLUR_PASSES_SHIFT
    }
    /// A blur with zero passes or blur x/y <= 1 has no visible effect
    /// (matches Ruffle's `BlurFilter::impotent` and the blur shader skip).
    pub fn impotent(&self) -> bool {
        self.num_passes() == 0
            || (self.blur_x.to_f32() <= 1.0 && self.blur_y.to_f32() <= 1.0)
    }
}

/// GlowFilter record (filter id 2).
#[derive(Clone, Debug, PartialEq)]
pub struct GlowFilter {
    pub color: u32,
    pub blur_x: Fixed16,
    pub blur_y: Fixed16,
    pub strength: Fixed8,
    pub flags: u8,
}

impl GlowFilter {
    pub fn is_inner(&self) -> bool {
        self.flags & filter_flags::INNER_SHADOW != 0
    }
    pub fn is_knockout(&self) -> bool {
        self.flags & filter_flags::KNOCKOUT != 0
    }
    pub fn composite_source(&self) -> bool {
        self.flags & filter_flags::COMPOSITE_SOURCE != 0
    }
    pub fn num_passes(&self) -> u8 {
        self.flags & filter_flags::PASSES
    }
}

/// BevelFilter record (filter id 3). Note the SWF spec's color order is
/// wrong: HighlightColor is stored first, then ShadowColor (matches Ruffle).
#[derive(Clone, Debug, PartialEq)]
pub struct BevelFilter {
    pub highlight_color: u32,
    pub shadow_color: u32,
    pub blur_x: Fixed16,
    pub blur_y: Fixed16,
    pub angle: Fixed16,
    pub distance: Fixed16,
    pub strength: Fixed8,
    pub flags: u8,
}

impl BevelFilter {
    pub fn is_inner(&self) -> bool {
        self.flags & filter_flags::INNER_SHADOW != 0
    }
    pub fn is_on_top(&self) -> bool {
        self.flags & filter_flags::ON_TOP != 0
    }
    /// Bevel type: "inner" (INNER_SHADOW), "full" (ON_TOP), else "outer".
    pub fn is_outer(&self) -> bool {
        !self.is_inner() && !self.is_on_top()
    }
    pub fn is_knockout(&self) -> bool {
        self.flags & filter_flags::KNOCKOUT != 0
    }
    pub fn composite_source(&self) -> bool {
        self.flags & filter_flags::COMPOSITE_SOURCE != 0
    }
    pub fn num_passes(&self) -> u8 {
        self.flags & filter_flags::PASSES4
    }
}

/// One GradientGlow/GradientBevel ramp entry.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GradientRecord {
    pub ratio: u8,
    /// 0xAARRGGBB.
    pub color: u32,
}

/// GradientFilter record body (filter id 4 = GradientGlow, id 7 =
/// GradientBevel).
#[derive(Clone, Debug, PartialEq)]
pub struct GradientFilter {
    pub colors: Vec<GradientRecord>,
    pub blur_x: Fixed16,
    pub blur_y: Fixed16,
    pub angle: Fixed16,
    pub distance: Fixed16,
    pub strength: Fixed8,
    pub flags: u8,
}

impl GradientFilter {
    pub fn is_inner(&self) -> bool {
        self.flags & filter_flags::INNER_SHADOW != 0
    }
    pub fn is_on_top(&self) -> bool {
        self.flags & filter_flags::ON_TOP != 0
    }
    pub fn is_outer(&self) -> bool {
        !self.is_inner() && !self.is_on_top()
    }
    pub fn is_knockout(&self) -> bool {
        self.flags & filter_flags::KNOCKOUT != 0
    }
    pub fn composite_source(&self) -> bool {
        self.flags & filter_flags::COMPOSITE_SOURCE != 0
    }
    pub fn num_passes(&self) -> u8 {
        self.flags & filter_flags::PASSES4
    }
}

/// ConvolutionFilter record (filter id 5).
#[derive(Clone, Debug, PartialEq)]
pub struct ConvolutionFilter {
    pub num_matrix_cols: u8,
    pub num_matrix_rows: u8,
    /// Row-major `cols * rows` entries.
    pub matrix: Vec<f32>,
    pub divisor: f32,
    pub bias: f32,
    /// 0xAARRGGBB; used for pixels outside the source when clamp is off.
    pub default_color: u32,
    pub flags: u8,
}

impl ConvolutionFilter {
    pub fn is_clamped(&self) -> bool {
        self.flags & filter_flags::CLAMP != 0
    }
    pub fn is_preserve_alpha(&self) -> bool {
        self.flags & filter_flags::PRESERVE_ALPHA != 0
    }
}

/// ColorMatrixFilter record (filter id 6): 4x5 matrix operating on
/// straight (non-premultiplied) RGBA.
#[derive(Clone, Debug, PartialEq)]
pub struct ColorMatrixFilter {
    /// Row-major: [r_to_r .. r_extra, g_to_g .. g_extra, ...].
    pub matrix: [f32; 20],
}

impl Default for ColorMatrixFilter {
    fn default() -> Self {
        Self {
            matrix: [
                1.0, 0.0, 0.0, 0.0, 0.0, // r
                0.0, 1.0, 0.0, 0.0, 0.0, // g
                0.0, 0.0, 1.0, 0.0, 0.0, // b
                0.0, 0.0, 0.0, 1.0, 0.0, // a
            ],
        }
    }
}

impl ColorMatrixFilter {
    pub fn impotent(&self) -> bool {
        self == &Self::default()
    }
}

/// Typed filter record from a PlaceObject3/4 filter list.
#[derive(Clone, Debug, PartialEq)]
pub enum Filter {
    DropShadow(Box<DropShadowFilter>),
    Blur(Box<BlurFilter>),
    Glow(Box<GlowFilter>),
    Bevel(Box<BevelFilter>),
    GradientGlow(Box<GradientFilter>),
    Convolution(Box<ConvolutionFilter>),
    ColorMatrix(Box<ColorMatrixFilter>),
    GradientBevel(Box<GradientFilter>),
}

#[derive(Clone, Debug)]
pub enum Tag {
    Place(PlaceTag),
    RemoveObject { depth: u16 },
    ShowFrame,
    DoAction(Rc<Vec<u8>>),
    InitAction { sprite_id: u16, code: Rc<Vec<u8>> },
    FrameLabel(String),
    StartSound { id: u16, info: SoundInfo },
    StopSound,
    SoundStreamHead(SoundStreamHead),
    SoundStreamBlock(Rc<Vec<u8>>),
    /// Tag 69: FileAttributes flags (bit 3 = ActionScript 3 / AVM2).
    FileAttributes { flags: u32 },
    /// Tag 65: ScriptLimits (max recursion depth, timeout seconds).
    ScriptLimits { max_recursion: u16, timeout_seconds: u16 },
    /// Tag 77: Metadata XML string.
    Metadata(String),
    /// Tag 72 (DoABC) or tag 82 (DoABC2): ABC bytecode block.
    /// For tag 72, `flags` is 0 and `name` is empty.
    DoAbc { flags: u32, name: String, data: Rc<Vec<u8>> },
    /// Tag 76: SymbolClass character-id -> fully qualified class name pairs.
    SymbolClass(Vec<(u16, String)>),
    /// Tag 56: ExportAssets character-id -> symbol name pairs.
    ExportAssets(Vec<(u16, String)>),
    /// Tag 78: DefineScalingGrid (character id + 9-slice splitter rect).
    ScalingGrid { id: u16, rect: SRect },
    /// Tag 86: DefineSceneAndFrameLabelData.
    SceneAndFrameLabelData {
        scenes: Vec<(u32, String)>,
        frame_labels: Vec<(u32, String)>,
    },
    /// Tag 87: DefineBinaryData.
    BinaryData { id: u16, data: Rc<Vec<u8>> },
    /// Tag 88: DefineFontName (font id, name, copyright string).
    FontName { id: u16, name: String, copyright: String },
    /// Tag 91: DefineFont4 (CFF font; data is None when no font data is present).
    Font4 { id: u16, flags: u8, name: String, data: Option<Rc<Vec<u8>>> },
    /// Tag 60: DefineVideoStream metadata.
    VideoStream {
        id: u16,
        num_frames: u16,
        width: u16,
        height: u16,
        flags: u8,
        codec: u8,
    },
    /// Tag 61: VideoFrame payload (stream id, frame index, codec bytes).
    VideoFrame { stream_id: u16, frame_num: u16, data: Rc<Vec<u8>> },
    End,
}

pub struct Swf {
    pub version: u8,
    pub frame_size: SRect,
    pub frame_rate: u16,
    pub frame_count: u16,
    pub background: u32,
    pub dictionary: HashMap<u16, Rc<Character>>,
    pub tags: Vec<Tag>,
    pub jpeg_tables: Vec<u8>,
}

// ---------------------------------------------------------------------------
// Tag parsing
// ---------------------------------------------------------------------------
fn read_fill_styles(r: &mut Reader, shape_version: u8) -> Vec<FillStyle> {
    r.align();
    let mut count = r.read_u8() as usize;
    if count == 0xFF && shape_version >= 2 {
        count = r.read_u16() as usize;
    }
    let mut out = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        out.push(read_fill_style(r, shape_version));
    }
    out
}

fn read_fill_style(r: &mut Reader, shape_version: u8) -> FillStyle {
    r.align();
    let ty = r.read_u8();
    match ty {
        0x00 => {
            let color = if shape_version >= 3 { r.read_rgba() } else { r.read_rgb() };
            FillStyle::Solid(color)
        }
        0x10 | 0x12 | 0x13 => {
            let matrix = r.read_matrix();
            let n = r.read_u8() as usize;
            let mut ramp = Vec::with_capacity(n);
            for _ in 0..n {
                let ratio = r.read_u8();
                let color = if shape_version >= 3 { r.read_rgba() } else { r.read_rgb() };
                ramp.push((ratio, color));
            }
            if ty == 0x13 {
                // focal point, unused by the software renderer
                let _focal = r.read_fixed8();
            }
            if ty == 0x10 {
                FillStyle::LinearGradient { matrix, ramp }
            } else {
                FillStyle::RadialGradient { matrix, ramp }
            }
        }
        0x40..=0x43 => {
            let id = r.read_u16();
            let matrix = r.read_matrix();
            FillStyle::Bitmap { id, matrix, style: ty }
        }
        _ => FillStyle::Solid(0xFF00_0000),
    }
}

fn read_line_styles(r: &mut Reader, shape_version: u8) -> Vec<LineStyle> {
    r.align();
    let mut count = r.read_u8() as usize;
    if count == 0xFF && shape_version >= 2 {
        count = r.read_u16() as usize;
    }
    let mut out = Vec::with_capacity(count.min(4096));
    for _ in 0..count {
        if shape_version >= 4 {
            // LineStyle2 (DefineShape4 / DefineMorphShape2). The flags are a
            // UB[16] field packed MSB-first; layout matches SWF19 LINESTYLE2
            // and Ruffle's LineStyleFlag bit positions.
            r.align();
            let width = r.read_u16() as i32;
            let start_cap = r.read_ubits(2);
            let join = r.read_ubits(2);
            let has_fill = r.read_ubits(1);
            let no_hscale = r.read_ubits(1) != 0;
            let no_vscale = r.read_ubits(1) != 0;
            let pixel_hinting = r.read_ubits(1) != 0;
            let _reserved = r.read_ubits(5);
            let no_close = r.read_ubits(1) != 0;
            let end_cap = r.read_ubits(2);
            let miter_limit = if join == 2 { r.read_fixed8() } else { Fixed8::ZERO };
            let mut fill = None;
            let mut color = 0xFF00_0000u32;
            if has_fill != 0 {
                let f = read_fill_style(r, shape_version);
                if let FillStyle::Solid(c) = &f {
                    color = *c;
                }
                fill = Some(f);
            } else {
                color = r.read_rgba();
            }
            let style2 = LineStyle2 {
                start_cap: LineCap::from_u8(start_cap as u8),
                end_cap: LineCap::from_u8(end_cap as u8),
                join: LineJoin::from_u8(join as u8),
                miter_limit,
                no_hscale,
                no_vscale,
                pixel_hinting,
                no_close,
                fill,
            };
            out.push(LineStyle { width, color, style2: Some(Box::new(style2)) });
        } else {
            let width = r.read_u16() as i32;
            let color = if shape_version >= 3 { r.read_rgba() } else { r.read_rgb() };
            out.push(LineStyle { width, color, style2: None });
        }
    }
    out
}

fn read_shape_records(r: &mut Reader, shape_version: u8, mut fill_bits: u32, mut line_bits: u32) -> Vec<ShapeRecord> {
    let mut out = Vec::new();
    loop {
        let type_flag = r.read_ubits(1);
        let flags = r.read_ubits(5);
        if type_flag == 0 {
            if flags == 0 {
                out.push(ShapeRecord::End);
                break;
            }
            let mut rec = StyleRec {
                move_to: None,
                fill0: None,
                fill1: None,
                line: None,
                new_styles: None,
            };
            if flags & 0x01 != 0 {
                let bits = r.read_ubits(5);
                let x = r.read_sbits(bits);
                let y = r.read_sbits(bits);
                rec.move_to = Some((x, y));
            }
            if flags & 0x02 != 0 {
                rec.fill0 = Some(r.read_ubits(fill_bits));
            }
            if flags & 0x04 != 0 {
                rec.fill1 = Some(r.read_ubits(fill_bits));
            }
            if flags & 0x08 != 0 {
                rec.line = Some(r.read_ubits(line_bits));
            }
            if flags & 0x10 != 0 {
                r.align();
                let fills = read_fill_styles(r, shape_version);
                let lines = read_line_styles(r, shape_version);
                fill_bits = r.read_ubits(4);
                line_bits = r.read_ubits(4);
                rec.new_styles = Some((fills, lines));
            }
            out.push(ShapeRecord::Style(rec));
        } else {
            let num_bits = (flags & 0x0F) + 2;
            if flags & 0x10 != 0 {
                let general = r.read_ubits(1);
                let (dx, dy) = if general != 0 {
                    (r.read_sbits(num_bits), r.read_sbits(num_bits))
                } else {
                    let vert = r.read_ubits(1);
                    if vert == 0 {
                        (r.read_sbits(num_bits), 0)
                    } else {
                        (0, r.read_sbits(num_bits))
                    }
                };
                out.push(ShapeRecord::Edge(EdgeRec::Straight { dx, dy }));
            } else {
                let cdx = r.read_sbits(num_bits);
                let cdy = r.read_sbits(num_bits);
                let adx = r.read_sbits(num_bits);
                let ady = r.read_sbits(num_bits);
                out.push(ShapeRecord::Edge(EdgeRec::Curved { cdx, cdy, adx, ady }));
            }
        }
        if out.len() > 2_000_000 {
            break;
        }
    }
    out
}

fn parse_shape_with_style(r: &mut Reader, id: u16, version: u8, bounds: SRect) -> ShapeDef {
    parse_shape_with_style_edge(r, id, version, bounds, bounds)
}
fn parse_shape_with_style_edge(r: &mut Reader, id: u16, version: u8, bounds: SRect, edge_bounds: SRect) -> ShapeDef {
    r.align();
    let fills = read_fill_styles(r, version);
    let lines = read_line_styles(r, version);
    r.align();
    let fill_bits = r.read_ubits(4);
    let line_bits = r.read_ubits(4);
    let records = read_shape_records(r, version, fill_bits, line_bits);
    ShapeDef { id, version, bounds, edge_bounds, fills, lines, records }
}

fn parse_glyph(r: &mut Reader) -> Vec<ShapeRecord> {
    r.align();
    let fill_bits = r.read_ubits(4);
    let line_bits = r.read_ubits(4);
    read_shape_records(r, 1, fill_bits, line_bits)
}

fn parse_define_shape(r: &mut Reader, version: u8, id: u16) -> ShapeDef {
    let bounds = r.read_rect();
    let mut edge_bounds = bounds;
    if version >= 4 {
        // DefineShape4 adds EdgeBounds and a flags byte (uses fill winding,
        // non-scaling strokes) between ShapeBounds and the style arrays.
        edge_bounds = r.read_rect();
        let _flags = r.read_u8();
    }
    parse_shape_with_style_edge(r, id, version, bounds, edge_bounds)
}

/// Parse one morph fill style record (start/end pair).
fn read_morph_fill_style(r: &mut Reader) -> MorphFill {
    r.align();
    let ty = r.read_u8();
    match ty {
        0x00 => {
            let start = r.read_rgba();
            let end = r.read_rgba();
            MorphFill::Solid { start, end }
        }
        0x10 | 0x12 | 0x13 => {
            let start_mat = r.read_matrix();
            let end_mat = r.read_matrix();
            r.align();
            let n = r.read_u8() as usize;
            let mut ramp = Vec::with_capacity(n.min(1024));
            for _ in 0..n {
                let sr = r.read_u8();
                let sc = r.read_rgba();
                let er = r.read_u8();
                let ec = r.read_rgba();
                ramp.push((sr, sc, er, ec));
            }
            let (start_focal, end_focal) = if ty == 0x13 {
                // Morph focal gradient: start/end focal points as FIXED8
                // (matches Ruffle's read_morph_fill_style; keeps byte counts
                // right so the trailing line styles stay in sync).
                (r.read_fixed8(), r.read_fixed8())
            } else {
                (Fixed8::ZERO, Fixed8::ZERO)
            };
            MorphFill::Gradient { style: ty, start_mat, end_mat, ramp, start_focal, end_focal }
        }
        0x40..=0x43 => {
            let cid = r.read_u16();
            let start_mat = r.read_matrix();
            let end_mat = r.read_matrix();
            MorphFill::Bitmap { id: cid, style: ty, start_mat, end_mat }
        }
        _ => MorphFill::Solid { start: 0xFF00_0000, end: 0xFF00_0000 },
    }
}

fn parse_define_morph(r: &mut Reader, id: u16, version: u8) -> MorphDef {
    let start_bounds = r.read_rect();
    let end_bounds = r.read_rect();
    let mut start_edge_bounds = start_bounds;
    let mut end_edge_bounds = end_bounds;
    let mut flags = 0u8;
    if version >= 2 {
        // DefineMorphShape2 adds edge bounds and a flags byte.
        start_edge_bounds = r.read_rect();
        end_edge_bounds = r.read_rect();
        flags = r.read_u8();
    }
    let offset = r.read_u32();
    r.align();
    // Morph fill styles
    let mut fcount = r.read_u8() as usize;
    if fcount == 0xFF {
        fcount = r.read_u16() as usize;
    }
    let mut fills = Vec::with_capacity(fcount.min(1024));
    for _ in 0..fcount {
        fills.push(read_morph_fill_style(r));
    }
    r.align();
    let mut lcount = r.read_u8() as usize;
    if lcount == 0xFF {
        lcount = r.read_u16() as usize;
    }
    let mut lines = Vec::with_capacity(lcount.min(1024));
    for _ in 0..lcount {
        let start_width = r.read_u16() as i32;
        let end_width = r.read_u16() as i32;
        let mut style2 = None;
        let start_color;
        let end_color;
        if version >= 2 {
            // MorphLineStyle2: same flag layout as LineStyle2, but colors and
            // fills come in start/end pairs.
            r.align();
            let start_cap = r.read_ubits(2);
            let join = r.read_ubits(2);
            let has_fill = r.read_ubits(1);
            let no_hscale = r.read_ubits(1) != 0;
            let no_vscale = r.read_ubits(1) != 0;
            let pixel_hinting = r.read_ubits(1) != 0;
            let _reserved = r.read_ubits(5);
            let no_close = r.read_ubits(1) != 0;
            let end_cap = r.read_ubits(2);
            let miter_limit = if join == 2 { r.read_fixed8() } else { Fixed8::ZERO };
            let mut fill = None;
            if has_fill != 0 {
                fill = Some(read_morph_fill_style(r));
                start_color = 0xFF00_0000;
                end_color = 0xFF00_0000;
            } else {
                start_color = r.read_rgba();
                end_color = r.read_rgba();
            }
            style2 = Some(Box::new(MorphLineStyle2 {
                start_cap: LineCap::from_u8(start_cap as u8),
                end_cap: LineCap::from_u8(end_cap as u8),
                join: LineJoin::from_u8(join as u8),
                miter_limit,
                no_hscale,
                no_vscale,
                pixel_hinting,
                no_close,
                fill,
            }));
        } else {
            start_color = r.read_rgba();
            end_color = r.read_rgba();
        }
        lines.push(MorphLine { start_width, end_width, start_color, end_color, style2 });
    }
    r.align();
    let fill_bits = r.read_ubits(4);
    let line_bits = r.read_ubits(4);
    let start_records = read_shape_records(r, 1, fill_bits, line_bits);
    r.align();
    let fill_bits = r.read_ubits(4);
    let line_bits = r.read_ubits(4);
    let end_records = read_shape_records(r, 1, fill_bits, line_bits);
    MorphDef {
        id,
        start_bounds,
        end_bounds,
        start_edge_bounds,
        end_edge_bounds,
        flags,
        offset,
        fills,
        lines,
        start_records,
        end_records,
    }
}

fn parse_define_text(r: &mut Reader, id: u16, alpha: bool) -> TextDef {
    let bounds = r.read_rect();
    let matrix = r.read_matrix();
    r.align();
    let glyph_bits = r.read_u8() as u32;
    let advance_bits = r.read_u8() as u32;
    let mut records = Vec::new();
    loop {
        r.align();
        let type_flag = r.read_ubits(1);
        let _reserved = r.read_ubits(3);
        let has_font = r.read_ubits(1) != 0;
        let has_color = r.read_ubits(1) != 0;
        let has_y = r.read_ubits(1) != 0;
        let has_x = r.read_ubits(1) != 0;
        if type_flag == 0 {
            break;
        }
        let mut rec = TextRecord {
            font_id: None,
            color: None,
            x_offset: None,
            y_offset: None,
            height: None,
            glyphs: Vec::new(),
        };
        if has_font {
            rec.font_id = Some(r.read_u16());
        }
        if has_color {
            rec.color = Some(if alpha { r.read_rgba() } else { r.read_rgb() });
        }
        if has_x {
            rec.x_offset = Some(r.read_i16());
        }
        if has_y {
            rec.y_offset = Some(r.read_i16());
        }
        if has_font {
            rec.height = Some(r.read_u16());
        }
        r.align();
        let glyph_count = r.read_u8() as usize;
        for _ in 0..glyph_count {
            let index = r.read_ubits(glyph_bits) as u16;
            let advance = r.read_sbits(advance_bits) as i16;
            rec.glyphs.push((index, advance));
        }
        records.push(rec);
        if records.len() > 100_000 {
            break;
        }
    }
    TextDef { id, bounds, matrix, records, alpha }
}

fn parse_define_font(r: &mut Reader, id: u16) -> FontDef {
    // DefineFont (v1) has no explicit glyph count. The first OffsetTable
    // entry is the byte offset of the first glyph shape, which equals
    // numGlyphs * 2 (each offset is a UI16). Offsets are measured from the
    // start of the OffsetTable.
    let table_base = r.pos;
    let first_offset = r.read_u16() as usize;
    let num_glyphs = (first_offset / 2).min(32767);
    let mut offsets = Vec::with_capacity(num_glyphs);
    offsets.push(first_offset);
    for _ in 1..num_glyphs {
        offsets.push(r.read_u16() as usize);
    }
    let mut glyphs = Vec::with_capacity(num_glyphs);
    for off in offsets {
        let target = table_base.saturating_add(off).min(r.data.len());
        r.align();
        r.pos = target;
        glyphs.push(parse_glyph(r));
    }
    r.align();
    FontDef { id, name: String::new(), glyphs, codes: Vec::new(), advances: Vec::new(), ascent: 0, descent: 0, leading: 0, em: 1024, bold: false, italic: false }
}

fn parse_define_font_info(r: &mut Reader, version: u8) -> (u16, String, u8, Vec<u16>) {
    let id = r.read_u16();
    let name_len = r.read_u8() as usize;
    let name = String::from_utf8_lossy(r.read_bytes(name_len.min(r.remaining()))).into_owned();
    let flags = r.read_u8();
    if version >= 2 {
        // DefineFontInfo2 carries a language code byte.
        let _lang = r.read_u8();
    }
    // Bit 0 is HAS_WIDE_CODES in the SWF encoding (same layout old players
    // and Ruffle use): Chinese fonts store 16-bit GBK code values.
    let wide = flags & 0x01 != 0;
    let mut codes = Vec::new();
    if wide {
        while r.remaining() >= 2 {
            codes.push(r.read_u16());
        }
    } else {
        while r.remaining() >= 1 {
            codes.push(r.read_u8() as u16);
        }
    }
    (id, name, flags, codes)
}

fn parse_define_edit_text(r: &mut Reader, id: u16) -> EditTextDef {
    let bounds = r.read_rect();
    r.align();
    let f1 = r.read_u8();
    let f2 = r.read_u8();
    let has_text = f1 & 0x80 != 0;
    let word_wrap = f1 & 0x40 != 0;
    let multiline = f1 & 0x20 != 0;
    let password = f1 & 0x10 != 0;
    let read_only = f1 & 0x08 != 0;
    let has_color = f1 & 0x04 != 0;
    let has_max = f1 & 0x02 != 0;
    let has_font = f1 & 0x01 != 0;
    let has_font_class = f2 & 0x80 != 0;
    let auto_size = f2 & 0x40 != 0;
    let has_layout = f2 & 0x20 != 0;
    let no_select = f2 & 0x10 != 0;
    let border = f2 & 0x08 != 0;
    let was_static = f2 & 0x04 != 0;
    let html = f2 & 0x02 != 0;
    let use_outlines = f2 & 0x01 != 0;
    let mut font_id = None;
    let mut font_height = 0u16;
    let mut font_class = None;
    if has_font {
        font_id = Some(r.read_u16());
    }
    if has_font_class {
        let fc = r.read_cstr();
        if !fc.is_empty() {
            font_class = Some(fc);
        }
    }
    if has_font || has_font_class {
        font_height = r.read_u16();
    }
    let text_color = if has_color { r.read_rgba() } else { 0xFF00_0000 };
    let mut max_length = 0u16;
    if has_max {
        max_length = r.read_u16();
    }
    let mut align = 0u8;
    let mut left_margin = 0u16;
    let mut right_margin = 0u16;
    let mut indent = 0u16;
    let mut leading = 0i16;
    if has_layout {
        align = r.read_u8();
        left_margin = r.read_u16();
        right_margin = r.read_u16();
        indent = r.read_u16();
        leading = r.read_i16();
    }
    let variable_name = r.read_cstr();
    let initial_text = if has_text { r.read_cstr() } else { String::new() };
    EditTextDef {
        id, bounds, font_id, font_class, font_height, text_color, align,
        left_margin, right_margin, indent, leading, variable_name, initial_text,
        has_text, word_wrap, multiline, password, border, no_select, read_only,
        was_static, auto_size, use_outlines, has_layout, has_max, max_length, html,
        advanced_rendering: false,
        grid_fit: 1,
        thickness: 0.0,
        sharpness: 0.0,
    }
}

fn parse_define_font2(r: &mut Reader, id: u16, em: u16) -> FontDef {
    let flags = r.read_u8();
    let bold = flags & 0x01 != 0;
    let italic = flags & 0x02 != 0;
    let has_layout = flags & 0x80 != 0;
    let wide_offsets = flags & 0x08 != 0;
    let wide_codes = flags & 0x04 != 0;
    let lang = r.read_u8();
    let name_len = r.read_u8() as usize;
    let name = String::from_utf8_lossy(r.read_bytes(name_len))
        .trim_end_matches('\0')
        .to_string();
    let num_glyphs = r.read_u16() as usize;
    // Offsets in the glyph offset table are relative to the start of the
    // table. Seeking explicitly (as Ruffle does) is more robust than relying
    // on glyphs being stored sequentially.
    let table_base = r.pos;
    let mut offsets = Vec::with_capacity(num_glyphs.min(65536));
    for _ in 0..num_glyphs {
        if wide_offsets {
            offsets.push(r.read_u32() as usize);
        } else {
            offsets.push(r.read_u16() as usize);
        }
    }
    let code_table_offset = if wide_offsets {
        r.read_u32() as usize
    } else {
        r.read_u16() as usize
    };
    let mut glyphs = Vec::with_capacity(num_glyphs.min(4096));
    for off in offsets {
        r.align();
        r.pos = table_base.saturating_add(off).min(r.data.len());
        glyphs.push(parse_glyph(r));
    }
    r.align();
    r.pos = table_base.saturating_add(code_table_offset).min(r.data.len());
    let mut codes = Vec::with_capacity(num_glyphs.min(4096));
    for _ in 0..num_glyphs {
        if wide_codes {
            codes.push(r.read_u16());
        } else {
            codes.push(r.read_u8() as u16);
        }
    }
    let mut advances = Vec::new();
    let mut ascent = 0i16;
    let mut descent = 0i16;
    let mut leading = 0i16;
    if has_layout {
        ascent = r.read_i16();
        descent = r.read_i16();
        leading = r.read_i16();
        advances = Vec::with_capacity(num_glyphs.min(65536));
        for _ in 0..num_glyphs {
            advances.push(r.read_u16());
        }
        for _ in 0..num_glyphs {
            let _ = r.read_rect();
        }
        let n_kerning = r.read_u16() as usize;
        let code_size = if wide_codes || lang != 0 { 2usize } else { 1usize };
        let skip = n_kerning.saturating_mul(code_size * 2 + 2);
        let _ = r.read_bytes(skip.min(r.remaining()));
    }
    FontDef { id, name, glyphs, codes, advances, ascent, descent, leading, em, bold, italic }
}

fn parse_sound_info(r: &mut Reader) -> SoundInfo {
    let mut info = SoundInfo::default();
    if r.remaining() < 1 {
        return info;
    }
    let code = r.read_u8();
    info.sync_no_multiple = code & 0x10 != 0;
    info.sync_stop = code & 0x20 != 0;
    if code & 0x01 != 0 {
        info.in_point44 = r.read_u32();
    }
    if code & 0x02 != 0 {
        info.out_point44 = r.read_u32();
    }
    if code & 0x04 != 0 {
        info.loops = r.read_u16();
    }
    if code & 0x08 != 0 {
        let n = r.read_u8() as usize;
        for _ in 0..n.min(64) {
            let mark44 = r.read_u32();
            let level0 = r.read_u16();
            let level1 = r.read_u16();
            info.envelope.push(SoundEnvelopePoint { mark44, level0, level1 });
        }
    }
    info
}

fn parse_button_sounds(r: &mut Reader) -> ButtonSounds {
    let mut sounds = ButtonSounds::default();
    let mut states = [None, None, None, None];
    for st in states.iter_mut() {
        if r.remaining() < 2 {
            break;
        }
        let char_id = r.read_u16();
        if char_id != 0 {
            let info = parse_sound_info(r);
            *st = Some(ButtonSound { char_id, info });
        }
    }
    sounds.up = states[0].take();
    sounds.over = states[1].take();
    sounds.down = states[2].take();
    sounds.hit = states[3].take();
    sounds
}

fn parse_define_button(r: &mut Reader, id: u16, version2: bool) -> ButtonDef {
    let mut action_offset = 0u16;
    if version2 {
        let _flags = r.read_u8();
        action_offset = r.read_u16();
    }
    let mut records = Vec::new();
    loop {
        r.align();
        let flags = r.read_u8();
        if flags == 0 {
            break;
        }
        let char_id = r.read_u16();
        let depth = r.read_u16();
        let matrix = r.read_matrix();
        let cxform = if version2 {
            r.read_cxform(true)
        } else {
            ColorTransform::identity()
        };
        records.push(ButtonRecord {
            char_id,
            depth,
            matrix,
            cxform,
            up: flags & 0x01 != 0,
            over: flags & 0x02 != 0,
            down: flags & 0x04 != 0,
            hit_test: flags & 0x08 != 0,
        });
        if records.len() > 10_000 {
            break;
        }
    }
    let mut actions: Vec<(u16, Rc<Vec<u8>>)> = Vec::new();
    if version2 {
        // BUTTONCONDACTION records follow the record terminator. The stored
        // ActionOffset is unreliable in real files (and not needed when the
        // action block immediately follows the records), matching Ruffle.
        if action_offset != 0 {
            loop {
                if r.remaining() < 4 {
                    break;
                }
                let length = r.read_u16();
                let conditions = r.read_u16();
                let data = if length == 0 {
                    r.read_bytes(r.remaining()).to_vec()
                } else if length >= 4 {
                    r.read_bytes((length as usize - 4).min(r.remaining())).to_vec()
                } else {
                    break;
                };
                if !data.is_empty() {
                    actions.push((conditions, Rc::new(data)));
                }
                if length == 0 {
                    break;
                }
                if actions.len() > 10_000 {
                    break;
                }
            }
        }
    } else {
        // DefineButton (v1): trailing bytes are the action list, always fired
        // on release (OVER_DOWN_TO_OVER_UP, bit 3).
        let data = r.read_bytes(r.remaining()).to_vec();
        if !data.is_empty() {
            actions.push((0x0008, Rc::new(data)));
        }
    }
    ButtonDef { id, records, actions, sounds: ButtonSounds::default() }
}

fn parse_place2(r: &mut Reader) -> PlaceTag {
    r.align();
    let raw = r.read_u8();
    let depth = r.read_u16();
    let mut flags: u8 = 0;
    if raw & 0x80 != 0 { flags |= PLACE_CLIP_ACTIONS; }
    if raw & 0x40 != 0 { flags |= PLACE_CLIP_DEPTH; }
    if raw & 0x20 != 0 { flags |= PLACE_NAME; }
    if raw & 0x10 != 0 { flags |= PLACE_RATIO; }
    if raw & 0x08 != 0 { flags |= PLACE_CXFORM; }
    if raw & 0x04 != 0 { flags |= PLACE_MATRIX; }
    if raw & 0x02 != 0 { flags |= PLACE_CHARACTER; }
    if raw & 0x01 != 0 { flags |= PLACE_MOVE; }
    let character_id = if raw & 0x02 != 0 { Some(r.read_u16()) } else { None };
    let matrix = if raw & 0x04 != 0 { Some(r.read_matrix()) } else { None };
    let cxform = if raw & 0x08 != 0 { Some(r.read_cxform(true)) } else { None };
    let ratio = if raw & 0x10 != 0 { Some(r.read_u16()) } else { None };
    let name = if raw & 0x20 != 0 { Some(r.read_cstr()) } else { None };
    let clip_depth = if raw & 0x40 != 0 { Some(r.read_u16()) } else { None };
    // Clip actions are ignored
    PlaceTag {
        flags,
        flags_hi: 0,
        depth,
        character_id,
        class_name: None,
        matrix,
        cxform,
        ratio,
        name,
        clip_depth,
        filters: None,
        blend_mode: None,
        cache_as_bitmap: None,
        visible: None,
        background_color: None,
    }
}

fn parse_place1(r: &mut Reader) -> PlaceTag {
    r.align();
    let character_id = r.read_u16();
    let depth = r.read_u16();
    let matrix = r.read_matrix();
    let mut flags = PLACE_CHARACTER | PLACE_MATRIX;
    let cxform = if r.remaining() >= 2 {
        flags |= PLACE_CXFORM;
        Some(r.read_cxform(false))
    } else {
        None
    };
    PlaceTag {
        flags,
        flags_hi: 0,
        depth,
        character_id: Some(character_id),
        class_name: None,
        matrix: Some(matrix),
        cxform,
        ratio: None,
        name: None,
        clip_depth: None,
        filters: None,
        blend_mode: None,
        cache_as_bitmap: None,
        visible: None,
        background_color: None,
    }
}

/// Read one embedded filter record from a PlaceObject3/4 filter list.
/// Layouts mirror SWF19 "Filter list" and Ruffle's `read_filter` exactly
/// (including the spec's swapped bevel color order and the gradient
/// record layout: all colors first, then all ratios).
fn read_filter(r: &mut Reader) -> Option<Filter> {
    let id = r.read_u8();
    let filter = match id {
        0 => Filter::DropShadow(Box::new(DropShadowFilter {
            color: r.read_rgba(),
            blur_x: r.read_fixed16(),
            blur_y: r.read_fixed16(),
            angle: r.read_fixed16(),
            distance: r.read_fixed16(),
            strength: r.read_fixed8(),
            flags: r.read_u8(),
        })),
        1 => Filter::Blur(Box::new(BlurFilter {
            blur_x: r.read_fixed16(),
            blur_y: r.read_fixed16(),
            flags: r.read_u8(),
        })),
        2 => Filter::Glow(Box::new(GlowFilter {
            color: r.read_rgba(),
            blur_x: r.read_fixed16(),
            blur_y: r.read_fixed16(),
            strength: r.read_fixed8(),
            flags: r.read_u8(),
        })),
        3 => Filter::Bevel(Box::new(BevelFilter {
            // Spec color order is wrong: highlight first, then shadow.
            highlight_color: r.read_rgba(),
            shadow_color: r.read_rgba(),
            blur_x: r.read_fixed16(),
            blur_y: r.read_fixed16(),
            angle: r.read_fixed16(),
            distance: r.read_fixed16(),
            strength: r.read_fixed8(),
            flags: r.read_u8(),
        })),
        4 | 7 => {
            let num_colors = r.read_u8() as usize;
            let mut colors = Vec::with_capacity(num_colors.min(256));
            for _ in 0..num_colors {
                colors.push(r.read_rgba());
            }
            let mut records = Vec::with_capacity(num_colors.min(256));
            for color in colors {
                records.push(GradientRecord { ratio: r.read_u8(), color });
            }
            let gf = GradientFilter {
                colors: records,
                blur_x: r.read_fixed16(),
                blur_y: r.read_fixed16(),
                angle: r.read_fixed16(),
                distance: r.read_fixed16(),
                strength: r.read_fixed8(),
                flags: r.read_u8(),
            };
            if id == 4 {
                Filter::GradientGlow(Box::new(gf))
            } else {
                Filter::GradientBevel(Box::new(gf))
            }
        }
        5 => {
            let num_matrix_cols = r.read_u8();
            let num_matrix_rows = r.read_u8();
            let divisor = r.read_f32();
            let bias = r.read_f32();
            let num_entries = num_matrix_cols as usize * num_matrix_rows as usize;
            let mut matrix = Vec::with_capacity(num_entries.min(1024 * 1024));
            for _ in 0..num_entries {
                matrix.push(r.read_f32());
            }
            Filter::Convolution(Box::new(ConvolutionFilter {
                num_matrix_cols,
                num_matrix_rows,
                matrix,
                divisor,
                bias,
                default_color: r.read_rgba(),
                flags: r.read_u8(),
            }))
        }
        6 => {
            let mut matrix = [0.0f32; 20];
            for m in &mut matrix {
                *m = r.read_f32();
            }
            Filter::ColorMatrix(Box::new(ColorMatrixFilter { matrix }))
        }
        _ => return None,
    };
    Some(filter)
}

fn parse_place3(r: &mut Reader) -> PlaceTag {
    r.align();
    // PlaceObject3/4 encode the flags as a little-endian u16: the low byte is
    // the PlaceObject2 flag set and the high byte carries the SWF8+ extras.
    let raw16 = r.read_u16();
    let raw = raw16 as u8;
    let flags_hi = (raw16 >> 8) as u8;
    let depth = r.read_u16();

    let mut flags: u8 = 0;
    if raw & 0x80 != 0 { flags |= PLACE_CLIP_ACTIONS; }
    if raw & 0x40 != 0 { flags |= PLACE_CLIP_DEPTH; }
    if raw & 0x20 != 0 { flags |= PLACE_NAME; }
    if raw & 0x10 != 0 { flags |= PLACE_RATIO; }
    if raw & 0x08 != 0 { flags |= PLACE_CXFORM; }
    if raw & 0x04 != 0 { flags |= PLACE_MATRIX; }
    if raw & 0x02 != 0 { flags |= PLACE_CHARACTER; }
    if raw & 0x01 != 0 { flags |= PLACE_MOVE; }

    let has_class_name = flags_hi & PLACE2_HAS_CLASS_NAME != 0
        || (flags_hi & PLACE2_HAS_IMAGE != 0 && raw & 0x02 == 0);
    let class_name = if has_class_name { Some(r.read_cstr()) } else { None };
    let character_id = if raw & 0x02 != 0 { Some(r.read_u16()) } else { None };
    let matrix = if raw & 0x04 != 0 { Some(r.read_matrix()) } else { None };
    let cxform = if raw & 0x08 != 0 { Some(r.read_cxform(true)) } else { None };
    let ratio = if raw & 0x10 != 0 { Some(r.read_u16()) } else { None };
    let name = if raw & 0x20 != 0 { Some(r.read_cstr()) } else { None };
    let clip_depth = if raw & 0x40 != 0 { Some(r.read_u16()) } else { None };

    let mut filters = None;
    if flags_hi & PLACE2_HAS_FILTER_LIST != 0 {
        let n = r.read_u8();
        let mut list = Vec::with_capacity(n.min(64) as usize);
        for _ in 0..n {
            match read_filter(r) {
                Some(f) => list.push(f),
                // Unknown filter id or truncated record: stop cleanly.
                None => break,
            }
        }
        filters = Some(list);
    }
    let blend_mode = if flags_hi & PLACE2_HAS_BLEND_MODE != 0 { Some(r.read_u8()) } else { None };
    let cache_as_bitmap = if flags_hi & PLACE2_HAS_CACHE_AS_BITMAP != 0 {
        // Some SWFs omit the trailing byte; treat truncation as "true".
        if r.remaining() > 0 { Some(r.read_u8() != 0) } else { Some(true) }
    } else {
        None
    };
    let visible = if flags_hi & PLACE2_HAS_VISIBLE != 0 { Some(r.read_u8() != 0) } else { None };
    let background_color = if flags_hi & PLACE2_OPAQUE_BACKGROUND != 0 { Some(r.read_rgba()) } else { None };

    PlaceTag {
        flags,
        flags_hi,
        depth,
        character_id,
        class_name,
        matrix,
        cxform,
        ratio,
        name,
        clip_depth,
        filters,
        blend_mode,
        cache_as_bitmap,
        visible,
        background_color,
    }
}

/// Decode an `EncodedU32` (little-endian 7-bit groups, high bit = continue).
fn read_encoded_u32(r: &mut Reader) -> u32 {
    let mut out: u32 = 0;
    let mut shift = 0u32;
    for _ in 0..5 {
        let b = r.read_u8();
        out |= u32::from(b & 0x7F) << shift;
        if b & 0x80 == 0 {
            break;
        }
        shift += 7;
    }
    out
}

/// Parse a sequence of tags until End tag. `dict` receives character definitions.
fn parse_tags(r: &mut Reader, dict: &mut HashMap<u16, Rc<Character>>, out: &mut Vec<Tag>, depth: u32) {
    if depth > 8 {
        return;
    }
    loop {
        if r.remaining() < 2 {
            break;
        }
        let header = r.read_u16();
        let code = header >> 6;
        let mut len = (header & 0x3F) as usize;
        if len == 0x3F {
            if r.remaining() < 4 {
                break;
            }
            len = r.read_u32() as usize;
        }
        let data = r.read_bytes(len);
        let mut tr = Reader::new(data);
        match code {
            0 => {
                out.push(Tag::End);
                break;
            }
            1 => out.push(Tag::ShowFrame),
            2 | 22 | 32 | 83 => {
                let version = match code { 2 => 1, 22 => 2, 32 => 3, _ => 4 };
                let id = tr.read_u16();
                let def = parse_define_shape(&mut tr, version, id);
                dict.insert(id, Rc::new(Character::Shape(Rc::new(def))));
            }
            4 => {
                let p = parse_place1(&mut tr);
                out.push(Tag::Place(p));
            }
            5 => {
                let id = tr.read_u16();
                let _name = tr.read_cstr();
                out.push(Tag::RemoveObject { depth: id });
            }
            6 => {
                let id = tr.read_u16();
                let data = tr.read_bytes(tr.remaining()).to_vec();
                dict.insert(id, Rc::new(Character::Bitmap(Rc::new(BitmapDef::Jpeg { id, data, tables: true, alpha: None }))));
            }
            7 => {
                let id = tr.read_u16();
                let def = parse_define_button(&mut tr, id, false);
                dict.insert(id, Rc::new(Character::Button(Rc::new(def))));
            }
            8 => {
                let data = tr.read_bytes(tr.remaining()).to_vec();
                // Stored via a synthetic dictionary-less field; JPEGTables handled at Swf level.
                // We stash it as a placeholder character with id 0 which the Swf loader removes.
                dict.insert(0xFFFE, Rc::new(Character::Bitmap(Rc::new(BitmapDef::Jpeg { id: 0xFFFE, data, tables: true, alpha: None }))));
            }
            9 => {
                let _ = tr.read_rgb();
            }
            10 => {
                let id = tr.read_u16();
                let def = parse_define_font(&mut tr, id);
                dict.insert(id, Rc::new(Character::Font(Arc::new(def))));
            }
            11 | 33 => {
                let id = tr.read_u16();
                let def = parse_define_text(&mut tr, id, code == 33);
                dict.insert(id, Rc::new(Character::Text(Rc::new(def))));
            }
            12 => {
                out.push(Tag::DoAction(Rc::new(data.to_vec())));
            }
            13 | 62 => {
                let (font_id, name, flags, codes) = parse_define_font_info(&mut tr, if code == 62 { 2 } else { 1 });
                if let Some(existing) = dict.get(&font_id) {
                    if let Character::Font(f) = &**existing {
                        let mut nf = (**f).clone();
                        if !name.is_empty() {
                            nf.name = name;
                        }
                        nf.codes = codes;
                        nf.bold = flags & 0x02 != 0;
                        nf.italic = flags & 0x04 != 0;
                        dict.insert(font_id, Rc::new(Character::Font(Arc::new(nf))));
                    }
                }
            }
            14 => {
                let id = tr.read_u16();
                let format = tr.read_u8();
                let n_samples = tr.read_u32();
                let delay = if format & 0xF0 == 0x20 { tr.read_u16() } else { 0 };
                let sdata = tr.read_bytes(tr.remaining()).to_vec();
                dict.insert(id, Rc::new(Character::Sound(Rc::new(SoundDef { id, format, n_samples, delay, data: sdata }))));
            }
            15 => {
                let id = tr.read_u16();
                let info = parse_sound_info(&mut tr);
                out.push(Tag::StartSound { id, info });
            }
            16 => {
                out.push(Tag::StopSound);
            }
            17 => {
                let button_id = tr.read_u16();
                let sounds = parse_button_sounds(&mut tr);
                if let Some(existing) = dict.get(&button_id) {
                    if let Character::Button(b) = &**existing {
                        let mut nb = (**b).clone();
                        // Merge non-zero states (tag 17 defines the button's sounds).
                        if sounds.up.is_some() { nb.sounds.up = sounds.up; }
                        if sounds.over.is_some() { nb.sounds.over = sounds.over; }
                        if sounds.down.is_some() { nb.sounds.down = sounds.down; }
                        if sounds.hit.is_some() { nb.sounds.hit = sounds.hit; }
                        dict.insert(button_id, Rc::new(Character::Button(Rc::new(nb))));
                    }
                }
            }
            18 | 45 => {
                let _mix_format = tr.read_u8();
                let format = tr.read_u8();
                let sample_count = tr.read_u16();
                let delay = if format & 0xF0 == 0x20 && tr.remaining() >= 2 { tr.read_u16() } else { 0 };
                out.push(Tag::SoundStreamHead(SoundStreamHead { format, sample_count, delay }));
            }
            19 => {
                let sdata = tr.read_bytes(tr.remaining()).to_vec();
                out.push(Tag::SoundStreamBlock(Rc::new(sdata)));
            }
            20 => {
                let id = tr.read_u16();
                let format = tr.read_u8();
                let width = tr.read_u16();
                let height = tr.read_u16();
                let data = tr.read_bytes(tr.remaining()).to_vec();
                dict.insert(id, Rc::new(Character::Bitmap(Rc::new(BitmapDef::Lossless { id, format, width, height, data, alpha: false }))));
            }
            21 => {
                let id = tr.read_u16();
                let data = tr.read_bytes(tr.remaining()).to_vec();
                dict.insert(id, Rc::new(Character::Bitmap(Rc::new(BitmapDef::Jpeg { id, data, tables: false, alpha: None }))));
            }
            26 => {
                let p = parse_place2(&mut tr);
                out.push(Tag::Place(p));
            }
            28 => {
                let depth = tr.read_u16();
                out.push(Tag::RemoveObject { depth });
            }
            34 => {
                let id = tr.read_u16();
                let def = parse_define_button(&mut tr, id, true);
                dict.insert(id, Rc::new(Character::Button(Rc::new(def))));
            }
            35 | 90 => {
                let id = tr.read_u16();
                let jpeg_len = tr.read_u32() as usize;
                if code == 90 {
                    let _deblock_param = tr.read_u16();
                }
                let jpeg = tr.read_bytes(jpeg_len).to_vec();
                let alpha_data = if tr.remaining() > 0 {
                    Some(tr.read_bytes(tr.remaining()).to_vec())
                } else {
                    None
                };
                dict.insert(id, Rc::new(Character::Bitmap(Rc::new(BitmapDef::Jpeg { id, data: jpeg, tables: false, alpha: alpha_data }))));
            }
            36 => {
                let id = tr.read_u16();
                let format = tr.read_u8();
                let width = tr.read_u16();
                let height = tr.read_u16();
                let data = tr.read_bytes(tr.remaining()).to_vec();
                dict.insert(id, Rc::new(Character::Bitmap(Rc::new(BitmapDef::Lossless { id, format, width, height, data, alpha: true }))));
            }
            37 => {
                let id = tr.read_u16();
                let def = parse_define_edit_text(&mut tr, id);
                dict.insert(id, Rc::new(Character::EditText(Rc::new(def))));
            }
            39 => {
                let id = tr.read_u16();
                let frame_count = tr.read_u16();
                let mut tags = Vec::new();
                parse_tags(&mut tr, dict, &mut tags, depth + 1);
                dict.insert(id, Rc::new(Character::Sprite(Rc::new(SpriteDef { id, frame_count, tags }))));
            }
            43 => {
                let label = tr.read_cstr();
                out.push(Tag::FrameLabel(label));
            }
            46 | 84 => {
                let id = tr.read_u16();
                let def = parse_define_morph(&mut tr, id, if code == 84 { 2 } else { 1 });
                dict.insert(id, Rc::new(Character::Morph(Rc::new(def))));
            }
            56 => {
                let count = tr.read_u16() as usize;
                let mut assets = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    // An entry needs at least 3 bytes (id + NUL terminator).
                    // Stop at EOF instead of spinning on empty strings for
                    // a count the payload cannot back (see tag 86 below).
                    if tr.remaining() < 3 {
                        break;
                    }
                    let id = tr.read_u16();
                    let name = tr.read_cstr();
                    assets.push((id, name));
                }
                out.push(Tag::ExportAssets(assets));
            }
            65 => {
                let max_recursion = tr.read_u16();
                let timeout_seconds = tr.read_u16();
                out.push(Tag::ScriptLimits { max_recursion, timeout_seconds });
            }
            69 => {
                out.push(Tag::FileAttributes { flags: tr.read_u32() });
            }
            72 => {
                let data = Rc::new(tr.read_bytes(tr.remaining()).to_vec());
                out.push(Tag::DoAbc { flags: 0, name: String::new(), data });
            }
            76 => {
                let count = tr.read_u16() as usize;
                let mut classes = Vec::with_capacity(count.min(4096));
                for _ in 0..count {
                    // As tag 56: an entry needs at least 3 bytes; stop at EOF.
                    if tr.remaining() < 3 {
                        break;
                    }
                    let id = tr.read_u16();
                    let name = tr.read_cstr();
                    classes.push((id, name));
                }
                out.push(Tag::SymbolClass(classes));
            }
            78 => {
                let id = tr.read_u16();
                let rect = tr.read_rect();
                out.push(Tag::ScalingGrid { id, rect });
            }
            86 => {
                // Counts are 28-bit encoded u32s (up to 268M), but each
                // entry needs at least 2 bytes (frame + NUL terminator).
                // Without the remaining() guard, a patched count (Ruffle's
                // timeline/frame_label_count_oom) spins at EOF: read_cstr()
                // returns "" without advancing, allocating a String per
                // iteration until OOM. Stop when the payload is exhausted;
                // well-formed files are unaffected (their count is backed
                // by >= 2 bytes per entry).
                let num_scenes = read_encoded_u32(&mut tr) as usize;
                let mut scenes = Vec::with_capacity(num_scenes.min(1024));
                for _ in 0..num_scenes {
                    if tr.remaining() < 2 {
                        break;
                    }
                    let frame = read_encoded_u32(&mut tr);
                    let label = tr.read_cstr();
                    scenes.push((frame, label));
                }
                let num_labels = read_encoded_u32(&mut tr) as usize;
                let mut frame_labels = Vec::with_capacity(num_labels.min(1024));
                for _ in 0..num_labels {
                    if tr.remaining() < 2 {
                        break;
                    }
                    let frame = read_encoded_u32(&mut tr);
                    let label = tr.read_cstr();
                    frame_labels.push((frame, label));
                }
                out.push(Tag::SceneAndFrameLabelData { scenes, frame_labels });
            }
            87 => {
                let id = tr.read_u16();
                let _reserved = tr.read_u32();
                let data = Rc::new(tr.read_bytes(tr.remaining()).to_vec());
                out.push(Tag::BinaryData { id, data });
            }
            88 => {
                let id = tr.read_u16();
                let name = tr.read_cstr();
                let copyright = tr.read_cstr();
                out.push(Tag::FontName { id, name, copyright });
            }
            91 => {
                let id = tr.read_u16();
                let flags = tr.read_u8();
                let name = tr.read_cstr();
                let data = if flags & 0b100 != 0 {
                    Some(Rc::new(tr.read_bytes(tr.remaining()).to_vec()))
                } else {
                    None
                };
                out.push(Tag::Font4 { id, flags, name, data });
            }
            60 => {
                let id = tr.read_u16();
                let num_frames = tr.read_u16();
                let width = tr.read_u16();
                let height = tr.read_u16();
                let flags = tr.read_u8();
                let codec = tr.read_u8();
                out.push(Tag::VideoStream { id, num_frames, width, height, flags, codec });
            }
            61 => {
                let stream_id = tr.read_u16();
                let frame_num = tr.read_u16();
                let data = Rc::new(tr.read_bytes(tr.remaining()).to_vec());
                out.push(Tag::VideoFrame { stream_id, frame_num, data });
            }
            77 => {
                out.push(Tag::Metadata(tr.read_cstr()));
            }
            82 => {
                let flags = tr.read_u32();
                let name = tr.read_cstr();
                let data = Rc::new(tr.read_bytes(tr.remaining()).to_vec());
                out.push(Tag::DoAbc { flags, name, data });
            }
            74 => {
                let id = tr.read_u16();
                let flags = tr.read_u8();
                let thickness = tr.read_f32();
                let sharpness = tr.read_f32();
                let _reserved = tr.read_u8();
                if let Some(character) = dict.get_mut(&id) {
                    if let Character::EditText(def) = &**character {
                        let mut updated = (**def).clone();
                        updated.advanced_rendering = flags & 0b0100_0000 != 0;
                        updated.grid_fit = (flags >> 3) & 0b11;
                        updated.thickness = thickness;
                        updated.sharpness = sharpness;
                        *character = Rc::new(Character::EditText(Rc::new(updated)));
                    }
                }
            }
            48 | 75 => {
                let id = tr.read_u16();
                let def = parse_define_font2(&mut tr, id, if code == 75 { 20480 } else { 1024 });
                dict.insert(id, Rc::new(Character::Font(Arc::new(def))));
            }
            59 => {
                let id = tr.read_u16();
                let code_bytes = tr.read_bytes(tr.remaining()).to_vec();
                out.push(Tag::InitAction { sprite_id: id, code: Rc::new(code_bytes) });
            }
            70 | 94 => {
                // PlaceObject4 (94) is PlaceObject3 plus trailing AMF metadata;
                // the placement fields parsed here are identical.
                let p = parse_place3(&mut tr);
                out.push(Tag::Place(p));
            }
            _ => {
                // Unknown or uninteresting tag (sounds, metadata, ABC, etc.)
            }
        }
    }
}

/// `io::Write` wrapper that fails instead of growing past `cap` bytes.
/// Bounds decompression of untrusted input (a lying header must not be
/// able to make us allocate gigabytes before erroring).
struct CappedWriter<'a> {
    buf: &'a mut Vec<u8>,
    cap: usize,
}

impl std::io::Write for CappedWriter<'_> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if self.buf.len().saturating_add(data.len()) > self.cap {
            return Err(std::io::Error::new(
                std::io::ErrorKind::Other,
                format!("decompressed size exceeds {} byte cap", self.cap),
            ));
        }
        self.buf.extend_from_slice(data);
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

/// Decompress a ZWS (LZMA) SWF, following Ruffle's `make_lzma_reader`.
/// Layout: 8-byte SWF header (signature, version, uncompressed length),
/// bytes 8..12 compressed length (ignored), bytes 12.. LZMA payload whose
/// header is the standard 5-byte properties + dictionary size, but with
/// the usual 8-byte unpacked-size field omitted (Flash's mangled header).
/// Hence `UnpackedSize::UseProvided(None)` (expect an end-of-payload
/// marker) and `allow_incomplete: true`.
fn decompress_zws(data: &[u8], file_length: u32) -> Result<Vec<u8>, String> {
    if data.len() < 17 {
        return Err(format!(
            "ZWS file too small: {} bytes (need at least 17: header + compressed length + LZMA properties)",
            data.len()
        ));
    }
    // Output cap: honour the declared uncompressed length, but tolerate a
    // lying header with a floor of 128 MiB and a hard ceiling of 256 MiB
    // (Ruffle caps its initial buffer at 128 MiB; real SWFs are far below
    // this, and the corpus maximum is ~3.3 MB).
    let cap = (file_length as usize)
        .saturating_sub(8)
        .max(128 << 20)
        .min(256 << 20);
    let mut out: Vec<u8> = Vec::with_capacity(cap.min(128 << 20));
    let mut capped = CappedWriter { buf: &mut out, cap };
    lzma_rs::lzma_decompress_with_options(
        &mut std::io::BufReader::new(std::io::Cursor::new(&data[12..])),
        &mut capped,
        &lzma_rs::decompress::Options {
            unpacked_size: lzma_rs::decompress::UnpackedSize::UseProvided(None),
            allow_incomplete: true,
            memlimit: None,
        },
    )
    .map_err(|e| format!("LZMA decompression failed: {e}"))?;
    Ok(out)
}

pub fn parse_swf(data: &[u8]) -> Result<Swf, String> {
    if data.len() < 8 {
        return Err("file too small".into());
    }
    let sig = &data[0..3];
    let version = data[3];
    let file_length = u32::from_le_bytes([data[4], data[5], data[6], data[7]]);
    let body: Vec<u8> = match sig {
        b"FWS" => data[8..].to_vec(),
        b"CWS" => miniz_oxide::inflate::decompress_to_vec_zlib(&data[8..])
            .map_err(|e| format!("zlib: {:?}", e))?,
        b"ZWS" => decompress_zws(data, file_length)?,
        _ => return Err("not a SWF file".into()),
    };
    let mut r = Reader::new(&body);
    let frame_size = r.read_rect();
    let frame_rate = r.read_u16();
    let frame_count = r.read_u16();

    let mut dict: HashMap<u16, Rc<Character>> = HashMap::new();
    let mut tags = Vec::new();
    parse_tags(&mut r, &mut dict, &mut tags, 0);

    // Extract background color & JPEGTables (which may appear after DefineBits tags).
    let mut background = 0xFFFF_FFFFu32;
    let mut jpeg_tables: Vec<u8> = Vec::new();
    {
        // Re-scan top-level tag stream for SetBackgroundColor and JPEGTables; this
        // keeps the main pass simple.
        let mut p = r.pos; // unused, we rescan from start of tags
        p = 0;
        let _ = p;
    }
    // The tag stream starts after header; find it again
    let mut hr = Reader::new(&body);
    let _ = hr.read_rect();
    let _ = hr.read_u16();
    let _ = hr.read_u16();
    loop {
        if hr.remaining() < 2 {
            break;
        }
        let header = hr.read_u16();
        let code = header >> 6;
        let mut len = (header & 0x3F) as usize;
        if len == 0x3F {
            if hr.remaining() < 4 {
                break;
            }
            len = hr.read_u32() as usize;
        }
        let tdata = hr.read_bytes(len);
        match code {
            0 => break,
            8 => jpeg_tables = tdata.to_vec(),
            9 => {
                if tdata.len() >= 3 {
                    background = 0xFF00_0000 | ((tdata[0] as u32) << 16) | ((tdata[1] as u32) << 8) | tdata[2] as u32;
                }
            }
            _ => {}
        }
    }
    dict.remove(&0xFFFE);

    Ok(Swf { version, frame_size, frame_rate, frame_count, background, dictionary: dict, tags, jpeg_tables })
}

