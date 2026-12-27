// AVM2 `flash.filters.*` object model.
//
// Quantizing conversions between three representations, mirroring Ruffle
// `core/src/avm2/filters.rs` and the `flash.filters` playerglobal sources:
// * heap filter objects (dynamic props `blurX`, `alpha`, ... set by the
//   constructors in `class_construction_domains.rs`),
// * [`StoredFilter`]: the quantized truth stored on `DisplayObject.filters`
//   (what the filters setter produces and the getter reconstructs from —
//   property reads through `test.filters[i]` observe these quantized
//   values, exactly like Flash round-tripping through the render filter),
// * `crate::swf::Filter`: the render form consumed by the display layer
//   (`SObject.filters` -> `filter_engine`) and by PlaceObject3 parsing.
//
// Quantization rules (Ruffle `avm2_to_*` / `*_to_avm2`):
// blur/angle/distance -> FIXED 16.16 (truncated), strength -> FIXED8
// (clamped 0..255), alpha -> u8 (`(alpha * 255.0) as u8`), quality ->
// passes clamped 0..15, convolution bias/divisor/matrix -> f32,
// displacement scales -> f32, mapPoint -> i32 per axis.

use crate::swf::{
    BevelFilter, BlurFilter, ColorMatrixFilter, ConvolutionFilter, DropShadowFilter, Filter,
    Fixed16, Fixed8, GlowFilter, GradientFilter, GradientRecord,
};

/// Quantized filter state stored on `DisplayObject.filters`.
#[derive(Clone, Debug, PartialEq)]
pub enum StoredFilter {
    /// SWF wire-format filter (also the render form).
    Swf(Filter),
    /// `DisplacementMapFilter` (no SWF record exists for it).
    Displacement {
        map_bitmap: Option<ObjId>,
        map_point: (i32, i32),
        component_x: u32,
        component_y: u32,
        scale_x: f32,
        scale_y: f32,
        mode: String,
        color: u32,
        alpha: u8,
    },
    /// `ShaderFilter` (pass-through record; shader object kept by reference).
    Shader {
        shader: Option<ObjId>,
        left: i32,
        top: i32,
        right: i32,
        bottom: i32,
    },
}

/// FIXED16 (16.16) with truncation + saturation, matching Ruffle's
/// `Fixed16::from_f64`.
#[inline]
fn fx16(v: f64) -> Fixed16 {
    Fixed16::from_bits((v * 65536.0) as i32)
}

/// FIXED8 (8.8) with truncation + saturation, matching Ruffle's
/// `Fixed8::from_f64`.
#[inline]
fn fx8(v: f64) -> Fixed8 {
    Fixed8::from_bits((v * 256.0) as i16)
}

#[inline]
fn alpha_byte(alpha: f64) -> u8 {
    (alpha * 255.0) as u8
}

#[inline]
fn with_alpha(rgb: u32, alpha: f64) -> u32 {
    ((alpha_byte(alpha) as u32) << 24) | (rgb & 0x00FF_FFFF)
}

#[inline]
fn color_rgb(argb: u32) -> u32 {
    argb & 0x00FF_FFFF
}

#[inline]
fn color_alpha_f64(argb: u32) -> f64 {
    f64::from((argb >> 24) & 0xFF) / 255.0
}

impl Avm2 {
    // ------------------------------------------------------------------
    // Heap filter object property readers (missing/Null -> class default)
    // ------------------------------------------------------------------

    fn filter_num(&self, id: ObjId, name: &str, default: f64) -> f64 {
        self.heap
            .lookup(id, name)
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
            .map(|v| v.as_number())
            .unwrap_or(default)
    }

    fn filter_int(&self, id: ObjId, name: &str, default: i64) -> i64 {
        self.heap
            .lookup(id, name)
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
            .map(|v| i64::from(v.as_int32()))
            .unwrap_or(default)
    }

    fn filter_u32(&self, id: ObjId, name: &str, default: u32) -> u32 {
        self.heap
            .lookup(id, name)
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
            .map(|v| v.as_uint32())
            .unwrap_or(default)
    }

    fn filter_bool(&self, id: ObjId, name: &str, default: bool) -> bool {
        self.heap
            .lookup(id, name)
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
            .map(|v| v.as_bool())
            .unwrap_or(default)
    }

