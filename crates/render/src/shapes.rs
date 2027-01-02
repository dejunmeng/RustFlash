//! Shape / text / morph / button edge generation (port of the C#
//! `ShapeParser`, `TextParser`, `RColor`, `BitmapCore` building parts).

use crate::bitmap::BitmapData;
use crate::geom::{fmul, ColorTransform, Curve, Matrix, SPoint, SRect, STransform, FIXED_1};
use crate::stroker::Stroker;
use crate::swf::{
    ButtonDef, Character, EdgeRec, EditTextDef, FillStyle, FontDef, LineStyle, MorphDef, MorphFill, ShapeDef,
    ShapeRecord, StyleRec, TextDef,
};
use crate::textedit::EditState;
use std::collections::HashMap;
use std::rc::Rc;

pub const FILL_EVEN_ODD: u8 = 0;
pub const FILL_WINDING: u8 = 1;
pub const FILL_EDGE: u8 = 2;

#[derive(Clone, Copy, Debug)]
pub struct SRgb {
    pub r: u8,
    pub g: u8,
    pub b: u8,
    pub a: u8,
}

impl SRgb {
    pub fn from_argb(argb: u32) -> Self {
        Self {
            r: ((argb >> 16) & 0xFF) as u8,
            g: ((argb >> 8) & 0xFF) as u8,
            b: (argb & 0xFF) as u8,
            a: ((argb >> 24) & 0xFF) as u8,
        }
    }
}

pub struct GradInfo {
    pub grad_style: u8,
    pub inv_mat: Matrix,
    /// 257-entry premultiplied color ramp
    pub ramp: Vec<SRgb>,
}

impl GradInfo {
    pub fn build(grad_style: u8, inv_mat: Matrix, src_ramp: &[(u8, u32)]) -> Self {
        let mut ramp: Vec<SRgb> = Vec::with_capacity(257);
        if src_ramp.is_empty() {
            ramp.resize(257, SRgb { r: 0, g: 0, b: 0, a: 0 });
            return Self { grad_style, inv_mat, ramp };
        }
        let mut c1 = SRgb::from_argb(src_ramp[0].1);
        let mut c2 = c1;
        let mut cr1: i32 = 0;
        let mut cr2: i32 = src_ramp[0].0 as i32;
        let mut ci = 1usize;
        for i in 0..=256i32 {
            if i > cr2 {
                cr1 = cr2;
                c1 = c2;
                if ci < src_ramp.len() {
                    cr2 = src_ramp[ci].0 as i32;
                    c2 = SRgb::from_argb(src_ramp[ci].1);
                    ci += 1;
                } else {
                    cr2 = 256;
                }
            }
            let w1 = cr2 - i;
            let w2 = i - cr1;
            let wt = w1 + w2;
            let mut c;
            if wt > 0 {
                c = SRgb {
                    a: ((w1 * c1.a as i32 + w2 * c2.a as i32) / wt) as u8,
                    r: ((w1 * c1.r as i32 + w2 * c2.r as i32) / wt) as u8,
                    g: ((w1 * c1.g as i32 + w2 * c2.g as i32) / wt) as u8,
                    b: ((w1 * c1.b as i32 + w2 * c2.b as i32) / wt) as u8,
                };
            } else {
                c = c1;
            }
            // Premultiply the RGB value
            let a = c.a as i32;
            if a < 255 {
                if a == 0 {
                    c.r = 0;
                    c.g = 0;
                    c.b = 0;
                } else {
                    let a = a + 1;
                    c.r = ((c.r as i32 * a) >> 8) as u8;
                    c.g = ((c.g as i32 * a) >> 8) as u8;
                    c.b = ((c.b as i32 * a) >> 8) as u8;
                }
            }
            ramp.push(c);
        }
        Self { grad_style, inv_mat, ramp }
    }
}

pub struct BmInfo {
    pub bits_style: u8,
    pub inv_mat: Matrix,
    pub bitmap: Rc<BitmapData>,
}

impl BmInfo {
    /// 返回 (打包的 R/B, G, 原始 alpha)。透明 PNG 与 DefineBitsLossless2 依赖 alpha。
    #[inline]
    pub fn get_pixel_alpha(&self, x: i32, y: i32) -> (u32, u32, u8) {
        let bm = &self.bitmap;
        let w = bm.width as i32;
        let h = bm.height as i32;
        if w <= 0 || h <= 0 {
            return (0, 0, 0);
        }
        let clip = self.bits_style == 0x41 || self.bits_style == 0x43;
        let (px, py) = if clip {
            (x.clamp(0, w - 1) as usize, y.clamp(0, h - 1) as usize)
        } else {
            (x.rem_euclid(w) as usize, y.rem_euclid(h) as usize)
        };
        let argb = bm.pixels[py * bm.width + px];
        let a = ((argb >> 24) & 0xFF) as u8;
        let r = (argb >> 16) & 0xFF;
        let g = (argb >> 8) & 0xFF;
        let b = argb & 0xFF;
        ((r << 16) | b, g, a)
    }

    #[inline]
    pub fn get_pixel(&self, x: i32, y: i32) -> (u32, u32) {
        let (p1, p2, _) = self.get_pixel_alpha(x, y);
        (p1, p2)
    }
}

#[derive(Clone)]
pub struct ColorDef {
    pub argb: u32,
    pub color_type: u8,
    pub transparent: bool,
    pub sa: u8,
    pub pat1: u32,
    pub pat2: u32,
    pub order: u32,
    pub grad: Option<Rc<GradInfo>>,
    pub bm: Option<Rc<BmInfo>>,
}

