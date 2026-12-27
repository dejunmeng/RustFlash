//! Pixel Bender CPU interpreter: executes a parsed shader once per pixel.
//!
//! Register model: two banks (`f` float, `i` int), each entry holding up
//! to 16 scalar slots — channels r/g/b/a use slots 0..4 and matrix
//! channels m2x2/m3x3/m4x4 use slots 0..4/0..9/0..16 of the same entry.
//!
//! Operand semantics follow Ruffle's `naga-pixelbender` backend: most
//! binary ops read the destination as their first operand (`dst = dst +
//! src`), comparisons write `i0.r`, and `if` tests an integer channel.

use super::pbj_parser::{
    Channel, Metadata, Opcode, Operation, Param, PbShader, PbType, PbTypeKind, Qualifier, Reg,
    RegKind, OUT_COORD_NAME,
};

/// A sampled input image (float RGBA per pixel).
#[derive(Clone)]
pub struct PbImage {
    pub width: u32,
    pub height: u32,
    /// RGBA float rows.
    pub pixels: Vec<[f32; 4]>,
}

impl PbImage {
    pub fn pixel(&self, x: u32, y: u32) -> [f32; 4] {
        let x = x.min(self.width.saturating_sub(1)) as usize;
        let y = y.min(self.height.saturating_sub(1)) as usize;
        self.pixels
            .get(y * self.width as usize + x)
            .copied()
            .unwrap_or([0.0; 4])
    }
}

/// A texture operand's sampler state.
#[derive(Clone, Copy, Debug)]
pub struct PbSampler {
    pub tf: u8,
    pub wrap: bool,
    pub linear: bool,
}

const MAX_REGS: usize = 512;

struct Vm {
    fregs: Vec<[f32; 16]>,
    iregs: Vec<[i32; 4]>,
}

impl Vm {
    fn new() -> Vm {
        Vm {
            fregs: vec![[0.0; 16]; MAX_REGS],
            iregs: vec![[0; 4]; MAX_REGS],
        }
    }

    fn fget(&self, reg: &Reg, channel: Channel) -> f32 {
        let idx = reg.index as usize;
        if idx >= MAX_REGS {
            return 0.0;
        }
        self.fregs[idx][channel as usize]
    }

    fn fset(&mut self, reg: &Reg, channel: Channel, v: f32) {
        let idx = reg.index as usize;
        if idx < MAX_REGS {
            self.fregs[idx][channel as usize] = v;
        }
    }

    fn iget(&self, reg: &Reg, channel: Channel) -> i32 {
        let idx = reg.index as usize;
        if idx >= MAX_REGS {
            return 0;
        }
        self.iregs[idx][channel as usize]
    }

    fn iset(&mut self, reg: &Reg, channel: Channel, v: i32) {
        let idx = reg.index as usize;
        if idx < MAX_REGS {
            self.iregs[idx][channel as usize] = v;
        }
    }

    fn read_f(&self, reg: &Reg) -> Vec<f32> {
        let mut out = Vec::new();
        let idx = reg.index as usize;
        for &c in reg.channels.iter() {
            if idx >= MAX_REGS {
                out.push(0.0);
                continue;
            }
            match c {
                Channel::M2x2 => out.extend_from_slice(&self.fregs[idx][0..4]),
                Channel::M3x3 => out.extend_from_slice(&self.fregs[idx][0..9]),
                Channel::M4x4 => out.extend_from_slice(&self.fregs[idx][0..16]),
                _ => out.push(self.fregs[idx][c as usize]),
            }
        }
        out
    }

    fn read_i(&self, reg: &Reg) -> Vec<i32> {
        reg.channels
            .iter()
            .map(|&c| self.iget(reg, c))
            .collect::<Vec<_>>()
    }