    fn filter_str(&self, id: ObjId, name: &str) -> Option<String> {
        self.heap
            .lookup(id, name)
            .filter(|v| !matches!(v, Value::Undefined | Value::Null))
            .map(|v| self.value_to_string(&v))
    }

    /// Array object stored under `name`, if any.
    fn filter_array(&self, id: ObjId, name: &str) -> Option<ObjId> {
        match self.heap.lookup(id, name) {
            Some(Value::Object(a)) if self.heap.get(a).map(|o| o.is_array).unwrap_or(false) => {
                Some(a)
            }
            _ => None,
        }
    }

    // ------------------------------------------------------------------
    // Gradient records (Ruffle get_gradient_colors, hole semantics):
    // min(colors, ratios) entries; holes in colors/ratios read as 0;
    // alphas holes inside the array read 0.0, missing past its length
    // default to 1.0.
    // ------------------------------------------------------------------

    fn filter_gradient_records(&self, id: ObjId) -> Vec<GradientRecord> {
        let (Some(colors), Some(alphas), Some(ratios)) = (
            self.filter_array(id, "colors"),
            self.filter_array(id, "alphas"),
            self.filter_array(id, "ratios"),
        ) else {
            return Vec::new();
        };
        let colors_len = self.array_length_of(colors);
        let alphas_len = self.array_length_of(alphas);
        let ratios_len = self.array_length_of(ratios);
        let n = colors_len.min(ratios_len);
        let mut out = Vec::with_capacity(n);
        for i in 0..n {
            let rgb = self
                .heap
                .lookup(colors, &i.to_string())
                .map(|v| v.as_uint32())
                .unwrap_or(0)
                & 0x00FF_FFFF;
            let alpha = match self.heap.lookup(alphas, &i.to_string()) {
                Some(v) => v.as_number() as f32,
                // Hole within the array: 0.0. Past its length: 1.0.
                None if i < alphas_len => 0.0,
                None => 1.0,
            };
            let alpha = alpha.clamp(0.0, 1.0);
            let ratio = self
                .heap
                .lookup(ratios, &i.to_string())
                .map(|v| v.as_int32())
                .unwrap_or(0)
                .clamp(0, 255) as u8;
            out.push(GradientRecord {
                ratio,
                color: ((f64::from(alpha) * 255.0) as u32 & 0xFF) << 24 | rgb,
            });
        }
        out
    }

    // ------------------------------------------------------------------
    // Heap filter object -> quantized stored form (Ruffle avm2_to_*)
    // ------------------------------------------------------------------