impl ColorDef {
    pub fn solid(argb: u32, order: u32) -> Self {
        let alpha = (argb >> 24) as u8;
        let red = ((argb >> 16) & 0xFF) as u32;
        let green = ((argb >> 8) & 0xFF) as u32;
        let blue = (argb & 0xFF) as u32;
        let sa = 255u8.wrapping_sub(alpha);
        let (pr, pg, pb, transparent) = if alpha < 255 {
            let a = alpha as u32 + 1;
            (((a * red) >> 8) & 0xFF, ((a * green) >> 8) & 0xFF, ((a * blue) >> 8) & 0xFF, true)
        } else {
            (red, green, blue, false)
        };
        let pat1 = (pr << 16) | pb;
        let pat2 = pg;
        Self { argb, color_type: 0, transparent, sa, pat1, pat2, order, grad: None, bm: None }
    }
    pub fn clip_color(order: u32) -> Self {
        Self {
            argb: 0,
            color_type: 3,
            transparent: true,
            sa: 255,
            pat1: 0,
            pat2: 0,
            order,
            grad: None,
            bm: None,
        }
    }
    #[inline]
    pub fn calc_color(&self, x: i32, y: i32) -> (u32, u32) {
        match self.color_type {
            0 => (self.pat1, self.pat2),
            1 => {
                if let Some(g) = &self.grad {
                    let mut pt = SPoint::new(x.wrapping_shl(8), y.wrapping_shl(8));
                    pt = g.inv_mat.transform_point(pt);
                    let mut intensity: i32;
                    if g.grad_style == 16 {
                        intensity = (pt.x >> 15) + 128;
                    } else {
                        intensity = pt.length() >> 14;
                    }
                    if intensity > 256 {
                        intensity = 256;
                    } else if intensity < 0 {
                        intensity = 0;
                    }
                    let a = g.ramp[intensity as usize];
                    return (((a.r as u32) << 16) | a.b as u32, a.g as u32);
                }
                (0, 0)
            }
            2 => {
                if let Some(b) = &self.bm {
                    let mut pt = SPoint::new(x.wrapping_shl(16), y.wrapping_shl(16));
                    pt = b.inv_mat.transform_point(pt);
                    return b.get_pixel(pt.x >> 16, pt.y >> 16);
                }
                (0, 0)
            }
            _ => (0, 0),
        }
    }
}

#[derive(Clone, Copy, Debug)]
pub struct EdgeDef {
    pub a1: SPoint,
    pub ctrl: SPoint,
    pub a2: SPoint,
    pub is_line: bool,
    pub fill_rule: u8,
    pub dir: i8,
    pub color1: Option<usize>,
    pub color2: Option<usize>,
    /// Identifier of the source path contour (fill path or stroke). The
    /// rasterizer ignores it; the GPU path builder uses it to keep contours
    /// separate instead of guessing connectivity from shared endpoints.
    pub contour: u32,
    /// True for edges emitted by the stroker (stroke outline polygons).
    pub is_stroke: bool,
}

/// One directed segment of a stroke outline polygon (hi-res device coords),
/// including horizontal segments that the scanline rasterizer drops.
#[derive(Clone, Copy)]
pub struct OutlineSeg {
    pub s: SPoint,
    pub ctrl: SPoint,
    pub e: SPoint,
    pub is_line: bool,
}

/// Complete outline polygon of a single stroke (one begin_stroke..end_stroke).
#[derive(Clone)]
pub struct StrokeOutline {
    pub color: Option<usize>,
    pub segs: Vec<OutlineSeg>,
}

impl EdgeDef {
    #[inline]
    pub fn curve(&self) -> Curve {
        Curve { anchor1: self.a1, control: self.ctrl, anchor2: self.a2, is_line: self.is_line }
    }
}

#[derive(Clone)]
pub struct ObjectCache {
    /// 是否为文本缓存（CPU 绘制时单独以更高倍率超采样后合成）。
    pub is_text: bool,
    pub edges: Vec<EdgeDef>,
    pub colors: Vec<ColorDef>,
    /// Complete stroke outline polygons (horizontal segments included), used
    /// by the GPU renderer to tessellate strokes without reconstructing them
    /// from the scanline edge list.
    pub strokes: Vec<StrokeOutline>,
    /// Optional `(xmin, ymin, xmax, ymax)` clip in this cache's coordinate
    /// units. Currently
    /// used for custom text so the complete glyph layout can be rendered while
    /// the final pixels are restricted to the component viewport.
    pub clip_rect: Option<(f32, f32, f32, f32)>,
    order: u32,
    next_contour: u32,
}

impl ObjectCache {
    pub fn new() -> Self {
        Self {
            is_text: false,
            edges: Vec::new(),
            colors: Vec::new(),
            strokes: Vec::new(),
            clip_rect: None,
            order: 0,
            next_contour: 0,
        }
    }
    #[inline]
    pub fn next_order(&mut self) -> u32 {
        self.order = self.order.wrapping_add(1);
        self.order
    }
    #[inline]
    pub fn new_contour(&mut self) -> u32 {
        self.next_contour = self.next_contour.wrapping_add(1);
        self.next_contour
    }
}

pub struct BuildCtx<'a> {
    pub dictionary: &'a HashMap<u16, Rc<Character>>,
    pub bitmaps: &'a mut HashMap<u16, Option<Rc<BitmapData>>>,
    pub jpeg_tables: &'a [u8],
    pub antialias: bool,
}

