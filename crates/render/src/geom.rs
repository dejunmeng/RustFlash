//! Fixed-point geometry primitives (16.16 SWF fixed point) ported from the
//! original C `fixed.cpp` / `geom.cpp` and the C# `Drawing/` implementation.

pub const FIXED_1: i32 = 0x0001_0000;
pub const FIXED_SQRT2: i32 = 0x0001_6A0A;
pub const FIXED_MIN_S32: i32 = i32::MIN;
pub const FIXED_MAX_S32: i32 = i32::MAX;

#[inline]
pub fn fmul(a: i32, b: i32) -> i32 {
    // Round to nearest (ties away from zero) instead of truncating: with
    // small scale factors such as hr/20 subpixels per twip, truncation
    // loses a full device unit on every edge and on every gradient-matrix
    // composition (e.g. a 1px line would shift by one subpixel row and a
    // vertical gradient would come out ~5% too steep).
    let p = (a as i64) * (b as i64);
    if p >= 0 {
        ((p + 0x8000) >> 16) as i32
    } else {
        ((p - 0x8000) >> 16) as i32
    }
}

#[inline]
pub fn fdiv(a: i32, b: i32) -> i32 {
    if b == 0 {
        return 0;
    }
    (((a as i64) << 16) / (b as i64)) as i32
}

#[inline]
pub fn fp_mul(a: i32, b: i32, rshift: u32) -> i32 {
    (((a as i64) * (b as i64)) >> rshift) as i32
}

#[inline]
pub fn fp_div(a: i32, b: i32, rshift: u32) -> i32 {
    if b == 0 {
        return if a < 0 { i32::MIN } else { i32::MAX };
    }
    (((a as i64) << rshift) / (b as i64)) as i32
}

#[inline]
pub fn fixed_sin(deg: i32) -> i32 {
    let rad = (deg as f64) * (std::f64::consts::PI / 180.0 / 65536.0);
    (rad.sin() * 65536.0) as i32
}

#[inline]
pub fn fixed_cos(deg: i32) -> i32 {
    let rad = (deg as f64) * (std::f64::consts::PI / 180.0 / 65536.0);
    (rad.cos() * 65536.0) as i32
}

