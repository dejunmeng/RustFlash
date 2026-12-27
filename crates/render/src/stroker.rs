//! Curve stroker: converts outline curves into filled edge polygons for both
//! hairlines (1..3 pixel) and thick strokes (round joins and caps), a direct
//! port of the C# `SStroker`.

use crate::geom::{fdiv, fixed_cos, fmul, Curve, SPoint, FIXED_1};
use crate::shapes::{EdgeDef, ObjectCache, OutlineSeg, StrokeOutline, FILL_WINDING};

const F360: i32 = 360 << 16;
const F180: i32 = 180 << 16;
const F1: i32 = 1 << 16;
const F44: i32 = 44 << 16;
const F45: i32 = 45 << 16;

pub struct Stroker {
    pub antialias: bool,
    pub preclip: bool,
    pub edges: Vec<EdgeDef>,
    color: Option<usize>,
    color2: Option<usize>,
    is_thick: bool,
    line_thickness: i32,
    stroke_inited: bool,
    stroke_depth: i32,
    l_start_pt: SPoint,
    start_origin: SPoint,
    r_start_pt: SPoint,
    l_cur_pt: SPoint,
    cur_origin: SPoint,
    r_cur_pt: SPoint,
    cur_pt: SPoint,
    pub fill_rule: u8,
    /// Contour identifier stamped on emitted edges.
    pub contour: u32,
    /// Mark emitted edges as stroke edges and record the full outline polygon
    /// (horizontal segments included) for the GPU renderer.
    pub is_stroke: bool,
    pub record_outline: bool,
    pub outline: Vec<OutlineSeg>,
}

impl Stroker {
    pub fn new(antialias: bool) -> Self {
        Self {
            antialias,
            preclip: false,
            edges: Vec::new(),
            color: None,
            color2: None,
            is_thick: false,
            line_thickness: 1,
            stroke_inited: false,
            stroke_depth: 0,
            l_start_pt: SPoint::default(),
            start_origin: SPoint::default(),
            r_start_pt: SPoint::default(),
            l_cur_pt: SPoint::default(),
            cur_origin: SPoint::default(),
            r_cur_pt: SPoint::default(),
            cur_pt: SPoint::new(i32::MIN, i32::MIN),
            fill_rule: FILL_WINDING,
            contour: 0,
            is_stroke: false,
            record_outline: false,
            outline: Vec::new(),
        }
    }

    pub fn set_fill_color(&mut self, c1: Option<usize>, c2: Option<usize>) {
        self.color = c1;
        self.color2 = c2;
    }

    pub fn begin_stroke(&mut self, thickness: i32, c: Option<usize>) {
        self.stroke_inited = false;
        self.line_thickness = (if self.antialias { 4 } else { 1 }).max(thickness);
        self.is_thick = self.line_thickness > 3;
        self.color = c;
        self.cur_pt = SPoint::new(i32::MIN, i32::MIN);
        self.fill_rule = FILL_WINDING;
    }

    fn push_edge(&mut self, c: Curve, dir: i8) {
        let is_line = c.flatness() <= 1;
        self.edges.push(EdgeDef {
            a1: c.anchor1,
            ctrl: c.control,
            a2: c.anchor2,
            is_line,
            fill_rule: self.fill_rule,
            dir,
            color1: self.color,
            color2: self.color2,
            contour: self.contour,
            is_stroke: self.is_stroke,
        });
        if self.record_outline {
            let (s, e) = if dir >= 0 { (c.anchor1, c.anchor2) } else { (c.anchor2, c.anchor1) };
            self.outline.push(OutlineSeg { s, ctrl: c.control, e, is_line });
        }
    }

    /// Move the recorded outline polygons and raster edges into the cache.
    pub fn flush(&mut self, cache: &mut ObjectCache) {
        cache.edges.append(&mut self.edges);
        if !self.outline.is_empty() {
            let segs = std::mem::take(&mut self.outline);
            cache.strokes.push(StrokeOutline { color: self.color, segs });
        }
    }