impl<'a> BuildCtx<'a> {
    pub fn get_bitmap(&mut self, id: u16) -> Option<Rc<BitmapData>> {
        if let Some(v) = self.bitmaps.get(&id) {
            return v.clone();
        }
        let def = match self.dictionary.get(&id) {
            Some(c) => match &**c {
                Character::Bitmap(b) => b.clone(),
                _ => return None,
            },
            None => return None,
        };
        let decoded = crate::bitmap::decode_bitmap(&def, self.jpeg_tables).ok().map(Rc::new);
        self.bitmaps.insert(id, decoded.clone());
        decoded
    }
    pub fn get_character(&self, id: u16) -> Option<Rc<Character>> {
        self.dictionary.get(&id).cloned()
    }
}

fn div4_matrix() -> Matrix {
    // Fixed.fixed_1 / 4 = 0.25 in 16.16
    Matrix::new(FIXED_1 / 4, 0, 0, FIXED_1 / 4, 0, 0)
}

fn interp_color(c1: u32, c2: u32, ratio: u16) -> u32 {
    let a1 = ((c1 >> 24) & 0xFF) as i32;
    let r1 = ((c1 >> 16) & 0xFF) as i32;
    let g1 = ((c1 >> 8) & 0xFF) as i32;
    let b1 = (c1 & 0xFF) as i32;
    let a2 = ((c2 >> 24) & 0xFF) as i32;
    let r2 = ((c2 >> 16) & 0xFF) as i32;
    let g2 = ((c2 >> 8) & 0xFF) as i32;
    let b2 = (c2 & 0xFF) as i32;
    let r = ratio as i32;
    let blend = |x1: i32, x2: i32| -> u32 { (x1.wrapping_add(fmul(r, x2.wrapping_sub(x1))) as u8) as u32 };
    let a = blend(a1, a2);
    let red = blend(r1, r2);
    let green = blend(g1, g2);
    let blue = blend(b1, b2);
    (a << 24) | (red << 16) | (green << 8) | blue
}

pub struct GeometryBuilder<'a, 'b> {
    pub ctx: &'a mut BuildCtx<'b>,
    pub cache: &'a mut ObjectCache,
    mat: Matrix,
    cxform: ColorTransform,
    fill_index: Vec<Option<usize>>,
    line_index: Vec<(i32, Option<usize>)>,
    clip_depth: u16,
    clip: bool,
    antialias: bool,
    use_winding: bool,
    ratio: u16,
}

impl<'a, 'b> GeometryBuilder<'a, 'b> {
    pub fn new(
        ctx: &'a mut BuildCtx<'b>,
        cache: &'a mut ObjectCache,
        x: &STransform,
        clip_depth: u16,
        use_winding: bool,
        ratio: u16,
    ) -> Self {
        let antialias = ctx.antialias;
        Self {
            ctx,
            cache,
            mat: x.mat,
            cxform: x.cxform,
            fill_index: Vec::new(),
            line_index: Vec::new(),
            clip_depth,
            clip: clip_depth > 0,
            antialias,
            use_winding,
            ratio,
        }
    }

    fn make_clip_color(&mut self) -> usize {
        let order = 0;
        self.cache.colors.push(ColorDef::clip_color(order));
        self.cache.colors.len() - 1
    }

    fn solid_color(&mut self, argb_in: u32, apply_cx: bool) -> usize {
        let mut argb = argb_in;
        if apply_cx && self.cxform.has_transform() {
            argb = self.cxform.apply_argb(argb);
        }
        let order = self.cache.next_order();
        self.cache.colors.push(ColorDef::solid(argb, order));
        self.cache.colors.len() - 1
    }

    fn gradient_color(&mut self, style: u8, saved_mat: Matrix, ramp_in: &[(u8, u32)]) -> usize {
        let antialias = self.antialias;
        let mut grad_mat = saved_mat;
        let mut dev_mat = if antialias {
            Matrix::concat(&self.mat, &div4_matrix())
        } else {
            self.mat
        };
        dev_mat.tx = dev_mat.tx.wrapping_shl(8);
        dev_mat.ty = dev_mat.ty.wrapping_shl(8);
        grad_mat.tx = grad_mat.tx.wrapping_shl(8);
        grad_mat.ty = grad_mat.ty.wrapping_shl(8);
        let gm = Matrix::concat(&grad_mat, &dev_mat);
        let inv = Matrix::invert(&gm);
        let mut ramp: Vec<(u8, u32)> = Vec::with_capacity(ramp_in.len());
        for &(ratio, c) in ramp_in {
            let cc = if self.cxform.has_transform() { self.cxform.apply_argb(c) } else { c };
            ramp.push((ratio, cc));
        }
        let info = Rc::new(GradInfo::build(style, inv, &ramp));
        let order = self.cache.next_order();
        self.cache.colors.push(ColorDef {
            argb: 0,
            color_type: 1,
            transparent: true,
            sa: 255,
            pat1: 0,
            pat2: 0,
            order,
            grad: Some(info),
            bm: None,
        });
        self.cache.colors.len() - 1
    }