    fn write_f(&mut self, reg: &Reg, vals: &[f32]) {
        let idx = reg.index as usize;
        let mut slot = 0usize;
        for &c in reg.channels.iter() {
            if idx >= MAX_REGS {
                break;
            }
            match c {
                Channel::M2x2 | Channel::M3x3 | Channel::M4x4 => {
                    let take = match c {
                        Channel::M2x2 => 4,
                        Channel::M3x3 => 9,
                        _ => 16,
                    };
                    for i in 0..take {
                        self.fregs[idx][i] = vals.get(slot + i).copied().unwrap_or(0.0);
                    }
                    slot += take;
                }
                _ => {
                    self.fregs[idx][c as usize] = vals.get(slot).copied().unwrap_or(0.0);
                    slot += 1;
                }
            }
        }
    }

    fn write_i(&mut self, reg: &Reg, vals: &[i32]) {
        for (slot, &c) in reg.channels.iter().enumerate() {
            let v = vals.get(slot).copied().unwrap_or(0);
            self.iset(reg, c, v);
        }
    }

    /// Read a source operand. Int registers are read as floats for the
    /// arithmetic paths.
    fn src_f(&self, reg: &Reg) -> Vec<f32> {
        if reg.kind == RegKind::Int {
            self.read_i(reg).iter().map(|&v| v as f32).collect()
        } else {
            self.read_f(reg)
        }
    }

    fn src_i(&self, reg: &Reg) -> Vec<i32> {
        if reg.kind == RegKind::Float {
            self.read_f(reg).iter().map(|&v| v as i32).collect()
        } else {
            self.read_i(reg)
        }
    }
}

fn zip2(a: &[f32], b: &[f32], f: impl Fn(f32, f32) -> f32) -> Vec<f32> {
    let n = a.len().max(b.len());
    (0..n)
        .map(|i| {
            let x = a.get(i).copied().unwrap_or(0.0);
            let y = b.get(i).copied().unwrap_or(0.0);
            f(x, y)
        })
        .collect()
}

fn unary(a: &[f32], f: impl Fn(f32) -> f32) -> Vec<f32> {
    a.iter().map(|&v| f(v)).collect()
}

/// A single input value placed into a register by the shader parameters.
pub struct PbBoundValue {
    pub name: String,
    pub value: PbType,
}

fn find_meta<'a>(meta: &'a [Metadata], key: &str) -> Option<&'a PbType> {
    meta.iter().find(|m| m.key == key).map(|m| &m.value)
}

/// The default value of a parameter: its `defaultValue` metadata when
/// present, otherwise zero.
pub fn default_value(param_type: PbTypeKind, meta: &[Metadata]) -> PbType {
    if let Some(v) = find_meta(meta, "defaultValue") {
        return v.clone();
    }
    use PbTypeKind::*;
    match param_type {
        Float => PbType::Float(0.0),
        Float2 => PbType::Float2(0.0, 0.0),
        Float3 => PbType::Float3(0.0, 0.0, 0.0),
        Float4 => PbType::Float4(0.0, 0.0, 0.0, 0.0),
        Float2x2 => PbType::Float2x2([0.0; 4]),
        Float3x3 => PbType::Float3x3([0.0; 9]),
        Float4x4 => PbType::Float4x4([0.0; 16]),
        Int => PbType::Int(0),
        Int2 => PbType::Int2(0, 0),
        Int3 => PbType::Int3(0, 0, 0),
        Int4 => PbType::Int4(0, 0, 0, 0),
        Str => PbType::Str(String::new()),
        Bool => PbType::Bool(0),
        Bool2 => PbType::Bool2(0, 0),
        Bool3 => PbType::Bool3(0, 0, 0),
        Bool4 => PbType::Bool4(0, 0, 0, 0),
    }
}