    /// Convert a flash.filters.* object to its quantized stored form.
    /// `Ok(None)` means the object is not a filter record (caller reports
    /// ArgumentError #2005); `Err` is a property validation error such as
    /// DisplacementMapFilter's Error #2008.
    pub fn avm2_filter_to_stored(
        &mut self,
        id: ObjId,
    ) -> Result<Option<StoredFilter>, Avm2Error> {
        let Some(kind) = self.filter_kind_name(id) else {
            return Ok(None);
        };
        let offset = 0usize;
        let stored = match kind {
            "BlurFilter" => {
                let flags = ((self.filter_int(id, "quality", 1).clamp(0, 15) as u8) << 3)
                    & (crate::swf::filter_flags::PASSES << crate::swf::filter_flags::BLUR_PASSES_SHIFT);
                StoredFilter::Swf(Filter::Blur(Box::new(BlurFilter {
                    blur_x: fx16(self.filter_num(id, "blurX", 4.0).max(0.0)),
                    blur_y: fx16(self.filter_num(id, "blurY", 4.0).max(0.0)),
                    flags,
                })))
            }
            "GlowFilter" => {
                let mut flags = crate::swf::filter_flags::COMPOSITE_SOURCE;
                if self.filter_bool(id, "inner", false) {
                    flags |= crate::swf::filter_flags::INNER_SHADOW;
                }
                if self.filter_bool(id, "knockout", false) {
                    flags |= crate::swf::filter_flags::KNOCKOUT;
                }
                flags |= (self.filter_int(id, "quality", 1).clamp(0, 15) as u8)
                    & crate::swf::filter_flags::PASSES;
                StoredFilter::Swf(Filter::Glow(Box::new(GlowFilter {
                    color: with_alpha(
                        self.filter_u32(id, "color", 0xFF0000),
                        self.filter_num(id, "alpha", 1.0),
                    ),
                    blur_x: fx16(self.filter_num(id, "blurX", 6.0).max(0.0)),
                    blur_y: fx16(self.filter_num(id, "blurY", 6.0).max(0.0)),
                    strength: fx8(self.filter_num(id, "strength", 2.0).clamp(0.0, 255.0)),
                    flags,
                })))
            }
            "DropShadowFilter" => {
                let mut flags = 0u8;
                if !self.filter_bool(id, "hideObject", false) {
                    flags |= crate::swf::filter_flags::COMPOSITE_SOURCE;
                }
                if self.filter_bool(id, "inner", false) {
                    flags |= crate::swf::filter_flags::INNER_SHADOW;
                }
                if self.filter_bool(id, "knockout", false) {
                    flags |= crate::swf::filter_flags::KNOCKOUT;
                }
                flags |= (self.filter_int(id, "quality", 1).clamp(0, 15) as u8)
                    & crate::swf::filter_flags::PASSES;
                StoredFilter::Swf(Filter::DropShadow(Box::new(DropShadowFilter {
                    color: with_alpha(
                        self.filter_u32(id, "color", 0),
                        self.filter_num(id, "alpha", 1.0),
                    ),
                    blur_x: fx16(self.filter_num(id, "blurX", 4.0).max(0.0)),
                    blur_y: fx16(self.filter_num(id, "blurY", 4.0).max(0.0)),
                    angle: fx16(self.filter_num(id, "angle", 45.0).to_radians()),
                    distance: fx16(self.filter_num(id, "distance", 4.0)),
                    strength: fx8(self.filter_num(id, "strength", 1.0).clamp(0.0, 255.0)),
                    flags,
                })))
            }
            "BevelFilter" | "GradientBevelFilter" | "GradientGlowFilter" => {
                let is_bevel = kind == "BevelFilter";
                let ftype = self.filter_str(id, "type").unwrap_or_default();
                let mut flags = crate::swf::filter_flags::COMPOSITE_SOURCE;
                if ftype == "inner" {
                    flags |= crate::swf::filter_flags::INNER_SHADOW;
                } else if ftype != "outer" {
                    flags |= crate::swf::filter_flags::ON_TOP;
                }
                if self.filter_bool(id, "knockout", false) {
                    flags |= crate::swf::filter_flags::KNOCKOUT;
                }
                flags |= (self.filter_int(id, "quality", 1).clamp(0, 15) as u8)
                    & crate::swf::filter_flags::PASSES4;
                let blur_x = fx16(self.filter_num(id, "blurX", 4.0).max(0.0));
                let blur_y = fx16(self.filter_num(id, "blurY", 4.0).max(0.0));
                let angle = fx16(self.filter_num(id, "angle", 45.0).to_radians());
                let distance = fx16(self.filter_num(id, "distance", 4.0));
                let strength = fx8(self.filter_num(id, "strength", 1.0).clamp(0.0, 255.0));
                if is_bevel {
                    StoredFilter::Swf(Filter::Bevel(Box::new(BevelFilter {
                        highlight_color: with_alpha(
                            self.filter_u32(id, "highlightColor", 0xFFFFFF),
                            self.filter_num(id, "highlightAlpha", 1.0),
                        ),
                        shadow_color: with_alpha(
                            self.filter_u32(id, "shadowColor", 0),
                            self.filter_num(id, "shadowAlpha", 1.0),
                        ),
                        blur_x,
                        blur_y,
                        angle,
                        distance,
                        strength,
                        flags,
                    })))
                } else {
                    let colors = self.filter_gradient_records(id);
                    let gf = GradientFilter {
                        colors,
                        blur_x,
                        blur_y,
                        angle,
                        distance,
                        strength,
                        flags,
                    };
                    if kind == "GradientGlowFilter" {
                        StoredFilter::Swf(Filter::GradientGlow(Box::new(gf)))
                    } else {
                        StoredFilter::Swf(Filter::GradientBevel(Box::new(gf)))
                    }
                }
            }
            "ConvolutionFilter" => {
                let matrix_x = self.filter_u32(id, "matrixX", 0).min(255);
                let matrix_y = self.filter_u32(id, "matrixY", 0).min(255);
                let mut matrix = Vec::new();
                if let Some(arr) = self.filter_array(id, "matrix") {
                    let len = self.array_length_of(arr);
                    for i in 0..len {
                        // Holes read as Undefined -> NaN, matching Ruffle.
                        let v = self.array_get(arr, i);
                        matrix.push(v.as_number() as f32);
                    }
                }
                matrix.resize((matrix_x * matrix_y) as usize, 0.0f32);
                let mut flags = 0u8;
                if self.filter_bool(id, "clamp", true) {
                    flags |= crate::swf::filter_flags::CLAMP;
                }
                if self.filter_bool(id, "preserveAlpha", true) {
                    flags |= crate::swf::filter_flags::PRESERVE_ALPHA;
                }
                StoredFilter::Swf(Filter::Convolution(Box::new(ConvolutionFilter {
                    num_matrix_cols: matrix_x as u8,
                    num_matrix_rows: matrix_y as u8,
                    matrix,
                    divisor: self.filter_num(id, "divisor", 1.0) as f32,
                    bias: self.filter_num(id, "bias", 0.0) as f32,
                    default_color: with_alpha(
                        self.filter_u32(id, "color", 0),
                        self.filter_num(id, "alpha", 0.0),
                    ),
                    flags,
                })))
            }
            "ColorMatrixFilter" => {
                let mut matrix = [0.0f32; 20];
                if let Some(arr) = self.filter_array(id, "matrix") {
                    let len = self.array_length_of(arr).min(20);
                    for i in 0..len {
                        // Holes default to 0 (Ruffle avm2_to_color_matrix_filter).
                        let v = self
                            .heap
                            .lookup(arr, &i.to_string())
                            .map(|v| v.as_number())
                            .unwrap_or(0.0);
                        matrix[i] = v as f32;
                    }
                }
                StoredFilter::Swf(Filter::ColorMatrix(Box::new(ColorMatrixFilter { matrix })))
            }
            "DisplacementMapFilter" => {
                let mode = self.filter_str(id, "mode").unwrap_or_else(|| "wrap".to_string());
                if !matches!(mode.as_str(), "clamp" | "ignore" | "color" | "wrap") {
                    let err = self.display_err_message(
                        "ArgumentError",
                        "Error #2008: Parameter mode must be one of the accepted values.",
                        2008,
                        offset,
                    );
                    return Err(err);
                }
                let map_bitmap = match self.heap.lookup(id, "mapBitmap") {
                    Some(Value::Object(b)) if self.heap.get(b).map(|o| o.bitmap_data.is_some()).unwrap_or(false) => Some(b),
                    _ => None,
                };
                let map_point = match self.heap.lookup(id, "mapPoint") {
                    Some(Value::Object(p)) => (
                        self.heap.lookup(p, "x").map(|v| v.as_int32()).unwrap_or(0),
                        self.heap.lookup(p, "y").map(|v| v.as_int32()).unwrap_or(0),
                    ),
                    _ => (0, 0),
                };
                StoredFilter::Displacement {
                    map_bitmap,
                    map_point,
                    component_x: self.filter_u32(id, "componentX", 0),
                    component_y: self.filter_u32(id, "componentY", 0),
                    scale_x: self.filter_num(id, "scaleX", 0.0) as f32,
                    scale_y: self.filter_num(id, "scaleY", 0.0) as f32,
                    mode,
                    color: self.filter_u32(id, "color", 0),
                    alpha: alpha_byte(self.filter_num(id, "alpha", 0.0)),
                }
            }
            "ShaderFilter" => {
                let ext = |name: &str| self.filter_int(id, name, 0) as i32;
                StoredFilter::Shader {
                    shader: match self.heap.lookup(id, "shader") {
                        Some(Value::Object(s)) => Some(s),
                        _ => None,
                    },
                    left: ext("leftExtension"),
                    top: ext("topExtension"),
                    right: ext("rightExtension"),
                    bottom: ext("bottomExtension"),
                }
            }
            _ => return Ok(None),
        };
        Ok(Some(stored))
    }