    fn bitmap_color(&mut self, id: u16, style: u8, saved_mat: Matrix) -> Option<usize> {
        let bitmap = self.ctx.get_bitmap(id)?;
        let antialias = self.antialias;
        let mut bits_mat = saved_mat;
        let mut dev_mat = if antialias {
            Matrix::concat(&self.mat, &div4_matrix())
        } else {
            self.mat
        };
        dev_mat.tx = dev_mat.tx.wrapping_shl(16);
        dev_mat.ty = dev_mat.ty.wrapping_shl(16);
        bits_mat.tx = bits_mat.tx.wrapping_shl(16);
        bits_mat.ty = bits_mat.ty.wrapping_shl(16);
        let bm_mat = Matrix::concat(&bits_mat, &dev_mat);
        let inv = Matrix::invert(&bm_mat);
        let info = Rc::new(BmInfo { bits_style: style, inv_mat: inv, bitmap });
        let order = self.cache.next_order();
        self.cache.colors.push(ColorDef {
            argb: 0,
            color_type: 2,
            transparent: true,
            sa: 255,
            pat1: 0,
            pat2: 0,
            order,
            grad: None,
            bm: Some(info),
        });
        Some(self.cache.colors.len() - 1)
    }

    fn fill_color(&mut self, f: &FillStyle) -> Option<usize> {
        match f {
            FillStyle::Solid(c) => Some(self.solid_color(*c, true)),
            FillStyle::LinearGradient { matrix, ramp } => Some(self.gradient_color(0x10, *matrix, ramp)),
            FillStyle::RadialGradient { matrix, ramp } => Some(self.gradient_color(0x12, *matrix, ramp)),
            FillStyle::Bitmap { id, matrix, style } => self.bitmap_color(*id, *style, *matrix),
        }
    }

    fn line_style(&mut self, l: &LineStyle) -> (i32, Option<usize>) {
        let thickness = self.mat.transform_thickness(l.width);
        let color = self.solid_color(l.color, true);
        (thickness, Some(color))
    }

    /// Build a regular DefineShape / glyph / button sub-shape.
    pub fn build_shape_records(&mut self, records: &[ShapeRecord], fill_styles: &[FillStyle], line_styles: &[LineStyle]) {
        let mut fill_index: Vec<Option<usize>>;
        let mut line_index: Vec<(i32, Option<usize>)>;
        let clip_color = if self.clip { Some(self.make_clip_color()) } else { None };
        if let Some(cc) = clip_color {
            fill_index = vec![Some(cc); fill_styles.len().max(1)];
            line_index = line_styles.iter().map(|_| (0, None)).collect();
        } else {
            fill_index = fill_styles.iter().map(|f| self.fill_color(f)).collect();
            line_index = line_styles.iter().map(|l| self.line_style(l)).collect();
        }
        self.build_records_internal(
            records,
            &mut fill_index,
            &mut line_index,
            clip_color,
            None,
        );
    }