fn type_scalars(v: &PbType) -> Vec<f32> {
    use PbType::*;
    match v {
        Float(a) => vec![*a],
        Float2(a, b) => vec![*a, *b],
        Float3(a, b, c) => vec![*a, *b, *c],
        Float4(a, b, c, d) => vec![*a, *b, *c, *d],
        Float2x2(a) => a.to_vec(),
        Float3x3(a) => a.to_vec(),
        Float4x4(a) => a.to_vec(),
        Int(a) => vec![*a as f32],
        Int2(a, b) => vec![*a as f32, *b as f32],
        Int3(a, b, c) => vec![*a as f32, *b as f32, *c as f32],
        Int4(a, b, c, d) => vec![*a as f32, *b as f32, *c as f32, *d as f32],
        Str(_) => vec![],
        Bool(a) => vec![*a as f32],
        Bool2(a, b) => vec![*a as f32, *b as f32],
        Bool3(a, b, c) => vec![*a as f32, *b as f32, *c as f32],
        Bool4(a, b, c, d) => vec![*a as f32, *b as f32, *c as f32, *d as f32],
    }
}

/// Register indices actually touched by a shader — used to reset only
/// those between pixels instead of the whole 512-entry banks (the
/// per-pixel clear dominated BlurredFocus's runtime).
fn used_regs(shader: &PbShader) -> (Vec<usize>, Vec<usize>) {
    let mut f = Vec::new();
    let mut i = Vec::new();
    let mut push = |kind: &RegKind, index: u32, f: &mut Vec<usize>, i: &mut Vec<usize>| {
        let slot = index as usize;
        if slot >= MAX_REGS {
            return;
        }
        let v = if *kind == RegKind::Float { &mut *f } else { &mut *i };
        if !v.contains(&slot) {
            v.push(slot);
        }
    };
    let mut push_reg = |r: &Reg, f: &mut Vec<usize>, i: &mut Vec<usize>| {
        push(&r.kind, r.index, f, i);
    };
    for param in shader.params.iter() {
        if let Param::Normal { reg, .. } = param {
            push_reg(reg, &mut f, &mut i);
        }
    }
    for op in shader.operations.iter() {
        match op {
            Operation::Normal { dst, src, .. } => {
                push_reg(dst, &mut f, &mut i);
                push_reg(src, &mut f, &mut i);
            }
            Operation::LoadFloat { dst, .. } | Operation::LoadInt { dst, .. } => {
                push_reg(dst, &mut f, &mut i);
            }
            Operation::If { src } => push_reg(src, &mut f, &mut i),
            Operation::SampleNearest { dst, src, .. }
            | Operation::SampleLinear { dst, src, .. } => {
                push_reg(dst, &mut f, &mut i);
                push_reg(src, &mut f, &mut i);
            }
            Operation::Select {
                condition,
                src1,
                src2,
                dst,
            } => {
                push_reg(condition, &mut f, &mut i);
                push_reg(src1, &mut f, &mut i);
                push_reg(src2, &mut f, &mut i);
                push_reg(dst, &mut f, &mut i);
            }
            Operation::Nop | Operation::Else | Operation::EndIf => {}
        }
    }
    // Comparisons always write i0.r.
    if !i.contains(&0) {
        i.push(0);
    }
    (f, i)
}