    fn add_edge(&mut self, pt1: SPoint, pt2: SPoint) {
        let c = Curve::from_points(pt1, pt2);
        self.add_curve(c);
    }

    pub fn add_curve(&mut self, src: Curve) {
        let mut c = src;
        let dir: i8;
        if c.anchor1.y <= c.anchor2.y {
            dir = 1;
        } else {
            dir = -1;
            std::mem::swap(&mut c.anchor1, &mut c.anchor2);
        }

        if !c.is_line {
            if c.control.y < c.anchor1.y || c.control.y > c.anchor2.y {
                if c.control.y < c.anchor1.y && c.anchor1.y - c.control.y < 3 {
                    c.control.y = c.anchor1.y;
                } else if c.control.y > c.anchor2.y && c.control.y - c.anchor2.y < 3 {
                    c.control.y = c.anchor2.y;
                } else {
                    let a = src.anchor1.y - 2 * src.control.y + src.anchor2.y;
                    let b = src.anchor1.y - src.control.y;
                    let (c1, c2) = src.divide_f(fdiv(b, a));
                    if self.stroke_depth < 16 {
                        self.stroke_depth += 1;
                        self.add_curve(c1);
                        self.add_curve(c2);
                        self.stroke_depth -= 1;
                        return;
                    }
                }
            }
            // Split any curves that are too long
            if c.anchor2.y - c.anchor1.y > 256 {
                let (c1, c2) = src.divide();
                if self.stroke_depth < 16 {
                    self.stroke_depth += 1;
                    self.add_curve(c1);
                    self.add_curve(c2);
                    self.stroke_depth -= 1;
                    return;
                }
            }
        }

        if c.anchor1.y == c.anchor2.y {
            // Horizontal edge: the scanline rasterizer ignores it, but the GPU
            // outline polygon needs it so the contour stays closed.
            if self.record_outline && (c.anchor1.x != c.anchor2.x || c.anchor1.y != c.anchor2.y) {
                let s = SPoint::new(c.anchor1.x, c.anchor1.y);
                let e = SPoint::new(c.anchor2.x, c.anchor2.y);
                self.outline.push(OutlineSeg { s, ctrl: c.control, e, is_line: true });
            }
            return;
        }
        self.push_edge(c, dir);
    }

    fn curve_offset_x(c: &mut Curve, d: i32) {
        c.anchor1.x += d;
        c.control.x += d;
        c.anchor2.x += d;
    }
    fn curve_offset_y(c: &mut Curve, d: i32) {
        c.anchor1.y += d;
        c.control.y += d;
        c.anchor2.y += d;
    }

    fn same_sign(a: i32, b: i32) -> bool {
        if a == 0 {
            true
        } else if a > 0 {
            b >= 0
        } else {
            b <= 0
        }
    }

    fn stroke_join(&mut self, pt1: SPoint, pt2: SPoint, origin: SPoint) {
        let d = SPoint::fast_distance(pt1, pt2);
        if d > 3 {
            let mut perp_ang1 = SPoint::point_angle(pt1, origin);
            let perp_ang2 = SPoint::point_angle(pt2, origin);
            while perp_ang1 < perp_ang2 {
                perp_ang1 = perp_ang1.wrapping_add(F360);
            }
            let delta_angle = perp_ang1.wrapping_sub(perp_ang2);
            if F1 < delta_angle && delta_angle <= F180 + 1 {
                let mut n = (delta_angle + F44) / F45;
                if n < 1 {
                    n = 1;
                }
                if n > 8 {
                    n = 8;
                }
                let step_angle = -delta_angle / n;
                let mut control_len = fdiv(self.line_thickness / 2, fixed_cos(step_angle >> 1));
                if control_len == 0 {
                    control_len = self.line_thickness / 2;
                }
                let mut controls = [SPoint::default(); 8];
                let mut angle = perp_ang1 + (step_angle >> 1);
                for i in 0..n as usize {
                    controls[i] = SPoint::polar(control_len, angle, origin);
                    angle = angle.wrapping_add(step_angle);
                }
                let mut c = Curve::default();
                c.is_line = false;
                c.anchor2 = pt1;
                for i in 0..n as usize {
                    c.anchor1 = c.anchor2;
                    c.control = controls[i];
                    if i == n as usize - 1 {
                        c.anchor2 = pt2;
                    } else {
                        c.anchor2 = SPoint::average(c.control, controls[i + 1]);
                    }
                    self.add_curve(c);
                }
            } else {
                self.add_edge(pt1, pt2);
            }
        } else {
            self.add_edge(pt1, pt2);
        }
    }