    fn build_records_internal(
        &mut self,
        records: &[ShapeRecord],
        fill_index: &mut Vec<Option<usize>>,
        line_index: &mut Vec<(i32, Option<usize>)>,
        clip_color: Option<usize>,
        end_records: Option<&[ShapeRecord]>,
    ) {
        let antialias = self.antialias;
        let mut fill_stroker = Stroker::new(antialias);
        let mut stroker = Stroker::new(antialias);
        stroker.is_stroke = true;
        stroker.record_outline = true;

        let mut has_fill = false;
        let mut has_line = false;
        // Each fill path / stroke contour gets a fresh id so the GPU path
        // builder never merges unrelated contours.
        let mut fill_contour: u32 = 0;
        let mut fill_new = true;
        let mut color1: Option<usize> = None;
        let mut color2: Option<usize> = None;
        let mut fill0: u32 = 0;
        let mut fill1: u32 = 0;
        let mut line: u32 = 0;

        let mut cur_pt = SPoint::default();
        let mut cur_pt_x = SPoint::default();
        let mut cur_pt2 = SPoint::default();
        let mut cur_pt_x2 = SPoint::default();
        let mut end_idx: usize = 0;

        let mut idx = 0usize;
        while idx < records.len() {
            let rec = &records[idx];
            idx += 1;
            match rec {
                ShapeRecord::End => {
                    if has_line {
                        stroker.end_stroke();
                        stroker.flush(self.cache);
                    }
                    break;
                }
                ShapeRecord::Style(r) => {
                    if r.move_to.is_some() {
                        fill_new = true;
                    }
                    if r.fill0.is_some() || r.fill1.is_some() || r.new_styles.is_some() {
                        fill_new = true;
                    }
                    if let Some((mx, my)) = r.move_to {
                        cur_pt.x = mx;
                        cur_pt.y = my;
                        cur_pt_x = self.mat.transform_point(cur_pt);
                    }
                    if let Some(v) = r.fill0 {
                        fill0 = v;
                    }
                    if let Some(v) = r.fill1 {
                        fill1 = v;
                    }
                    if let Some(v) = r.line {
                        line = v;
                    }
                    if let Some((fills, lines)) = &r.new_styles {
                        if let Some(cc) = clip_color {
                            *fill_index = vec![Some(cc); fills.len().max(1)];
                            *line_index = lines.iter().map(|_| (0, None)).collect();
                        } else {
                            *fill_index = fills.iter().map(|f| self.fill_color(f)).collect();
                            *line_index = lines.iter().map(|l| self.line_style(l)).collect();
                        }
                    }
                    if clip_color.is_some() {
                        if r.fill0.is_some() || r.fill1.is_some() {
                            let f0 = if fill0 > 0 && (fill0 as usize) <= fill_index.len() { fill_index[fill0 as usize - 1] } else { None };
                            let f1 = if fill1 > 0 && (fill1 as usize) <= fill_index.len() { fill_index[fill1 as usize - 1] } else { None };
                            has_fill = f0.is_some() || f1.is_some();
                            if has_fill {
                                color1 = clip_color;
                                color2 = None;
                                fill_stroker.fill_rule = FILL_WINDING;
                                fill_stroker.set_fill_color(color1, None);
                            }
                        }
                    } else if r.fill0.is_some() || r.fill1.is_some() {
                        color1 = if fill0 > 0 && (fill0 as usize) <= fill_index.len() { fill_index[fill0 as usize - 1] } else { None };
                        color2 = if fill1 > 0 && (fill1 as usize) <= fill_index.len() { fill_index[fill1 as usize - 1] } else { None };
                        if color1.is_none() && color2.is_some() {
                            color1 = color2;
                            color2 = None;
                        }
                        fill_stroker.fill_rule = if color2.is_some() {
                            FILL_EDGE
                        } else if self.use_winding {
                            FILL_WINDING
                        } else {
                            FILL_EVEN_ODD
                        };
                        has_fill = color1.is_some() || color2.is_some();
                        if has_fill {
                            fill_stroker.set_fill_color(color1, color2);
                        }
                    }
                    if has_fill && fill_new {
                        fill_contour = self.cache.new_contour();
                        fill_stroker.contour = fill_contour;
                        fill_new = false;
                    }
                    if r.line.is_some() || r.move_to.is_some() {
                        if has_line {
                            stroker.end_stroke();
                            stroker.flush(self.cache);
                        }
                        if line > 0 && (line as usize) <= line_index.len() {
                            let (thickness, lc) = line_index[line as usize - 1];
                            if lc.is_some() {
                                stroker.begin_stroke(thickness, lc);
                                stroker.contour = self.cache.new_contour();
                                has_line = true;
                            } else {
                                has_line = false;
                            }
                        } else {
                            has_line = false;
                        }
                    }
                }
                ShapeRecord::Edge(er) => {
                    let mut c = Curve::default();
                    c.anchor1 = cur_pt_x;
                    match er {
                        EdgeRec::Straight { dx, dy } => {
                            cur_pt.x = cur_pt.x.wrapping_add(*dx);
                            cur_pt.y = cur_pt.y.wrapping_add(*dy);
                            c.anchor2 = self.mat.transform_point(cur_pt);
                            c.control = SPoint::average(c.anchor1, c.anchor2);
                            c.is_line = true;
                        }
                        EdgeRec::Curved { cdx, cdy, adx, ady } => {
                            cur_pt.x = cur_pt.x.wrapping_add(*cdx);
                            cur_pt.y = cur_pt.y.wrapping_add(*cdy);
                            c.control = self.mat.transform_point(cur_pt);
                            cur_pt.x = cur_pt.x.wrapping_add(*adx);
                            cur_pt.y = cur_pt.y.wrapping_add(*ady);
                            c.anchor2 = self.mat.transform_point(cur_pt);
                            c.is_line = false;
                        }
                    }
                    cur_pt_x = c.anchor2;

                    let mut curve = c;
                    if let Some(ends) = end_records {
                        // Find the matching edge in the end shape
                        let mut c2 = Curve::default();
                        c2.anchor1 = cur_pt_x2;
                        loop {
                            if end_idx >= ends.len() {
                                c2.anchor2 = c2.anchor1;
                                c2.control = c2.anchor1;
                                c2.is_line = true;
                                break;
                            }
                            let er2 = &ends[end_idx];
                            end_idx += 1;
                            match er2 {
                                ShapeRecord::End => {
                                    c2.anchor2 = c2.anchor1;
                                    c2.control = c2.anchor1;
                                    c2.is_line = true;
                                    break;
                                }
                                ShapeRecord::Style(s2) => {
                                    if let Some((mx, my)) = s2.move_to {
                                        cur_pt2.x = mx;
                                        cur_pt2.y = my;
                                        cur_pt_x2 = self.mat.transform_point(cur_pt2);
                                        c2.anchor1 = cur_pt_x2;
                                    }
                                }
                                ShapeRecord::Edge(er2) => {
                                    match er2 {
                                        EdgeRec::Straight { dx, dy } => {
                                            cur_pt2.x = cur_pt2.x.wrapping_add(*dx);
                                            cur_pt2.y = cur_pt2.y.wrapping_add(*dy);
                                            c2.anchor2 = self.mat.transform_point(cur_pt2);
                                            c2.control = SPoint::average(c2.anchor1, c2.anchor2);
                                            c2.is_line = true;
                                        }
                                        EdgeRec::Curved { cdx, cdy, adx, ady } => {
                                            cur_pt2.x = cur_pt2.x.wrapping_add(*cdx);
                                            cur_pt2.y = cur_pt2.y.wrapping_add(*cdy);
                                            c2.control = self.mat.transform_point(cur_pt2);
                                            cur_pt2.x = cur_pt2.x.wrapping_add(*adx);
                                            cur_pt2.y = cur_pt2.y.wrapping_add(*ady);
                                            c2.anchor2 = self.mat.transform_point(cur_pt2);
                                            c2.is_line = false;
                                        }
                                    }
                                    cur_pt_x2 = c2.anchor2;
                                    break;
                                }
                            }
                        }
                        curve = Curve::interpolate(&c, &c2, self.ratio as i32);
                        curve.is_line = c.is_line && c2.is_line;
                    }

                    if has_fill {
                        fill_stroker.add_curve(curve);
                        self.cache.edges.append(&mut fill_stroker.edges);
                    }
                    if has_line {
                        stroker.add_stroke_curve(curve);
                        self.cache.edges.append(&mut stroker.edges);
                    }
                }
            }
            if idx > 4_000_000 {
                break;
            }
        }
    }