/// Run the shader over `width x height` pixels. Returns the output
/// register's channels per pixel, flattened row-major.
pub fn run_shader(
    shader: &PbShader,
    values: &[(String, PbType)],
    textures: &[Option<PbImage>],
    width: u32,
    height: u32,
) -> Vec<f32> {
    let out = shader.output_reg();
    let mut out_values: Vec<f32> = Vec::new();
    let Some((out_reg, _)) = out else {
        return out_values;
    };
    let nchan = out_reg.channels.len().max(1);
    out_values.resize(nchan * (width as usize) * (height as usize), 0.0);
    let mut vm = Vm::new();
    let (used_f, used_i) = used_regs(shader);
    // Resolve parameter bindings once — the per-pixel loop only writes
    // the prepared scalars.
    let mut fixed_bindings: Vec<(&Reg, bool, Vec<f32>)> = Vec::new();
    let mut out_coord_reg: Option<&Reg> = None;
    for param in shader.params.iter() {
        if let Param::Normal {
            name,
            qualifier: Qualifier::Input,
            reg,
            param_type,
            metadata,
        } = param
        {
            if name == OUT_COORD_NAME {
                out_coord_reg = Some(reg);
                continue;
            }
            let value = values
                .iter()
                .find(|(n, _)| n == name)
                .map(|(_, v)| v.clone())
                .unwrap_or_else(|| default_value(*param_type, metadata));
            fixed_bindings.push((reg, reg.kind == RegKind::Int, type_scalars(&value)));
        }
    }
    for y in 0..height {
        for x in 0..width {
            for &idx in used_f.iter() {
                vm.fregs[idx] = [0.0; 16];
            }
            for &idx in used_i.iter() {
                vm.iregs[idx] = [0; 4];
            }
            // `outCoord()` is the pixel *center* — corpus
            // pixelbender_ordered_dither thresholds depend on the +0.5
            // offset.
            if let Some(reg) = out_coord_reg {
                let vals = [x as f32 + 0.5, y as f32 + 0.5];
                vm.write_f(reg, &vals[..reg.channels.len().min(2)]);
            }
            for (reg, is_int, scalars) in fixed_bindings.iter() {
                if *is_int {
                    let ints: Vec<i32> = scalars.iter().map(|&v| v as i32).collect();
                    vm.write_i(reg, &ints);
                } else {
                    vm.write_f(reg, scalars);
                }
            }
            exec(shader, &mut vm, textures);
            // Read the output register's channels.
            let chans = &out_reg.channels;
            let base = (y as usize) * (width as usize) * nchan + (x as usize) * nchan;
            for i in 0..nchan {
                let v = chans
                    .get(i)
                    .map(|&c| vm.fget(out_reg, c))
                    .unwrap_or(if i == 3 { 1.0 } else { 0.0 });
                out_values[base + i] = v;
            }
        }
    }
    out_values
}

/// Pack a float RGBA quad into an ARGB pixel with round-to-nearest.
pub fn argb_of(values: &[f32], base: usize) -> u32 {
    let get = |i: usize| values.get(base + i).copied().unwrap_or(if i == 3 { 1.0 } else { 0.0 });
    to_argb(get(0), get(1), get(2), get(3))
}

/// float channels -> packed ARGB with round-to-nearest.
pub fn to_argb(r: f32, g: f32, b: f32, a: f32) -> u32 {
    let q = |v: f32| -> u32 {
        if v.is_nan() {
            0
        } else {
            ((v * 255.0).round().clamp(0.0, 255.0)) as u32
        }
    };
    (q(a) << 24) | (q(r) << 16) | (q(g) << 8) | q(b)
}