#[inline]
pub fn fixed_atan2(dy: i32, dx: i32) -> i32 {
    if dy == 0 && dx == 0 {
        return 0;
    }
    ((dy as f64).atan2(dx as f64) * 180.0 * 65536.0 / std::f64::consts::PI) as i32
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SPoint {
    pub x: i32,
    pub y: i32,
}

impl SPoint {
    #[inline]
    pub const fn new(x: i32, y: i32) -> Self {
        Self { x, y }
    }
    #[inline]
    pub fn add(self, o: SPoint) -> SPoint {
        SPoint::new(self.x.wrapping_add(o.x), self.y.wrapping_add(o.y))
    }
    #[inline]
    pub fn sub(self, o: SPoint) -> SPoint {
        SPoint::new(self.x.wrapping_sub(o.x), self.y.wrapping_sub(o.y))
    }
    #[inline]
    pub fn average(a: SPoint, b: SPoint) -> SPoint {
        SPoint::new(
            ((a.x as i64 + b.x as i64) >> 1) as i32,
            ((a.y as i64 + b.y as i64) >> 1) as i32,
        )
    }
    /// point2 + f * (point1 - point2), f is 16.16 fixed.
    #[inline]
    pub fn average_f(pt1: SPoint, pt2: SPoint, f: i32) -> SPoint {
        SPoint::new(
            pt2.x.wrapping_add(fmul(f, pt1.x.wrapping_sub(pt2.x))),
            pt2.y.wrapping_add(fmul(f, pt1.y.wrapping_sub(pt2.y))),
        )
    }
    #[inline]
    pub fn fast_length(self) -> i32 {
        let dx = self.x.wrapping_abs();
        let dy = self.y.wrapping_abs();
        dx.wrapping_add(dy) - (dx.min(dy) >> 1)
    }
    #[inline]
    pub fn length(self) -> i32 {
        let fx = self.x as f64 / 65536.0;
        let fy = self.y as f64 / 65536.0;
        ((fx * fx + fy * fy).sqrt() * 65536.0) as i32
    }
    #[inline]
    pub fn fast_distance(a: SPoint, b: SPoint) -> i32 {
        let dx = a.x.wrapping_sub(b.x).wrapping_abs();
        let dy = a.y.wrapping_sub(b.y).wrapping_abs();
        (dx.wrapping_add(dy) - dx.min(dy)) >> 1
    }
    #[inline]
    pub fn distance(a: SPoint, b: SPoint) -> i32 {
        let dx = (a.x as f64 - b.x as f64) / 65536.0;
        let dy = (a.y as f64 - b.y as f64) / 65536.0;
        ((dx * dx + dy * dy).sqrt() * 65536.0) as i32
    }
    #[inline]
    pub fn scale(&mut self, factor: i32) {
        self.x = fmul(factor, self.x);
        self.y = fmul(factor, self.y);
    }
    #[inline]
    pub fn normalize(&mut self, thickness: i32) {
        let mut inv_d = self.length();
        if inv_d > 0 {
            inv_d = fdiv(thickness, inv_d);
            self.x = fmul(inv_d, self.x);
            self.y = fmul(inv_d, self.y);
        }
    }
    #[inline]
    pub fn angle(self) -> i32 {
        fixed_atan2(self.y, self.x)
    }
    #[inline]
    pub fn point_angle(pt: SPoint, origin: SPoint) -> i32 {
        fixed_atan2(pt.y.wrapping_sub(origin.y), pt.x.wrapping_sub(origin.x))
    }
    #[inline]
    pub fn polar(length: i32, angle: i32, origin: SPoint) -> SPoint {
        SPoint::new(
            fmul(length, fixed_cos(angle)).wrapping_add(origin.x),
            fmul(length, fixed_sin(angle)).wrapping_add(origin.y),
        )
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SRect {
    pub xmin: i32,
    pub xmax: i32,
    pub ymin: i32,
    pub ymax: i32,
}

pub const RECT_EMPTY_FLAG: i32 = i32::MIN;

impl Default for SRect {
    fn default() -> Self {
        Self::new(0, 0, 0, 0)
    }
}

impl SRect {
    pub const fn new(xmin: i32, ymin: i32, xmax: i32, ymax: i32) -> Self {
        Self { xmin, xmax, ymin, ymax }
    }
    pub fn empty() -> Self {
        Self { xmin: RECT_EMPTY_FLAG, xmax: RECT_EMPTY_FLAG, ymin: RECT_EMPTY_FLAG, ymax: RECT_EMPTY_FLAG }
    }
    #[inline]
    pub fn is_empty(&self) -> bool {
        self.xmin == RECT_EMPTY_FLAG
    }
    pub fn set_empty(&mut self) {
        *self = Self::empty();
    }
    pub fn set_huge(&mut self) {
        self.xmin = i32::MIN >> 9;
        self.ymin = i32::MIN >> 9;
        self.xmax = i32::MAX >> 9;
        self.ymax = i32::MAX >> 9;
    }
    #[inline]
    pub fn point_in(&self, pt: SPoint) -> bool {
        if self.xmin == RECT_EMPTY_FLAG {
            return false;
        }
        pt.x >= self.xmin && pt.x < self.xmax && pt.y >= self.ymin && pt.y < self.ymax
    }
    #[inline]
    pub fn union_point(&mut self, pt: SPoint) {
        if self.xmin == RECT_EMPTY_FLAG {
            self.xmin = pt.x;
            self.xmax = pt.x;
            self.ymin = pt.y;
            self.ymax = pt.y;
            return;
        }
        if pt.x < self.xmin {
            self.xmin = pt.x;
        }
        if pt.x > self.xmax {
            self.xmax = pt.x;
        }
        if pt.y < self.ymin {
            self.ymin = pt.y;
        }
        if pt.y > self.ymax {
            self.ymax = pt.y;
        }
    }
    #[inline]
    pub fn size(&self) -> i32 {
        (self.xmax - self.xmin) + (self.ymax - self.ymin)
    }
    pub fn center(&self) -> SPoint {
        if self.is_empty() {
            SPoint::default()
        } else {
            SPoint::new(self.xmin + (self.xmax - self.xmin) / 2, self.ymin + (self.ymax - self.ymin) / 2)
        }
    }
    /// Interpolate between two rects: c1 + ratio * (c2 - c1), ratio is 16.16 fixed.
    pub fn interpolate(c1: &SRect, c2: &SRect, ratio: i32) -> SRect {
        SRect {
            xmin: c1.xmin.wrapping_add(fmul(ratio, c2.xmin.wrapping_sub(c1.xmin))),
            xmax: c1.xmax.wrapping_add(fmul(ratio, c2.xmax.wrapping_sub(c1.xmax))),
            ymin: c1.ymin.wrapping_add(fmul(ratio, c2.ymin.wrapping_sub(c1.ymin))),
            ymax: c1.ymax.wrapping_add(fmul(ratio, c2.ymax.wrapping_sub(c1.ymax))),
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Matrix {
    pub a: i32,
    pub b: i32,
    pub c: i32,
    pub d: i32,
    pub tx: i32,
    pub ty: i32,
}

impl Default for Matrix {
    fn default() -> Self {
        Self { a: FIXED_1, b: 0, c: 0, d: FIXED_1, tx: 0, ty: 0 }
    }
}

impl Matrix {
    pub const fn new(a: i32, b: i32, c: i32, d: i32, tx: i32, ty: i32) -> Self {
        Self { a, b, c, d, tx, ty }
    }
    pub fn identity() -> Self {
        Self::default()
    }
    pub fn make_identity(&mut self) {
        *self = Self::default();
    }
    pub fn make_rotate(&mut self, degrees: i32) {
        let a = fixed_cos(degrees);
        let b = fixed_sin(degrees);
        self.a = a;
        self.b = b;
        self.c = -b;
        self.d = a;
        self.tx = 0;
        self.ty = 0;
    }
    pub fn make_scale(&mut self, sx: i32, sy: i32) {
        *self = Self::new(sx, 0, 0, sy, 0, 0);
    }
    pub fn make_translate(&mut self, dx: i32, dy: i32) {
        *self = Self::new(FIXED_1, 0, 0, FIXED_1, dx, dy);
    }
    #[inline]
    pub fn transform_point(&self, p: SPoint) -> SPoint {
        let mut x = fmul(self.a, p.x).wrapping_add(self.tx);
        if self.c != 0 {
            x = x.wrapping_add(fmul(self.c, p.y));
        }
        let mut y = fmul(self.d, p.y).wrapping_add(self.ty);
        if self.b != 0 {
            y = y.wrapping_add(fmul(self.b, p.x));
        }
        SPoint::new(x, y)
    }
    #[inline]
    pub fn delta_transform_point(&self, p: SPoint) -> SPoint {
        let mut x = fmul(self.a, p.x);
        if self.c != 0 {
            x = x.wrapping_add(fmul(self.c, p.y));
        }
        let mut y = fmul(self.d, p.y);
        if self.b != 0 {
            y = y.wrapping_add(fmul(self.b, p.x));
        }
        SPoint::new(x, y)
    }
    pub fn transform_rect(&self, r: &SRect) -> SRect {
        if r.is_empty() {
            return SRect::empty();
        }
        let mut dst = SRect::empty();
        let corners = [
            SPoint::new(r.xmin, r.ymin),
            SPoint::new(r.xmax, r.ymin),
            SPoint::new(r.xmax, r.ymax),
            SPoint::new(r.xmin, r.ymax),
        ];
        for c in corners {
            dst.union_point(self.transform_point(c));
        }
        dst
    }
    pub fn transform_thickness(&self, t: i32) -> i32 {
        let pt = self.delta_transform_point(SPoint::new(t, t));
        let mut thick = fmul(FIXED_SQRT2 / 2, pt.length());
        if t > 0 {
            thick = thick.max(1);
        }
        thick
    }
    /// Compose: apply m1 first, then m2 (matches SwfDotNet `Matrix.Concat`).
    pub fn concat(m1: &Matrix, m2: &Matrix) -> Matrix {
        let mut dst = Matrix::new(0, 0, 0, 0, 0, 0);
        dst.a = fmul(m1.a, m2.a);
        dst.d = fmul(m1.d, m2.d);
        dst.b = 0;
        dst.c = 0;
        dst.tx = fmul(m1.tx, m2.a).wrapping_add(m2.tx);
        dst.ty = fmul(m1.ty, m2.d).wrapping_add(m2.ty);
        if m1.b != 0 || m1.c != 0 || m2.b != 0 || m2.c != 0 {
            dst.a = dst.a.wrapping_add(fmul(m1.b, m2.c));
            dst.d = dst.d.wrapping_add(fmul(m1.c, m2.b));
            dst.b = dst.b.wrapping_add(fmul(m1.a, m2.b)).wrapping_add(fmul(m1.b, m2.d));
            dst.c = dst.c.wrapping_add(fmul(m1.c, m2.a)).wrapping_add(fmul(m1.d, m2.c));
            dst.tx = dst.tx.wrapping_add(fmul(m1.ty, m2.c));
            dst.ty = dst.ty.wrapping_add(fmul(m1.tx, m2.b));
        }
        dst
    }
    pub fn invert(m: &Matrix) -> Matrix {
        let mut dst = Matrix::new(0, 0, 0, 0, 0, 0);
        if m.b == 0 && m.c == 0 {
            dst.a = fdiv(FIXED_1, m.a);
            dst.d = fdiv(FIXED_1, m.d);
            dst.b = 0;
            dst.c = 0;
            dst.tx = fmul(dst.a, m.tx).wrapping_neg();
            dst.ty = fmul(dst.d, m.ty).wrapping_neg();
            return dst;
        }
        let mut bits = m.a.wrapping_abs() | m.b.wrapping_abs() | m.c.wrapping_abs() | m.d.wrapping_abs();
        if bits == 0 {
            return Matrix::identity();
        }
        let mut nbits = 0i32;
        while (bits & 0xFF00_0000u32 as i32) == 0 {
            bits = bits.wrapping_shl(6);
            nbits += 6;
            if nbits > 64 {
                break;
            }
        }
        while (bits & 0xE000_0000u32 as i32) == 0 {
            bits = bits.wrapping_shl(1);
            nbits += 1;
            if nbits > 64 {
                break;
            }
        }
        let mut bp = 2 * (32 - nbits) - 32;
        let det;
        if bp <= 0 {
            bp = 0;
            det = (m.a as i64 * m.d as i64 - m.b as i64 * m.c as i64) as i32;
        } else {
            det = fp_mul(m.a, m.d, bp as u32).wrapping_sub(fp_mul(m.b, m.c, bp as u32));
        }
        if det == 0 {
            return Matrix::identity();
        }
        let s = 16 - bp;
        let shift = |v: i32| -> i32 {
            if s >= 0 {
                v.wrapping_shl(s as u32)
            } else {
                v.wrapping_shr((-s) as u32)
            }
        };
        dst.a = fdiv(shift(m.d), det);
        dst.b = fdiv(shift(m.b), det).wrapping_neg();
        dst.c = fdiv(shift(m.c), det).wrapping_neg();
        dst.d = fdiv(shift(m.a), det);
        let pt = dst.delta_transform_point(SPoint::new(m.tx, m.ty));
        dst.tx = pt.x.wrapping_neg();
        dst.ty = pt.y.wrapping_neg();
        dst
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ColorTransform {
    pub flags: i32,
    pub aa: i16,
    pub ab: i16,
    pub ra: i16,
    pub rb: i16,
    pub ga: i16,
    pub gb: i16,
    pub ba: i16,
    pub bb: i16,
}

impl Default for ColorTransform {
    fn default() -> Self {
        Self::identity()
    }
}

impl ColorTransform {
    pub const fn identity() -> Self {
        Self {
            flags: 0,
            aa: 256,
            ab: 0,
            ra: 256,
            rb: 0,
            ga: 256,
            gb: 0,
            ba: 256,
            bb: 0,
        }
    }
    pub fn clear(&mut self) {
        *self = Self::identity();
    }
    pub fn has_transform(&self) -> bool {
        self.flags != 0
    }
    pub fn calc_flags(&mut self) {
        self.flags = 0;
        if self.aa != 256 || self.ra != 256 || self.ga != 256 || self.ba != 256 {
            self.flags |= 1;
        }
        if self.ab != 0 || self.rb != 0 || self.gb != 0 || self.bb != 0 {
            self.flags |= 2;
        }
    }
    #[inline]
    pub fn apply_channel(x: i32, a: i32, b: i32) -> i32 {
        let v = ((x * a) >> 8) + b;
        if (v & 0xFF00) == 0 {
            v
        } else if v > 0 {
            255
        } else {
            0
        }
    }
    #[inline]
    pub fn apply_argb(&self, argb: u32) -> u32 {
        let a = (argb >> 24) & 0xFF;
        let r = (argb >> 16) & 0xFF;
        let g = (argb >> 8) & 0xFF;
        let b = argb & 0xFF;
        let a = Self::apply_channel(a as i32, self.aa as i32, self.ab as i32) as u32;
        let r = Self::apply_channel(r as i32, self.ra as i32, self.rb as i32) as u32;
        let g = Self::apply_channel(g as i32, self.ga as i32, self.gb as i32) as u32;
        let b = Self::apply_channel(b as i32, self.ba as i32, self.bb as i32) as u32;
        (a << 24) | (r << 16) | (g << 8) | b
    }
    /// Compose: apply `child` first, then `self` (matches C# `this.Concat(ref cx)`).
    pub fn concat(&mut self, child: &ColorTransform) {
        if child.flags == 0 {
            return;
        }
        if self.flags == 0 {
            *self = *child;
            return;
        }
        self.ab = self.ab.wrapping_add(((self.aa as i32 * child.ab as i32) >> 8) as i16);
        self.aa = ((self.aa as i32 * child.aa as i32) >> 8) as i16;
        self.rb = self.rb.wrapping_add(((self.ra as i32 * child.rb as i32) >> 8) as i16);
        self.ra = ((self.ra as i32 * child.ra as i32) >> 8) as i16;
        self.gb = self.gb.wrapping_add(((self.ga as i32 * child.gb as i32) >> 8) as i16);
        self.ga = ((self.ga as i32 * child.ga as i32) >> 8) as i16;
        self.bb = self.bb.wrapping_add(((self.ba as i32 * child.bb as i32) >> 8) as i16);
        self.ba = ((self.ba as i32 * child.ba as i32) >> 8) as i16;
        self.calc_flags();
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct STransform {
    pub mat: Matrix,
    pub cxform: ColorTransform,
}

impl STransform {
    pub fn identity() -> Self {
        Self { mat: Matrix::identity(), cxform: ColorTransform::identity() }
    }
    pub fn clear(&mut self) {
        self.mat.make_identity();
        self.cxform.clear();
    }
    /// Apply `child` first, then `self`.
    pub fn concat(&mut self, child: &STransform) {
        self.mat = Matrix::concat(&child.mat, &self.mat);
        self.cxform.concat(&child.cxform);
    }
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Curve {
    pub anchor1: SPoint,
    pub control: SPoint,
    pub anchor2: SPoint,
    pub is_line: bool,
}

impl Curve {
    pub fn line(x1: i32, y1: i32, x2: i32, y2: i32) -> Self {
        Self {
            anchor1: SPoint::new(x1, y1),
            control: SPoint::new(
                ((x1 as i64 + x2 as i64) >> 1) as i32,
                ((y1 as i64 + y2 as i64) >> 1) as i32,
            ),
            anchor2: SPoint::new(x2, y2),
            is_line: true,
        }
    }
    pub fn from_points(pt1: SPoint, pt2: SPoint) -> Self {
        Self {
            anchor1: pt1,
            control: SPoint::average(pt1, pt2),
            anchor2: pt2,
            is_line: true,
        }
    }
    pub fn curve(x1: i32, y1: i32, cx: i32, cy: i32, x2: i32, y2: i32) -> Self {
        Self {
            anchor1: SPoint::new(x1, y1),
            control: SPoint::new(cx, cy),
            anchor2: SPoint::new(x2, y2),
            is_line: false,
        }
    }
    pub fn set_line2(&mut self, x1: i32, y1: i32, x2: i32, y2: i32, antialias: bool) {
        if !antialias {
            *self = Self::line(x1, y1, x2, y2);
            return;
        }
        self.anchor1 = SPoint::new(x1 << 2, y1 << 2);
        self.control = SPoint::new((x1.wrapping_add(x2)) << 1, (y1.wrapping_add(y2)) << 1);
        self.anchor2 = SPoint::new(x2 << 2, y2 << 2);
        self.is_line = true;
    }
    #[inline]
    pub fn flatness(&self) -> i32 {
        if self.is_line {
            return 0;
        }
        let mut dx = (((self.anchor1.x as i64 + self.anchor2.x as i64) >> 1) as i32).wrapping_sub(self.control.x);
        let mut dy = (((self.anchor1.y as i64 + self.anchor2.y as i64) >> 1) as i32).wrapping_sub(self.control.y);
        if dx < 0 {
            dx = -dx;
        }
        if dy < 0 {
            dy = -dy;
        }
        dx.wrapping_add(dy).wrapping_sub(dx.min(dy) >> 1)
    }
    pub fn bounds(&self) -> SRect {
        let mut b = SRect::new(
            self.anchor1.x.min(self.anchor2.x),
            self.anchor1.y.min(self.anchor2.y),
            self.anchor1.x.max(self.anchor2.x),
            self.anchor1.y.max(self.anchor2.y),
        );
        if !self.is_line {
            b.xmin = b.xmin.min(self.control.x);
            b.xmax = b.xmax.max(self.control.x);
            b.ymin = b.ymin.min(self.control.y);
            b.ymax = b.ymax.max(self.control.y);
        }
        b
    }
    pub fn divide(&self) -> (Curve, Curve) {
        let control1 = SPoint::average(self.control, self.anchor1);
        let control2 = SPoint::average(self.anchor2, self.control);
        let new_anchor = SPoint::average(control2, control1);
        let d1 = Curve { anchor1: self.anchor1, control: control1, anchor2: new_anchor, is_line: self.is_line };
        let d2 = Curve { anchor1: new_anchor, control: control2, anchor2: self.anchor2, is_line: self.is_line };
        (d1, d2)
    }
    pub fn divide_f(&self, f: i32) -> (Curve, Curve) {
        let control1 = SPoint::average_f(self.control, self.anchor1, f);
        let control2 = SPoint::average_f(self.anchor2, self.control, f);
        let new_anchor = SPoint::average_f(control2, control1, f);
        let d1 = Curve { anchor1: self.anchor1, control: control1, anchor2: new_anchor, is_line: self.is_line };
        let d2 = Curve { anchor1: new_anchor, control: control2, anchor2: self.anchor2, is_line: self.is_line };
        (d1, d2)
    }
    pub fn is_extreme(&self) -> bool {
        if self.is_line {
            return false;
        }
        let mid = SPoint::average(self.anchor1, self.anchor2);
        let dc = SPoint::fast_distance(self.control, mid);
        if dc <= 6 {
            return false;
        }
        let da = SPoint::fast_distance(self.anchor1, self.anchor2);
        2 * dc > da
    }
    pub fn adjust(&self, pt1: SPoint, pt2: SPoint) -> Curve {
        let src_dist = SPoint::distance(self.anchor1, self.anchor2);
        let ratio = if src_dist > 0 {
            fdiv(SPoint::distance(pt1, pt2), src_dist)
        } else {
            FIXED_1
        };
        let mut v1 = self.control.sub(self.anchor1);
        let mut v2 = self.control.sub(self.anchor2);
        let control = if v1.fast_length() > v2.fast_length() {
            v1.scale(ratio);
            v1.add(pt1)
        } else {
            v2.scale(ratio);
            v2.add(pt2)
        };
        Curve { anchor1: pt1, control, anchor2: pt2, is_line: false }
    }
    pub fn reverse(&mut self) {
        std::mem::swap(&mut self.anchor1, &mut self.anchor2);
    }
    pub fn interpolate(c1: &Curve, c2: &Curve, ratio: i32) -> Curve {
        Curve {
            anchor1: SPoint::average_f(c2.anchor1, c1.anchor1, ratio),
            anchor2: SPoint::average_f(c2.anchor2, c1.anchor2, ratio),
            control: SPoint::average_f(c2.control, c1.control, ratio),
            is_line: c1.is_line && c2.is_line,
        }
    }
    /// Horizontal ray intersection test used for shape hit testing.
    pub fn xray_sect(&self, pt: SPoint, depth: i32) -> bool {
        let bounds = self.bounds();
        if bounds.xmax < pt.x || bounds.ymin > pt.y || bounds.ymax <= pt.y {
            return false;
        }
        if bounds.point_in(pt) && depth < 12 && bounds.size() > 4 {
            let (a, b) = self.divide();
            return a.xray_sect(pt, depth + 1) || b.xray_sect(pt, depth + 1);
        }
        let mut ymin = self.anchor1.y;
        let mut ymax = self.anchor2.y;
        if ymin == ymax {
            return false;
        }
        if ymin > ymax {
            std::mem::swap(&mut ymin, &mut ymax);
        }
        pt.y >= ymin && pt.y < ymax
    }
}