    fn build_morph(&mut self, def: &MorphDef) {
        let clip_color = if self.clip { Some(self.make_clip_color()) } else { None };
        let ratio = self.ratio;
        let mut fill_index: Vec<Option<usize>> = Vec::with_capacity(def.fills.len());
        for f in &def.fills {
            match f {
                MorphFill::Solid { start, end } => {
                    let c = interp_color(*start, *end, ratio);
                    if let Some(cc) = clip_color {
                        fill_index.push(Some(cc));
                    } else {
                        fill_index.push(Some(self.solid_color(c, true)));
                    }
                }
                _ => {
                    if let Some(cc) = clip_color {
                        fill_index.push(Some(cc));
                    } else {
                        fill_index.push(None);
                    }
                }
            }
        }
        let mut line_index: Vec<(i32, Option<usize>)> = Vec::with_capacity(def.lines.len());
        for l in &def.lines {
            if clip_color.is_some() {
                line_index.push((0, None));
                continue;
            }
            let w = l.start_width.wrapping_add(fmul(ratio as i32, l.end_width.wrapping_sub(l.start_width)));
            let c = interp_color(l.start_color, l.end_color, ratio);
            let thickness = self.mat.transform_thickness(w);
            let color = self.solid_color(c, true);
            line_index.push((thickness, Some(color)));
        }
        self.build_records_internal(&def.start_records, &mut fill_index, &mut line_index, clip_color, Some(&def.end_records));
    }

    fn build_text(&mut self, def: &TextDef) {
        let m2 = Matrix::concat(&def.matrix, &self.mat);
        let mut char_mat = Matrix::identity();
        let mut font: Option<Rc<Character>> = None;
        let mut color: Option<usize> = None;
        let mut color_order: u32 = 0;
        for rec in &def.records {
            if let Some(fid) = rec.font_id {
                if fid > 0 {
                    font = self.ctx.get_character(fid);
                }
            }
            if let Some(c) = rec.color {
                let argb = if self.cxform.has_transform() { self.cxform.apply_argb(c) } else { c };
                color_order += 1;
                let order = self.cache.next_order();
                let _ = color_order;
                let cd = ColorDef::solid(argb, order);
                self.cache.colors.push(cd);
                color = Some(self.cache.colors.len() - 1);
            }
            if let Some(xo) = rec.x_offset {
                char_mat.tx = xo as i32;
            }
            if let Some(yo) = rec.y_offset {
                char_mat.ty = yo as i32;
            }
            if let Some(h) = rec.height {
                if h > 0 {
                    let s = ((h as i32).wrapping_mul(FIXED_1)) >> 10;
                    char_mat.a = s;
                    char_mat.d = s;
                }
            }
            for &(glyph_index, adv) in &rec.glyphs {
                if let Some(f) = &font {
                    let m3 = Matrix::concat(&char_mat, &m2);
                    let glyphs: Option<&Vec<ShapeRecord>> = match &**f {
                        Character::Font(fd) => fd.glyphs.get(glyph_index as usize),
                        _ => None,
                    };
                    if let Some(recs) = glyphs {
                        // Each glyph is built with fill style 1 = current color,
                        // winding fill rule, no color transform.
                        let saved_cx = self.cxform;
                        let src = StrokeSrc { records: recs, color };
                        let _ = saved_cx;
                        let records_copy: &[ShapeRecord] = src.records;
                        // Create a temporary sub-builder context using the glyph transform
                        let mut sub = GeometryBuilder {
                            ctx: self.ctx,
                            cache: self.cache,
                            mat: m3,
                            cxform: ColorTransform::identity(),
                            fill_index: Vec::new(),
                            line_index: Vec::new(),
                            clip_depth: 0,
                            clip: false,
                            antialias: self.antialias,
                            use_winding: true,
                            ratio: 0,
                        };
                        let mut fi = vec![color];
                        let mut li: Vec<(i32, Option<usize>)> = Vec::new();
                        sub.build_records_internal(records_copy, &mut fi, &mut li, None, None);
                    }
                    char_mat.tx = char_mat.tx.wrapping_add(adv as i32);
                }
            }
        }
    }