fn exec(shader: &PbShader, vm: &mut Vm, textures: &[Option<PbImage>]) {
    // Conditional execution state: (depth, active, else_taken).
    let mut cond_stack: Vec<(bool, bool)> = Vec::new();
    let executing = |stack: &[(bool, bool)]| stack.iter().all(|&(active, _)| active);
    for op in &shader.operations {
        match op {
            Operation::Nop => {}
            Operation::If { src } => {
                let v = vm.src_i(src);
                let active = v.first().copied().unwrap_or(0) != 0;
                cond_stack.push((active, false));
            }
            Operation::Else => {
                if let Some(top) = cond_stack.last_mut() {
                    top.1 = true;
                    top.0 = !top.0;
                }
            }
            Operation::EndIf => {
                cond_stack.pop();
            }
            _ if !executing(&cond_stack) => {}
            Operation::LoadFloat { dst, val } => {
                let n = dst.channels.len();
                vm.write_f(dst, &vec![*val; n.max(1)]);
            }
            Operation::LoadInt { dst, val } => {
                let n = dst.channels.len();
                vm.write_i(dst, &vec![*val; n.max(1)]);
            }
            Operation::SampleNearest { dst, src, tf } | Operation::SampleLinear { dst, src, tf } => {
                let uv = vm.src_f(src);
                let u = uv.first().copied().unwrap_or(0.0);
                let v = uv.get(1).copied().unwrap_or(0.0);
                let linear = matches!(op, Operation::SampleLinear { .. });
                let sampled = textures
                    .get(*tf as usize)
                    .and_then(|t| t.as_ref())
                    .map(|img| sample(img, u, v, linear))
                    .unwrap_or([0.0, 0.0, 0.0, 1.0]);
                let mut out = vec![0.0; dst.channels.len().max(4)];
                for (i, slot) in out.iter_mut().enumerate() {
                    *slot = sampled.get(i).copied().unwrap_or(0.0);
                }
                vm.write_f(dst, &out);
            }
            Operation::Select {
                condition,
                src1,
                src2,
                dst,
            } => {
                // Ruffle: the condition is `== 1`, not merely non-zero.
                let cond = vm.src_i(condition);
                let a = vm.src_f(src1);
                let b = vm.src_f(src2);
                let vals: Vec<f32> = (0..dst.channels.len())
                    .map(|i| {
                        let c = cond.get(i).copied().unwrap_or_else(|| {
                            cond.first().copied().unwrap_or(0)
                        }) == 1;
                        let x = a.get(i).copied().unwrap_or(0.0);
                        let y = b.get(i).copied().unwrap_or(0.0);
                        if c {
                            x
                        } else {
                            y
                        }
                    })
                    .collect();
                if dst.kind == RegKind::Int {
                    let ints: Vec<i32> = vals.iter().map(|&v| v as i32).collect();
                    vm.write_i(dst, &ints);
                } else {
                    vm.write_f(dst, &vals);
                }
            }
            Operation::Normal { opcode, dst, src } => exec_normal(vm, *opcode, dst, src),
        }
    }
}

fn sample(img: &PbImage, u: f32, v: f32, linear: bool) -> [f32; 4] {
    // Pixel Bender sampling coordinates are in pixel units; Ruffle's
    // naga backend divides by the image size before the normalized
    // texture lookup.
    let w = img.width.max(1) as f32;
    let h = img.height.max(1) as f32;
    if !linear {
        let x = u.floor().clamp(0.0, w - 1.0) as u32;
        let y = v.floor().clamp(0.0, h - 1.0) as u32;
        return img.pixel(x, y);
    }
    let px = u - 0.5;
    let py = v - 0.5;
    let x0 = px.floor().clamp(0.0, w - 1.0) as u32;
    let y0 = py.floor().clamp(0.0, h - 1.0) as u32;
    let x1 = (x0 + 1).min(img.width.saturating_sub(1));
    let y1 = (y0 + 1).min(img.height.saturating_sub(1));
    let fx = px - x0 as f32;
    let fy = py - y0 as f32;
    let p00 = img.pixel(x0, y0);
    let p10 = img.pixel(x1, y0);
    let p01 = img.pixel(x0, y1);
    let p11 = img.pixel(x1, y1);
    let mut out = [0.0f32; 4];
    for c in 0..4 {
        let top = p00[c] * (1.0 - fx) + p10[c] * fx;
        let bot = p01[c] * (1.0 - fx) + p11[c] * fx;
        out[c] = top * (1.0 - fy) + bot * fy;
    }
    out
}