    fn stroke_thick_curve(&mut self, c: &Curve) {
        if c.is_extreme() && self.stroke_depth < 5 {
            let (a, b) = c.divide();
            self.stroke_depth += 1;
            self.stroke_thick_curve(&a);
            self.stroke_thick_curve(&b);
            self.stroke_depth -= 1;
            return;
        }
        let t = self.line_thickness / 2;
        let mut perp1 = SPoint::new(c.control.y.wrapping_sub(c.anchor1.y), c.anchor1.x.wrapping_sub(c.control.x));
        if perp1.x == 0 && perp1.y == 0 {
            perp1.x = c.anchor2.y.wrapping_sub(c.anchor1.y);
            perp1.y = c.anchor1.x.wrapping_sub(c.anchor2.x);
        }
        perp1.normalize(t);
        let perp2 = if c.is_line {
            perp1
        } else {
            let mut p2 = SPoint::new(c.anchor2.y.wrapping_sub(c.control.y), c.control.x.wrapping_sub(c.anchor2.x));
            if p2.x == 0 && p2.y == 0 {
                p2.x = c.anchor2.y.wrapping_sub(c.anchor1.y);
                p2.y = c.anchor1.x.wrapping_sub(c.anchor2.x);
            }
            p2.normalize(t);
            p2
        };
        let l1 = c.anchor1.add(perp1);
        let l2 = c.anchor2.add(perp2);
        let r1 = c.anchor1.sub(perp1);
        let r2 = c.anchor2.sub(perp2);
        if c.is_line {
            self.add_edge(l2, l1);
            self.add_edge(r1, r2);
        } else {
            let mut c1 = c.adjust(l1, l2);
            c1.reverse();
            self.add_curve(c1);
            let c2 = c.adjust(r1, r2);
            self.add_curve(c2);
        }
        if !self.stroke_inited {
            self.l_start_pt = l1;
            self.start_origin = c.anchor1;
            self.r_start_pt = r1;
            self.stroke_inited = true;
        } else {
            self.stroke_join(l1, self.l_cur_pt, self.cur_origin);
            self.stroke_join(self.r_cur_pt, r1, self.cur_origin);
        }
        self.l_cur_pt = l2;
        self.cur_origin = c.anchor2;
        self.r_cur_pt = r2;
    }

    fn stroke_thin_line(&mut self, c: &Curve) {
        let perp = SPoint::new(c.anchor2.y.wrapping_sub(c.anchor1.y), c.anchor1.x.wrapping_sub(c.anchor2.x));
        let mut l1 = c.anchor1;
        let mut r1 = c.anchor1;
        let mut l2 = c.anchor2;
        let mut r2 = c.anchor2;
        let mostly_v = perp.x.abs() > perp.y.abs();
        let sign = |v: i32| -> i32 {
            if v > 0 {
                1
            } else if v < 0 {
                -1
            } else {
                0
            }
        };
        match self.line_thickness {
            1 => {
                if mostly_v {
                    let d = sign(perp.x);
                    if d > 0 {
                        l1.x += d;
                        l2.x += d;
                    } else {
                        r1.x -= d;
                        r2.x -= d;
                    }
                } else {
                    let d = sign(perp.y);
                    if d > 0 {
                        l1.y += d;
                        l2.y += d;
                    } else {
                        r1.y -= d;
                        r2.y -= d;
                    }
                }
            }
            2 => {
                if mostly_v {
                    let d = sign(perp.x);
                    l1.x += d;
                    l2.x += d;
                    r1.x -= d;
                    r2.x -= d;
                } else {
                    let d = sign(perp.y);
                    l1.y += d;
                    l2.y += d;
                    r1.y -= d;
                    r2.y -= d;
                }
            }
            _ => {
                if mostly_v {
                    let mut d = sign(perp.x);
                    l1.x += d;
                    l2.x += d;
                    d *= 2;
                    r1.x -= d;
                    r2.x -= d;
                } else {
                    let mut d = sign(perp.y);
                    l1.y += d;
                    l2.y += d;
                    d *= 2;
                    r1.y -= d;
                    r2.y -= d;
                }
            }
        }
        self.add_edge(l2, l1);
        self.add_edge(r1, r2);
        if !self.stroke_inited {
            self.l_start_pt = l1;
            self.start_origin = c.anchor1;
            self.r_start_pt = r1;
            self.stroke_inited = true;
        } else {
            self.add_edge(l1, self.l_cur_pt);
            self.add_edge(self.r_cur_pt, r1);
        }
        self.l_cur_pt = l2;
        self.cur_origin = c.anchor2;
        self.r_cur_pt = r2;
    }