    fn push_rect(recs: &mut Vec<ShapeRecord>, cx: &mut i32, cy: &mut i32, x0: i32, y0: i32, x1: i32, y1: i32) {
        let mx = x0 - *cx;
        let my = y0 - *cy;
        recs.push(ShapeRecord::Style(StyleRec {
            move_to: Some((mx, my)),
            fill0: Some(1),
            fill1: None,
            line: None,
            new_styles: None,
        }));
        let w = x1 - x0;
        let h = y1 - y0;
        recs.push(ShapeRecord::Edge(EdgeRec::Straight { dx: w, dy: 0 }));
        recs.push(ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: h }));
        recs.push(ShapeRecord::Edge(EdgeRec::Straight { dx: -w, dy: 0 }));
        recs.push(ShapeRecord::Edge(EdgeRec::Straight { dx: 0, dy: -h }));
        *cx = x0;
        *cy = y0;
    }

    /// Build the geometry for a DefineEditText field using the C++ player's
    /// outline-font layout (border, white background, wrapped lines, selection
    /// highlight, selected white glyphs and the blinking caret).
    fn build_edit_text(&mut self, def: &EditTextDef, state: &EditState, focused: bool, cursor_on: bool) {
        let layout = crate::textedit::build_layout(def, state, self.ctx.dictionary);
        let m = layout.metrics.clone();

        let mk_color = |cx: &ColorTransform, argb: u32, order: u32| -> ColorDef {
            let c = if cx.has_transform() { cx.apply_argb(argb) } else { argb };
            ColorDef::solid(c, order)
        };
        // Layer orders match the C++ player: 0 background white, 1 text,
        // 2 black (border + selection), 3 white (selected text).
        self.cache.colors.push(mk_color(&self.cxform, 0xFFFF_FFFF, 0));
        let back_idx = self.cache.colors.len() - 1;
        self.cache.colors.push(mk_color(&self.cxform, def.text_color, 1));
        let text_idx = self.cache.colors.len() - 1;
        self.cache.colors.push(mk_color(&self.cxform, 0xFF00_0000, 2));
        let black_idx = self.cache.colors.len() - 1;
        self.cache.colors.push(mk_color(&self.cxform, 0xFFFF_FFFF, 3));
        let white_idx = self.cache.colors.len() - 1;

        let add_rect_edge = |cache: &mut ObjectCache, a: SPoint, b: SPoint, color_idx: usize, contour: u32| {
            if a.y == b.y {
                return;
            }
            let (a1, a2, dir) = if a.y < b.y { (a, b, 1i8) } else { (b, a, -1i8) };
            cache.edges.push(EdgeDef {
                a1,
                ctrl: SPoint::average(a1, a2),
                a2,
                is_line: true,
                fill_rule: FILL_WINDING,
                dir,
                color1: Some(color_idx),
                color2: None,
                contour,
                is_stroke: false,
            });
        };

        let transform_rect = |mat: &Matrix, r: &SRect| -> (SPoint, SPoint, SPoint, SPoint) {
            (
                mat.transform_point(SPoint::new(r.xmin, r.ymin)),
                mat.transform_point(SPoint::new(r.xmax, r.ymin)),
                mat.transform_point(SPoint::new(r.xmin, r.ymax)),
                mat.transform_point(SPoint::new(r.xmax, r.ymax)),
            )
        };
        let add_rect = |cache: &mut ObjectCache, mat: &Matrix, r: &SRect, color_idx: usize| {
            if r.is_empty() {
                return;
            }
            let (tl, tr, bl, br) = transform_rect(mat, r);
            let contour = cache.new_contour();
            add_rect_edge(cache, tl, bl, color_idx, contour);
            add_rect_edge(cache, bl, br, color_idx, contour);
            add_rect_edge(cache, br, tr, color_idx, contour);
            add_rect_edge(cache, tr, tl, color_idx, contour);
        };

        if def.border && !def.bounds.is_empty() {
            let (tl, tr, bl, br) = transform_rect(&self.mat, &def.bounds);
            // Black 1-twip stroke border (min 4 hi-res pixels with AA).
            let mut stroker = Stroker::new(self.antialias);
            stroker.is_stroke = true;
            stroker.record_outline = true;
            stroker.begin_stroke(1, Some(black_idx));
            stroker.contour = self.cache.new_contour();
            for (a, b) in [(tl, bl), (bl, br), (br, tr), (tr, tl)] {
                let mut c = Curve::default();
                c.anchor1 = a;
                c.anchor2 = b;
                c.control = SPoint::average(a, b);
                c.is_line = true;
                stroker.add_stroke_curve(c);
            }
            stroker.end_stroke();
            stroker.flush(self.cache);
            // White fill rect.
            add_rect(self.cache, &self.mat, &def.bounds, back_idx);
        }

        let visible = layout.visible_lines();
        if visible > 0 && !m.dev_bounds.is_empty() {
            let geoms = layout.line_geoms(state);
            let (sel_min, sel_max) = state.selection_range();
            let start = state.vscroll.min(geoms.len());
            let end = (state.vscroll + visible).min(geoms.len());
            let mut cursor_drawn = false;
            for idx in start..end {
                let g = &geoms[idx];
                let y = g.y;
                let baseline = y + m.dev_ascent;
                let a_raw = sel_min as i64 - g.vis_start as i64;
                let b_raw = sel_max as i64 - g.vis_start as i64;
                let mut select_bottom = y + m.dev_height;
                if b_raw > g.len as i64 {
                    select_bottom = y + m.line_spacing;
                }
                let a = a_raw.clamp(0, g.len as i64) as usize;
                let b = b_raw.clamp(0, g.len as i64) as usize;

                for i in 0..g.len {
                    let ci = if i >= a && i < b { white_idx } else { text_idx };
                    let ch_idx = g.vis_start + i;
                    let glyph = layout.glyphs[ch_idx];
                    if glyph == crate::textedit::INVALID_GLYPH {
                        continue;
                    }
                    let font_idx = layout.glyph_fonts.get(ch_idx).copied().unwrap_or(0) as usize;
                    let glyph_font = layout
                        .fonts
                        .get(font_idx)
                        .unwrap_or(&m.font);
                    let recs = match glyph_font.glyphs.get(glyph as usize) {
                        Some(r) => r,
                        None => continue,
                    };
                    let glyph_em = glyph_font.em.max(1) as i64;
                    let mut glyph_scale = (((m.height as i64) * 65536i64) / glyph_em) as i32;
                    if font_idx > 0 {
                        // 回退字体（如宋体）在小字号下笔画比内置西文字体细，
                        // 整体放大 5% 补足字重与清晰度（字距由字体自身边距吸收）。
                        glyph_scale += glyph_scale / 20;
                    }
                    let mut char_mat = Matrix::identity();
                    char_mat.a = glyph_scale;
                    char_mat.d = glyph_scale;
                    char_mat.tx = g.xs[i];
                    char_mat.ty = baseline;
                    let m3 = Matrix::concat(&char_mat, &self.mat);
                    let mut sub = GeometryBuilder {
                        ctx: self.ctx,
                        cache: self.cache,
                        mat: m3,
                        cxform: ColorTransform::identity(),
                        fill_index: Vec::new(),
                        line_index: Vec::new(),
                        clip_depth: 0,
                        clip: false,
                        antialias: self.antialias,
                        use_winding: true,
                        ratio: 0,
                    };
                    let mut fi: Vec<Option<usize>> = vec![Some(ci)];
                    let mut li: Vec<(i32, Option<usize>)> = Vec::new();
                    sub.build_records_internal(recs, &mut fi, &mut li, None, None);
                }

                if a != b {
                    let rect = SRect::new(g.xs[a], y, g.xs[b], select_bottom);
                    add_rect(self.cache, &self.mat, &rect, black_idx);
                }

                if focused && cursor_on && !def.read_only && !cursor_drawn {
                    let cursor_pos = state.sel_end as i64 - g.vis_start as i64;
                    let mut draw_it = cursor_pos >= 0 && cursor_pos < g.len as i64;
                    if !draw_it && cursor_pos == g.len as i64 {
                        let tlen = state.text.len();
                        let at_end_cond = state.at_line_end
                            || state.sel_end >= tlen.saturating_sub(1)
                            || g.len == 0
                            || g.brk.is_some();
                        if at_end_cond {
                            draw_it = true;
                        }
                    }
                    if draw_it {
                        let x = g.xs.get(cursor_pos as usize).copied().unwrap_or(0);
                        let top = self.mat.transform_point(SPoint::new(x, y));
                        let bottom = self.mat.transform_point(SPoint::new(x, y + m.dev_height));
                        let mut stroker = Stroker::new(self.antialias);
                        stroker.is_stroke = true;
                        stroker.record_outline = true;
                        stroker.begin_stroke(1, Some(text_idx));
                        stroker.contour = self.cache.new_contour();
                        let mut c = Curve::default();
                        c.anchor1 = top;
                        c.anchor2 = bottom;
                        c.control = SPoint::average(top, bottom);
                        c.is_line = true;
                        stroker.add_stroke_curve(c);
                        stroker.end_stroke();
                        stroker.flush(self.cache);
                        cursor_drawn = true;
                    }
                }
            }
        }
    }
}