fn exec_normal(vm: &mut Vm, opcode: Opcode, dst: &Reg, src: &Reg) {
    use Opcode::*;
    // Comparison opcodes always store to i0.r (Ruffle/naga quirk).
    match opcode {
        Equal | NotEqual | LessThan | LessThanEqual => {
            let a = vm.src_f(dst);
            let b = vm.src_f(src);
            let first = match opcode {
                Equal => a.first().copied().unwrap_or(0.0) == b.first().copied().unwrap_or(0.0),
                NotEqual => a.first().copied().unwrap_or(0.0) != b.first().copied().unwrap_or(0.0),
                LessThan => a.first().copied().unwrap_or(0.0) < b.first().copied().unwrap_or(0.0),
                _ => a.first().copied().unwrap_or(0.0) <= b.first().copied().unwrap_or(0.0),
            };
            let cmp_reg = Reg {
                index: 0,
                channels: vec![Channel::R],
                kind: RegKind::Int,
            };
            vm.write_i(&cmp_reg, &[first as i32]);
            return;
        }
        VectorEqual | VectorNotEqual => {
            let a = vm.src_f(dst);
            let b = vm.src_f(src);
            let mut all = true;
            for i in 0..a.len().max(b.len()) {
                let x = a.get(i).copied().unwrap_or(0.0);
                let y = b.get(i).copied().unwrap_or(0.0);
                if x != y {
                    all = false;
                }
            }
            let eq = opcode == VectorEqual;
            let value = if all == eq { 1 } else { 0 };
            let cmp_reg = Reg {
                index: 0,
                channels: vec![Channel::R],
                kind: RegKind::Int,
            };
            vm.write_i(&cmp_reg, &[value]);
            return;
        }
        BoolAny | BoolAll => {
            let a = vm.src_i(dst);
            let any = a.iter().any(|&v| v != 0);
            let value = if opcode == BoolAny {
                any
            } else {
                !a.is_empty() && a.iter().all(|&v| v != 0)
            };
            let cmp_reg = Reg {
                index: 0,
                channels: vec![Channel::R],
                kind: RegKind::Int,
            };
            vm.write_i(&cmp_reg, &[value as i32]);
            return;
        }
        _ => {}
    }
    // Float-targeted ops.
    let s = vm.src_f(src);
    let d = vm.src_f(dst);
    let n = dst.channels.len();
    let vals: Vec<f32> = match opcode {
        Mov => s.clone(),
        Rcp => unary(&s, |x| 1.0 / x),
        Add => zip2(&d, &s, |x, y| x + y),
        Sub => zip2(&d, &s, |x, y| x - y),
        Mul => zip2(&d, &s, |x, y| x * y),
        Div => zip2(&d, &s, |x, y| x / y),
        Atan2 => zip2(&d, &s, |x, y| x.atan2(y)),
        Pow => zip2(&d, &s, |x, y| x.powf(y)),
        Mod => zip2(&d, &s, |x, y| x - y * (x / y).floor()),
        Min => zip2(&d, &s, f32::min),
        Max => zip2(&d, &s, f32::max),
        Step => zip2(&d, &s, |x, y| if x >= y { 1.0 } else { 0.0 }),
        Sin => unary(&s, f32::sin),
        Cos => unary(&s, f32::cos),
        Tan => unary(&s, f32::tan),
        Asin => unary(&s, f32::asin),
        Acos => unary(&s, f32::acos),
        Atan => unary(&s, f32::atan),
        Exp => unary(&s, f32::exp),
        Exp2 => unary(&s, |x| x.exp2()),
        Log => unary(&s, f32::ln),
        Log2 => unary(&s, |x| x.log2()),
        Sqrt => unary(&s, f32::sqrt),
        RSqrt => unary(&s, |x| 1.0 / x.sqrt()),
        Abs => unary(&s, f32::abs),
        Sign => unary(&s, |x| {
            if x > 0.0 {
                1.0
            } else if x < 0.0 {
                -1.0
            } else {
                0.0
            }
        }),
        Floor => unary(&s, f32::floor),
        Ceil => unary(&s, f32::ceil),
        Fract => unary(&s, |x| x - x.floor()),
        Length => {
            let len = s.iter().map(|x| x * x).sum::<f32>().sqrt();
            vec![len; n.max(1)]
        }
        Distance => {
            let dist = zip2(&d, &s, |x, y| x - y);
            let len = dist.iter().map(|x| x * x).sum::<f32>().sqrt();
            vec![len; n.max(1)]
        }
        DotProduct => {
            let dot = zip2(&d, &s, |x, y| x * y).iter().sum::<f32>();
            vec![dot; n.max(1)]
        }
        CrossProduct => {
            let a = &d;
            let b = &s;
            let get = |v: &[f32], i: usize| v.get(i).copied().unwrap_or(0.0);
            vec![
                get(a, 1) * get(b, 2) - get(a, 2) * get(b, 1),
                get(a, 2) * get(b, 0) - get(a, 0) * get(b, 2),
                get(a, 0) * get(b, 1) - get(a, 1) * get(b, 0),
            ]
        }
        Normalize => {
            let len = s.iter().map(|x| x * x).sum::<f32>().sqrt();
            if len == 0.0 {
                vec![0.0; s.len()]
            } else {
                unary(&s, |x| x / len)
            }
        }
        // Flash's float->int rounds half to even (WGSL `round` semantics;
        // corpus pixelbender_conversions: 0.5 -> 0, 0.9 -> 1).
        FloatToInt => unary(&s, |x| x.round_ties_even()),
        IntToFloat => s.clone(),
        FloatToBool => unary(&s, |x| if x != 0.0 { 1.0 } else { 0.0 }),
        // Ruffle: Flash's BoolToFloat is a no-op that always yields 0
        // (corpus pixelbender_conversions "bool->float").
        BoolToFloat => unary(&s, |_| 0.0),
        IntToBool => unary(&s, |x| x),
        BoolToInt => unary(&s, |x| x),
        // Flash implements LogicalNot as a *bitwise* not (-x-1) — see
        // Ruffle's naga-pixelbender note (corpus pixelbender_logicalnot).
        LogicalNot => unary(&s, |x| -x - 1.0),
        LogicalAnd => zip2(&d, &s, |x, y| {
            if x != 0.0 && y != 0.0 {
                1.0
            } else {
                0.0
            }
        }),
        LogicalOr => zip2(&d, &s, |x, y| {
            if x != 0.0 || y != 0.0 {
                1.0
            } else {
                0.0
            }
        }),
        LogicalXor => zip2(&d, &s, |x, y| {
            if (x != 0.0) != (y != 0.0) {
                1.0
            } else {
                0.0
            }
        }),
        MatMatMul => {
            // dst = dst * src (matrices stored row-major in slots).
            mat_mul(&d, &s, n)
        }
        VecMatMul => vec_mat_mul(&d, &s),
        MatVecMul => mat_vec_mul(&d, &s),
        _ => return,
    };
    if dst.kind == RegKind::Int {
        let ints: Vec<i32> = vals.iter().map(|&v| v as i32).collect();
        vm.write_i(dst, &ints);
    } else {
        vm.write_f(dst, &vals);
    }
}