    fn stroke_thin_curve(&mut self, c: &Curve) {
        if c.flatness() > 2 {
            let perp1 = SPoint::new(c.control.y.wrapping_sub(c.anchor1.y), c.anchor1.x.wrapping_sub(c.control.x));
            let perp2 = SPoint::new(c.anchor2.y.wrapping_sub(c.control.y), c.control.x.wrapping_sub(c.anchor2.x));
            let mostly_v1 = perp1.x.abs() > perp1.y.abs();
            let mostly_v2 = perp2.x.abs() > perp2.y.abs();
            if mostly_v1 != mostly_v2 || !Self::same_sign(perp1.x, perp2.x) || !Self::same_sign(perp1.y, perp2.y) {
                if self.stroke_depth < 16 {
                    let (a, b) = c.divide();
                    self.stroke_depth += 1;
                    self.stroke_thin_curve(&a);
                    self.stroke_thin_curve(&b);
                    self.stroke_depth -= 1;
                    return;
                }
            }
        }
        let perp = SPoint::new(c.anchor2.y.wrapping_sub(c.anchor1.y), c.anchor1.x.wrapping_sub(c.anchor2.x));
        let mut cl = *c;
        let mut cr = *c;
        let mostly_v = perp.x.abs() > perp.y.abs();
        let sign = |v: i32| -> i32 {
            if v > 0 {
                1
            } else if v < 0 {
                -1
            } else {
                0
            }
        };
        match self.line_thickness {
            1 => {
                if mostly_v {
                    let d = sign(perp.x);
                    if d > 0 {
                        Self::curve_offset_x(&mut cl, d);
                    } else {
                        Self::curve_offset_x(&mut cr, -d);
                    }
                } else {
                    let d = sign(perp.y);
                    if d > 0 {
                        Self::curve_offset_y(&mut cl, d);
                    } else {
                        Self::curve_offset_y(&mut cr, -d);
                    }
                }
            }
            2 => {
                if mostly_v {
                    let d = sign(perp.x);
                    Self::curve_offset_x(&mut cl, d);
                    Self::curve_offset_x(&mut cr, -d);
                } else {
                    let d = sign(perp.y);
                    Self::curve_offset_y(&mut cl, d);
                    Self::curve_offset_y(&mut cr, -d);
                }
            }
            _ => {
                if mostly_v {
                    let d = sign(perp.x);
                    Self::curve_offset_x(&mut cl, d);
                    Self::curve_offset_x(&mut cr, -2 * d);
                } else {
                    let d = sign(perp.y);
                    Self::curve_offset_y(&mut cl, d);
                    Self::curve_offset_y(&mut cr, -2 * d);
                }
            }
        }
        let mut tmp = cl;
        tmp.reverse();
        self.add_curve(tmp);
        self.add_curve(cr);
        if !self.stroke_inited {
            self.l_start_pt = cl.anchor1;
            self.start_origin = c.anchor1;
            self.r_start_pt = cr.anchor1;
            self.stroke_inited = true;
        } else {
            self.add_edge(cl.anchor1, self.l_cur_pt);
            self.add_edge(self.r_cur_pt, cr.anchor1);
        }
        self.l_cur_pt = cl.anchor2;
        self.cur_origin = c.anchor2;
        self.r_cur_pt = cr.anchor2;
    }