    // ------------------------------------------------------------------
    // Quantized stored form -> fresh heap filter object (Ruffle *_to_avm2)
    // ------------------------------------------------------------------

    fn new_filter_obj(&mut self, class: &str) -> Option<ObjId> {
        let proto = self.class_proto_obj(class)?;
        Some(self.heap.allocate(ScriptObject {
            prototype: Some(proto),
            ..Default::default()
        }))
    }

    fn set_num_prop(&mut self, id: ObjId, name: &str, v: f64) {
        self.heap.set_prop(id, Rc::from(name), Value::Number(v));
    }

    fn set_bool_prop(&mut self, id: ObjId, name: &str, v: bool) {
        self.heap.set_prop(id, Rc::from(name), Value::Bool(v));
    }

    fn set_str_prop(&mut self, id: ObjId, name: &str, v: &str) {
        self.heap
            .set_prop(id, Rc::from(name), Value::String(Rc::from(v)));
    }

    fn new_number_array(&mut self, values: Vec<f64>) -> Value {
        self.new_array_with(values.into_iter().map(Value::Number).collect(), None)
    }

    /// Rebuild a fresh filter object with the quantized stored values.
    pub fn stored_to_avm2_filter(&mut self, f: &StoredFilter) -> Option<ObjId> {
        match f {
            StoredFilter::Swf(Filter::Blur(b)) => {
                let id = self.new_filter_obj("BlurFilter")?;
                self.set_num_prop(id, "blurX", b.blur_x.to_f64());
                self.set_num_prop(id, "blurY", b.blur_y.to_f64());
                self.set_num_prop(id, "quality", f64::from(b.num_passes()));
                Some(id)
            }
            StoredFilter::Swf(Filter::Glow(g)) => {
                let id = self.new_filter_obj("GlowFilter")?;
                self.set_num_prop(id, "color", f64::from(color_rgb(g.color)));
                self.set_num_prop(id, "alpha", color_alpha_f64(g.color));
                self.set_num_prop(id, "blurX", g.blur_x.to_f64());
                self.set_num_prop(id, "blurY", g.blur_y.to_f64());
                self.set_num_prop(id, "strength", g.strength.to_f64());
                self.set_num_prop(id, "quality", f64::from(g.num_passes()));
                self.set_bool_prop(id, "inner", g.is_inner());
                self.set_bool_prop(id, "knockout", g.is_knockout());
                Some(id)
            }
            StoredFilter::Swf(Filter::DropShadow(d)) => {
                let id = self.new_filter_obj("DropShadowFilter")?;
                self.set_num_prop(id, "distance", d.distance.to_f64());
                self.set_num_prop(id, "angle", d.angle.to_f64().to_degrees());
                self.set_num_prop(id, "color", f64::from(color_rgb(d.color)));
                self.set_num_prop(id, "alpha", color_alpha_f64(d.color));
                self.set_num_prop(id, "blurX", d.blur_x.to_f64());
                self.set_num_prop(id, "blurY", d.blur_y.to_f64());
                self.set_num_prop(id, "strength", d.strength.to_f64());
                self.set_num_prop(id, "quality", f64::from(d.num_passes()));
                self.set_bool_prop(id, "inner", d.is_inner());
                self.set_bool_prop(id, "knockout", d.is_knockout());
                self.set_bool_prop(id, "hideObject", d.hide_object());
                Some(id)
            }
            StoredFilter::Swf(Filter::Bevel(b)) => {
                let id = self.new_filter_obj("BevelFilter")?;
                self.set_num_prop(id, "distance", b.distance.to_f64());
                self.set_num_prop(id, "angle", b.angle.to_f64().to_degrees());
                self.set_num_prop(id, "highlightColor", f64::from(color_rgb(b.highlight_color)));
                self.set_num_prop(id, "highlightAlpha", color_alpha_f64(b.highlight_color));
                self.set_num_prop(id, "shadowColor", f64::from(color_rgb(b.shadow_color)));
                self.set_num_prop(id, "shadowAlpha", color_alpha_f64(b.shadow_color));
                self.set_num_prop(id, "blurX", b.blur_x.to_f64());
                self.set_num_prop(id, "blurY", b.blur_y.to_f64());
                self.set_num_prop(id, "strength", b.strength.to_f64());
                self.set_num_prop(id, "quality", f64::from(b.num_passes()));
                let ftype = if b.is_on_top() {
                    "full"
                } else if b.is_inner() {
                    "inner"
                } else {
                    "outer"
                };
                self.set_str_prop(id, "type", ftype);
                self.set_bool_prop(id, "knockout", b.is_knockout());
                Some(id)
            }
            StoredFilter::Swf(Filter::GradientGlow(g)) => {
                self.rebuild_gradient_filter(g, "GradientGlowFilter")
            }
            StoredFilter::Swf(Filter::GradientBevel(g)) => {
                self.rebuild_gradient_filter(g, "GradientBevelFilter")
            }
            StoredFilter::Swf(Filter::Convolution(c)) => {
                let id = self.new_filter_obj("ConvolutionFilter")?;
                self.set_num_prop(id, "matrixX", f64::from(c.num_matrix_cols));
                self.set_num_prop(id, "matrixY", f64::from(c.num_matrix_rows));
                let matrix = self.new_number_array(
                    c.matrix.iter().map(|&v| f64::from(v)).collect::<Vec<_>>(),
                );
                self.heap.set_prop(id, Rc::from("matrix"), matrix);
                self.set_num_prop(id, "divisor", f64::from(c.divisor));
                self.set_num_prop(id, "bias", f64::from(c.bias));
                self.set_num_prop(id, "color", f64::from(color_rgb(c.default_color)));
                self.set_num_prop(id, "alpha", color_alpha_f64(c.default_color));
                self.set_bool_prop(id, "clamp", c.is_clamped());
                self.set_bool_prop(id, "preserveAlpha", c.is_preserve_alpha());
                Some(id)
            }
            StoredFilter::Swf(Filter::ColorMatrix(c)) => {
                let id = self.new_filter_obj("ColorMatrixFilter")?;
                let matrix = self
                    .new_number_array(c.matrix.iter().map(|&v| f64::from(v)).collect());
                self.heap.set_prop(id, Rc::from("matrix"), matrix);
                Some(id)
            }
            StoredFilter::Displacement {
                map_bitmap,
                map_point,
                component_x,
                component_y,
                scale_x,
                scale_y,
                mode,
                color,
                alpha,
            } => {
                let id = self.new_filter_obj("DisplacementMapFilter")?;
                let map = match map_bitmap {
                    Some(b) => Value::Object(*b),
                    None => Value::Null,
                };
                self.heap.set_prop(id, Rc::from("mapBitmap"), map);
                let pt = self.new_point_value(f64::from(map_point.0), f64::from(map_point.1));
                self.heap.set_prop(id, Rc::from("mapPoint"), pt);
                self.set_num_prop(id, "componentX", f64::from(*component_x));
                self.set_num_prop(id, "componentY", f64::from(*component_y));
                self.set_num_prop(id, "scaleX", f64::from(*scale_x));
                self.set_num_prop(id, "scaleY", f64::from(*scale_y));
                self.set_str_prop(id, "mode", mode);
                self.set_num_prop(id, "color", f64::from(color_rgb(*color)));
                self.set_num_prop(id, "alpha", f64::from(*alpha) / 255.0);
                Some(id)
            }
            StoredFilter::Shader {
                shader,
                left,
                top,
                right,
                bottom,
            } => {
                let id = self.new_filter_obj("ShaderFilter")?;
                let s = match shader {
                    Some(s) => Value::Object(*s),
                    None => Value::Null,
                };
                self.heap.set_prop(id, Rc::from("shader"), s);
                self.set_num_prop(id, "leftExtension", f64::from(*left));
                self.set_num_prop(id, "topExtension", f64::from(*top));
                self.set_num_prop(id, "rightExtension", f64::from(*right));
                self.set_num_prop(id, "bottomExtension", f64::from(*bottom));
                Some(id)
            }
        }
    }