fn dim(n: usize) -> usize {
    match n {
        0..=4 => 2,
        5..=9 => 3,
        _ => 4,
    }
}

fn mat_mul(a: &[f32], b: &[f32], n: usize) -> Vec<f32> {
    let d = dim(n);
    let get = |m: &[f32], i: usize, j: usize| {
        m.get(i * d + j).copied().unwrap_or(0.0)
    };
    let mut out = vec![0.0f32; d * d];
    for i in 0..d {
        for j in 0..d {
            let mut sum = 0.0;
            for k in 0..d {
                sum += get(a, i, k) * get(b, k, j);
            }
            out[i * d + j] = sum;
        }
    }
    out
}

fn vec_mat_mul(v: &[f32], m: &[f32]) -> Vec<f32> {
    let d = dim(m.len());
    let mut out = vec![0.0f32; d];
    for j in 0..d {
        let mut sum = 0.0;
        for k in 0..d {
            sum += v.get(k).copied().unwrap_or(0.0) * m.get(k * d + j).copied().unwrap_or(0.0);
        }
        out[j] = sum;
    }
    out
}

fn mat_vec_mul(m: &[f32], v: &[f32]) -> Vec<f32> {
    let d = dim(m.len());
    let mut out = vec![0.0f32; d];
    for i in 0..d {
        let mut sum = 0.0;
        for k in 0..d {
            sum += m.get(i * d + k).copied().unwrap_or(0.0) * v.get(k).copied().unwrap_or(0.0);
        }
        out[i] = sum;
    }
    out
}