/// Build edges for an EditText object with live editing state.
pub fn build_edit_text_object(
    ctx: &mut BuildCtx,
    cache: &mut ObjectCache,
    def: &EditTextDef,
    x: &STransform,
    clip_depth: u16,
    state: &EditState,
    focused: bool,
    cursor_on: bool,
) {
    let mut b = GeometryBuilder::new(ctx, cache, x, clip_depth, false, 0);
    b.build_edit_text(def, state, focused, cursor_on);
}

struct StrokeSrc<'a> {
    records: &'a [ShapeRecord],
    color: Option<usize>,
}

/// Build edges for an arbitrary character (used for shape objects, button states, etc.)
pub fn build_character(
    ctx: &mut BuildCtx,
    cache: &mut ObjectCache,
    character: &Rc<Character>,
    x: &STransform,
    ratio: u16,
    clip_depth: u16,
) {
    match &**character {
        Character::Shape(def) => {
            let mut b = GeometryBuilder::new(ctx, cache, x, clip_depth, false, ratio);
            let fills = def.fills.clone();
            let lines = def.lines.clone();
            b.build_shape_records(&def.records, &fills, &lines);
        }
        Character::Morph(def) => {
            let mut b = GeometryBuilder::new(ctx, cache, x, clip_depth, false, ratio);
            b.build_morph(def);
        }
        Character::Text(def) => {
            let mut b = GeometryBuilder::new(ctx, cache, x, clip_depth, false, ratio);
            b.build_text(def);
        }
        Character::EditText(def) => {
            let mut b = GeometryBuilder::new(ctx, cache, x, clip_depth, false, ratio);
            let st = EditState::new(def);
            b.build_edit_text(def, &st, false, false);
        }
        _ => {}
    }
}

/// Build edges for a button in the given state (state: 0=up, 1=over, 2=down).
pub fn build_button(
    ctx: &mut BuildCtx,
    cache: &mut ObjectCache,
    def: &ButtonDef,
    x: &STransform,
    clip_depth: u16,
    state: u8,
) {
    let mut recs: Vec<&crate::swf::ButtonRecord> = def
        .records
        .iter()
        .filter(|r| match state {
            0 => r.up,
            1 => r.over || r.up,
            _ => r.down || r.up,
        })
        .collect();
    recs.sort_by_key(|r| r.depth);
    for rec in recs {
        let Some(ch) = ctx.get_character(rec.char_id) else { continue };
        // Combined transform: record matrix/cxform applied first, then the button's own transform
        let mut fx = *x;
        fx.concat(&STransform { mat: rec.matrix, cxform: rec.cxform });
        build_character(ctx, cache, &ch, &fx, 0, clip_depth);
    }
}