    fn rebuild_gradient_filter(&mut self, g: &GradientFilter, class: &str) -> Option<ObjId> {
        let id = self.new_filter_obj(class)?;
        self.set_num_prop(id, "distance", g.distance.to_f64());
        self.set_num_prop(id, "angle", g.angle.to_f64().to_degrees());
        let colors: Vec<Value> = g
            .colors
            .iter()
            .map(|r| Value::Number(f64::from(color_rgb(r.color))))
            .collect();
        let alphas: Vec<Value> = g
            .colors
            .iter()
            .map(|r| Value::Number(color_alpha_f64(r.color)))
            .collect();
        let ratios: Vec<Value> = g
            .colors
            .iter()
            .map(|r| Value::Number(f64::from(r.ratio)))
            .collect();
        let colors = self.new_array_with(colors, None);
        let alphas = self.new_array_with(alphas, None);
        let ratios = self.new_array_with(ratios, None);
        self.heap.set_prop(id, Rc::from("colors"), colors);
        self.heap.set_prop(id, Rc::from("alphas"), alphas);
        self.heap.set_prop(id, Rc::from("ratios"), ratios);
        self.set_num_prop(id, "blurX", g.blur_x.to_f64());
        self.set_num_prop(id, "blurY", g.blur_y.to_f64());
        self.set_num_prop(id, "strength", g.strength.to_f64());
        self.set_num_prop(id, "quality", f64::from(g.num_passes()));
        let ftype = if g.is_on_top() {
            "full"
        } else if g.is_inner() {
            "inner"
        } else {
            "outer"
        };
        self.set_str_prop(id, "type", ftype);
        self.set_bool_prop(id, "knockout", g.is_knockout());
        Some(id)
    }