    pub fn add_stroke_curve(&mut self, c: Curve) {
        if c.anchor1.x == c.anchor2.x
            && c.anchor1.y == c.anchor2.y
            && c.anchor1.x == c.control.x
            && c.anchor1.y == c.control.y
        {
            return;
        }
        if !self.is_thick {
            if c.is_line {
                self.stroke_thin_line(&c);
            } else {
                self.stroke_thin_curve(&c);
            }
        } else if self.antialias && c.is_line {
            let mut c2 = c;
            if self.line_thickness == 4 || self.line_thickness == 12 {
                if c2.anchor1.x == c2.anchor2.x && (c2.anchor1.y - c2.anchor2.y).abs() > 12 {
                    c2.anchor1.x = (c2.anchor1.x & !3) + 2;
                    c2.anchor2.x = c2.anchor1.x;
                } else if c2.anchor1.y == c2.anchor2.y && (c2.anchor1.x - c2.anchor2.x).abs() > 12 {
                    c2.anchor1.y = (c2.anchor1.y & !3) + 2;
                    c2.anchor2.y = c2.anchor1.y;
                }
            } else if self.line_thickness == 8 {
                if c2.anchor1.x == c2.anchor2.x && (c2.anchor1.y - c2.anchor2.y).abs() > 12 {
                    c2.anchor1.x = (c2.anchor1.x + 2) & !3;
                    c2.anchor2.x = c2.anchor1.x;
                } else if c2.anchor1.y == c2.anchor2.y && (c2.anchor1.x - c2.anchor2.x).abs() > 12 {
                    c2.anchor1.y = (c2.anchor1.y + 2) & !3;
                    c2.anchor2.y = c2.anchor1.y;
                }
            }
            self.stroke_thick_curve(&c2);
        } else {
            self.stroke_thick_curve(&c);
        }
        self.cur_pt = c.anchor2;
    }

    pub fn end_stroke(&mut self) {
        if self.stroke_inited {
            if self.start_origin == self.cur_origin {
                if !self.is_thick {
                    self.add_edge(self.l_start_pt, self.l_cur_pt);
                    self.add_edge(self.r_cur_pt, self.r_start_pt);
                } else {
                    self.stroke_join(self.l_start_pt, self.l_cur_pt, self.cur_origin);
                    self.stroke_join(self.r_cur_pt, self.r_start_pt, self.cur_origin);
                }
            } else if !self.is_thick {
                self.add_edge(self.l_start_pt, self.r_start_pt);
                self.add_edge(self.r_cur_pt, self.l_cur_pt);
            } else {
                self.stroke_join(self.l_start_pt, self.r_start_pt, self.start_origin);
                self.stroke_join(self.r_cur_pt, self.l_cur_pt, self.cur_origin);
            }
        } else if self.cur_pt.x != i32::MIN {
            let t = self.line_thickness / 2;
            let mut pt1 = self.cur_pt;
            let mut pt2 = self.cur_pt;
            pt1.y -= t;
            pt2.y += self.line_thickness - t;
            if !self.is_thick {
                pt1.x -= t;
                pt2.x -= t;
                self.add_edge(pt1, pt2);
                pt1.x += self.line_thickness - t;
                pt2.x += self.line_thickness - t;
                self.add_edge(pt2, pt1);
            } else {
                self.stroke_join(pt1, pt2, self.cur_pt);
                self.stroke_join(pt2, pt1, self.cur_pt);
            }
        }
        // Reset stroke context
        self.stroke_inited = false;
        self.cur_pt = SPoint::new(i32::MIN, i32::MIN);
        let _ = FIXED_1;
    }
}