    // ------------------------------------------------------------------
    // Render form (crate::swf::Filter) <-> stored form
    // ------------------------------------------------------------------

    /// The renderable filter list for the display layer (`SObject.filters`).
    /// Displacement/Shader records have no SWF render form yet and are
    /// skipped.
    pub fn stored_render_list(stored: &[StoredFilter]) -> Vec<Filter> {
        stored
            .iter()
            .filter_map(|f| match f {
                StoredFilter::Swf(f) => Some(f.clone()),
                _ => None,
            })
            .collect()
    }

    // ------------------------------------------------------------------
    // Timeline placement filters (SWF PlaceObject3) -> AVM2 objects
    // ------------------------------------------------------------------

    /// Register `DisplayList` SObject filters (from PlaceObject3) so
    /// timeline-placed objects expose them through `filters` before script
    /// code runs. Called once by the Player before root instantiation.
    pub fn register_placement_filters(&mut self, map: std::collections::HashMap<usize, Vec<Filter>>) {
        for (so, filters) in &map {
            if let Some(&obj) = self.timeline_objs.get(so) {
                let f = filters.clone();
                self.set_timeline_filters(obj, f);
            }
        }
        self.placement_filters = map;
    }

    /// Mirror SObject filters into an AVM2 timeline object's `filters`
    /// (no-op once script code assigned its own filter list).
    pub fn set_timeline_filters(&mut self, obj: ObjId, filters: Vec<Filter>) {
        let assigned = self.heap.display_object(obj)
            .map(|d| d.filters_assigned)
            .unwrap_or(false);
        if assigned {
            return;
        }
        if let Some(d) = self.heap.display_object_mut(obj) {
            d.filters = filters.into_iter().map(StoredFilter::Swf).collect();
        }
    }

    /// Called by the Player when a timeline object is created: applies any
    /// registered placement filters for its SObject slot.
    pub fn apply_placement_filters(&mut self, obj: ObjId, so_id: usize) {
        if let Some(f) = self.placement_filters.get(&so_id).cloned() {
            self.set_timeline_filters(obj, f);
        }
    }

    /// Drain filter lists assigned from script code that must be pushed to
    /// the display layer's SObjects (render path). Only timeline-placed
    /// objects have an SObject backing.
    pub fn take_filter_updates(&mut self) -> Vec<(usize, Vec<Filter>)> {
        let updates = std::mem::take(&mut self.pending_filter_updates);
        updates
            .into_iter()
            .filter_map(|(obj, f)| {
                let so = self.timeline_so_of.get(&obj).copied()?;
                Some((so, f))
            })
            .collect()
    }
}
