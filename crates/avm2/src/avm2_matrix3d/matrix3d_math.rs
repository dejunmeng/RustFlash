/// A Vector3D-shaped value: `[x, y, z, w]` in f64 (AS3 Number slots).
///
/// Which components are read/written varies per API (e.g. `position` returns w = 0.0;
/// `transformVector` ignores the input w and returns the raw perspective w; quaternion
/// rotations use all four).
pub type Vec3D = [f64; 4];

/// Flash `Orientation3D` constants. String matching is exact/case-sensitive
/// (corpus: `"EulerAngles"` raises #2187).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Orientation3D {
    /// `"eulerAngles"` - rotation components are X/Y/Z radians.
    EulerAngles,
    /// `"axisAngle"` - rotation components are axis x/y/z plus the angle (radians) in w.
    AxisAngle,
    /// `"quaternion"` - rotation components are x/y/z/w and must be unit within
    /// [`QUATERNION_EPSILON`] (Flash validates; see [`Matrix3D::recompose`]).
    Quaternion,
}

impl Orientation3D {
    /// Exact, case-sensitive mapping from the Flash `Orientation3D` constant strings.
    pub fn from_name(name: &str) -> Option<Self> {
        match name {
            "eulerAngles" => Some(Self::EulerAngles),
            "axisAngle" => Some(Self::AxisAngle),
            "quaternion" => Some(Self::Quaternion),
            _ => None,
        }
    }

    /// The Flash constant string for this style.
    pub fn as_name(self) -> &'static str {
        match self {
            Self::EulerAngles => "eulerAngles",
            Self::AxisAngle => "axisAngle",
            Self::Quaternion => "quaternion",
        }
    }
}

/// Tolerance for Flash's quaternion validation in [`Matrix3D::recompose`].
///
/// The corpus only constrains this band: accepted rotations have `norm^2` within
/// ~1e-15 of 1 (including `interpolate`'s normalized slerp output), rejected ones
/// are at 0, 0.25, 4 or non-finite. 1e-6 sits safely inside the unpinnable gap and
/// is documented as a module choice.
pub const QUATERNION_EPSILON: f64 = 1e-6;

/// Flash error identities raised by this module's fallible methods.
///
/// The AVM layer should construct the corresponding Error subclass from
/// [`Matrix3DError::error_class`] / [`Matrix3DError::error_id`] /
/// [`Matrix3DError::message`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Matrix3DError {
    /// `TypeError #2007: Parameter {name} must be non-null.`
    ///
    /// Raised by the host for null object arguments (the names Flash uses: `lhs`,
    /// `rhs`, `vector`, `vin`, `vout`, `vector3D`, `source`, `dest`, `components`,
    /// `orientationStyle`, `fromMat`, `toMat`, `axis`). This module takes references,
    /// so it cannot see nulls; the variant exists so the host can share the exact
    /// message/id formatting.
    NullParameter(&'static str),
    /// `ArgumentError #2004: One of the parameters is invalid.`
    ///
    /// column/row out of range, `copyRawDataFrom` index overflow, and Flash's
    /// quaternion validation failure in `recompose`.
    ArgumentError,
    /// `ArgumentError #2183: Scale values must not be zero.`
    ZeroScale,
    /// `Error #2187: Invalid orientation style {s}.  Value must be one of ...`
    ///
    /// The host raises this before calling into the module when
    /// [`Orientation3D::from_name`] returns `None` (the string in the message is the
    /// AVM value coerced with `String(...)` - `5` -> `"5"`, `true` -> `"true"`).
    InvalidOrientationStyle(String),
    /// `RangeError #1126: Cannot change the length of a fixed Vector.`
    ///
    /// `transformVectors` / `copyRawDataTo` needed to grow a fixed Vector.
    FixedVectorResize,
}

impl Matrix3DError {
    /// Flash's error id (2007 / 2004 / 2183 / 2187 / 1126).
    pub fn error_id(&self) -> u32 {
        match self {
            Self::NullParameter(_) => 2007,
            Self::ArgumentError => 2004,
            Self::ZeroScale => 2183,
            Self::InvalidOrientationStyle(_) => 2187,
            Self::FixedVectorResize => 1126,
        }
    }

    /// Flash's Error subclass name.
    pub fn error_class(&self) -> &'static str {
        match self {
            Self::NullParameter(_) => "TypeError",
            Self::ArgumentError | Self::ZeroScale => "ArgumentError",
            Self::InvalidOrientationStyle(_) => "Error",
            Self::FixedVectorResize => "RangeError",
        }
    }

    /// Flash's exact message text (without the `Error #NNNN: ` prefix the AVM layer
    /// prepends).
    pub fn message(&self) -> String {
        match self {
            Self::NullParameter(name) => {
                format!("Parameter {name} must be non-null.")
            }
            Self::ArgumentError => "One of the parameters is invalid.".to_string(),
            Self::ZeroScale => "Scale values must not be zero.".to_string(),
            Self::InvalidOrientationStyle(style) => format!(
                "Invalid orientation style {style}.  Value must be one of \
                 'Orientation3D.EULER_ANGLES', 'Orientation3D.AXIS_ANGLE', or \
                 'Orientation3D.QUATERNION'."
            ),
            Self::FixedVectorResize => "Cannot change the length of a fixed Vector.".to_string(),
        }
    }
}

impl core::fmt::Display for Matrix3DError {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "{} #{}: {}", self.error_class(), self.error_id(), self.message())
    }
}

impl std::error::Error for Matrix3DError {}

/// Result of [`Matrix3D::decompose`]: translation, rotation (orientation-style
/// dependent, w = 0.0 for EulerAngles like Ruffle/Flash-as-observed) and scale.
#[derive(Debug, Clone, PartialEq)]
pub struct Decomposed {
    /// `Vector3D(raw[12], raw[13], raw[14], 0.0)`.
    pub translation: Vec3D,
    /// Orientation-dependent: euler X/Y/Z radians (w = 0.0), axis-angle axis+angle-in-w,
    /// or quaternion x/y/z/w.
    pub rotation: Vec3D,
    /// `Vector3D(scale_x, scale_y, scale_z, 0.0)`.
    pub scale: Vec3D,
}

/// The identity elements, column-major.
pub const IDENTITY: [f32; 16] = [
    1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
];

/// f32 matrix product, Ruffle's exact expression shape: every product and every
/// accumulation step rounds to f32, left-to-right. This is corpus-observable
/// (`matrix3d_precision` `prependTranslation` -> `12.000001907348633`).
fn mat_mul(lhs: &[f32; 16], rhs: &[f32; 16]) -> [f32; 16] {
    let mut result = [0.0f32; 16];
    for column in 0..4 {
        for row in 0..4 {
            result[column * 4 + row] = lhs[row] * rhs[column * 4]
                + lhs[4 + row] * rhs[column * 4 + 1]
                + lhs[8 + row] * rhs[column * 4 + 2]
                + lhs[12 + row] * rhs[column * 4 + 3];
        }
    }
    result
}

/// f32 translation matrix (Flash `Matrix3D::translate`).
fn translate_matrix(x: f64, y: f64, z: f64) -> [f32; 16] {
    [
        1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, x as f32, y as f32,
        z as f32, 1.0,
    ]
}

/// f32 scale matrix (Flash `Matrix3D::scale`).
fn scale_matrix(x: f64, y: f64, z: f64) -> [f32; 16] {
    [
        x as f32, 0.0, 0.0, 0.0, 0.0, y as f32, 0.0, 0.0, 0.0, 0.0, z as f32, 0.0, 0.0,
        0.0, 0.0, 1.0,
    ]
}

/// In-place transpose, Ruffle's exact swap set.
fn transpose_in_place(raw: &mut [f32; 16]) {
    raw.swap(1, 4);
    raw.swap(2, 8);
    raw.swap(3, 12);
    raw.swap(6, 9);
    raw.swap(7, 13);
    raw.swap(11, 14);
}

/// Determinant of a column-major 3x3, Ruffle's exact expression shape (f32).
fn determinant_3x3(m: [f32; 9]) -> f32 {
    m[0] * (m[4] * m[8] - m[7] * m[5]) - m[3] * (m[1] * m[8] - m[7] * m[2])
        + m[6] * (m[1] * m[5] - m[4] * m[2])
}

/// Gram-Schmidt norm, corpus-verified f32 chain: `sqrt` computed in f64 from the
/// f32 sum-of-squares, cast back (matches `matrix3d_compose` bit-for-bit).
#[inline]
fn norm3(v: [f32; 3]) -> f32 {
    let sum = v[0] * v[0] + v[1] * v[1] + v[2] * v[2];
    (sum as f64).sqrt() as f32
}

/// f32 dot product, left-to-right.
#[inline]
fn dot3(a: [f32; 3], b: [f32; 3]) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

/// A 4x4 column-major matrix with Flash `Matrix3D` semantics.
///
/// Internally `[f32; 16]` (Flash stores components as 32-bit floats - see the module
/// docs); every public boundary is f64.
#[derive(Debug, Clone, PartialEq)]
pub struct Matrix3D {
    raw: [f32; 16],
}

impl Default for Matrix3D {
    fn default() -> Self {
        Self::new()
    }
}

/// Generates the `mIJ` getter/setter pairs (see the `element_accessors!` invocation
/// in `impl Matrix3D`). Defined at module scope because `macro_rules!` is not
/// supported inside `impl` blocks.
macro_rules! element_accessors {
    ($($get:ident $set:ident = $idx:expr;)*) => {
        $(
            #[doc = concat!("`", stringify!($get), "` element: `rawData[", stringify!($idx), "]`.")]
            pub fn $get(&self) -> f64 {
                self.raw[$idx] as f64
            }
            #[doc = concat!("Sets `", stringify!($set), "` (truncates to f32).")]
            pub fn $set(&mut self, value: f64) {
                self.raw[$idx] = value as f32;
            }
        )*
    };
}

impl Matrix3D {
    /// `new Matrix3D()` - the identity matrix.
    pub fn new() -> Self {
        Self { raw: IDENTITY }
    }

    /// The `Matrix3D(v)` constructor: `None` (null) or any slice whose length is not
    /// 16 yields the identity (corpus `matrix3d_constructor_clone`: null, `[]`,
    /// 1/2/15/17-element vectors all produce the identity); otherwise the values are
    /// copied with `as f32` truncation.
    ///
    /// The host maps a non-Vector argument per its own policy (Ruffle panics on it -
    /// a known Ruffle bug; corpus never exercises it).
    pub fn with_raw_data(values: Option<&[f64]>) -> Self {
        match values {
            Some(v) if v.len() == 16 => Self {
                raw: std::array::from_fn(|i| v[i] as f32),
            },
            _ => Self::new(),
        }
    }

    /// `identity()` - reset to the identity matrix.
    pub fn identity(&mut self) {
        self.raw = IDENTITY;
    }

    /// `rawData` getter: a fresh f64 copy (the AS3 side wraps this in a
    /// `Vector.<Number>`).
    pub fn raw_data(&self) -> [f64; 16] {
        std::array::from_fn(|i| self.raw[i] as f64)
    }

    /// `rawData` setter: copies with f32 truncation; lengths other than 16 are
    /// silently ignored (corpus `matrix3d_raw_data`: 0, 1, 15, 17, 32 all no-op).
    /// The host handles the null-argument no-op case before calling.
    pub fn set_raw_data(&mut self, values: &[f64]) {
        if values.len() != 16 {
            return;
        }
        self.raw = std::array::from_fn(|i| values[i] as f32);
    }

    // `mIJ` accessors (task-specified; Ruffle does not expose these). Mapping:
    // `mIJ == raw[(I - 1) * 4 + (J - 1)]` in Flash rawData (column-major) order.
    // Getters widen exactly; setters truncate with `as f32` like every other
    // Matrix3D write path.
    element_accessors! {
        m11 set_m11 = 0;
        m12 set_m12 = 1;
        m13 set_m13 = 2;
        m14 set_m14 = 3;
        m21 set_m21 = 4;
        m22 set_m22 = 5;
        m23 set_m23 = 6;
        m24 set_m24 = 7;
        m31 set_m31 = 8;
        m32 set_m32 = 9;
        m33 set_m33 = 10;
        m34 set_m34 = 11;
        m41 set_m41 = 12;
        m42 set_m42 = 13;
        m43 set_m43 = 14;
        m44 set_m44 = 15;
    }

    /// `position` getter: `Vector3D(raw[12], raw[13], raw[14], 0.0)` - note **w = 0.0**
    /// (corpus `matrix3d_position`), and `raw[15]` is irrelevant.
    pub fn position(&self) -> Vec3D {
        [
            self.raw[12] as f64,
            self.raw[13] as f64,
            self.raw[14] as f64,
            0.0,
        ]
    }

    /// `position` setter: writes x/y/z (f32-truncated) to raw[12..15]; the argument's
    /// w is ignored (corpus). Null arguments are a host-checked no-op.
    pub fn set_position(&mut self, val: Vec3D) {
        self.raw[12] = val[0] as f32;
        self.raw[13] = val[1] as f32;
        self.raw[14] = val[2] as f32;
    }

    /// `append(lhs)`: `this = lhs * this` (Ruffle: `lhs.multiply(this)`; corpus
    /// `matrix3d_append`: `a.append(b) == b * a`). Null lhs is host-checked (#2007
    /// "Parameter lhs must be non-null.").
    pub fn append(&mut self, lhs: &Matrix3D) {
        let result = mat_mul(&lhs.raw, &self.raw);
        self.raw = result;
    }

    /// `prepend(rhs)`: `this = this * rhs` (Ruffle: `this.multiply(rhs)`). Null rhs
    /// is host-checked (#2007 "Parameter rhs must be non-null."). The product reads
    /// both operands before writing, so Flash's aliased `m.prepend(m)` (corpus
    /// `matrix3d`) is observationally identical to `let s = m.clone();
    /// m.prepend(&s);` - safe Rust cannot express the direct self-borrow.
    pub fn prepend(&mut self, rhs: &Matrix3D) {
        let result = mat_mul(&self.raw, &rhs.raw);
        self.raw = result;
    }

    /// `appendTranslation(x, y, z)`: adds the f32-truncated components directly to
    /// raw[12..14] with f32 adds. NOT a matrix product (corpus `matrix3d_precision`:
    /// observable cast point).
    pub fn append_translation(&mut self, x: f64, y: f64, z: f64) {
        self.raw[12] += x as f32;
        self.raw[13] += y as f32;
        self.raw[14] += z as f32;
    }

    /// `prependTranslation(x, y, z)`: `this = this * translate(x, y, z)` (full f32
    /// product; corpus `matrix3d_precision` pins the accumulation).
    pub fn prepend_translation(&mut self, x: f64, y: f64, z: f64) {
        let translation = translate_matrix(x, y, z);
        let result = mat_mul(&self.raw, &translation);
        self.raw = result;
    }

    /// `appendScale(x, y, z)`: `this = scale(x,y,z) * this`. Raises
    /// [`Matrix3DError::ZeroScale`] (#2183) when any f64 argument `is_zero()`
    /// (±0.0 triggers; NaN does not - Ruffle's check shape).
    pub fn append_scale(&mut self, x: f64, y: f64, z: f64) -> Result<(), Matrix3DError> {
        if x == 0.0 || y == 0.0 || z == 0.0 {
            return Err(Matrix3DError::ZeroScale);
        }
        let scale = scale_matrix(x, y, z);
        let result = mat_mul(&scale, &self.raw);
        self.raw = result;
        Ok(())
    }

    /// `prependScale(x, y, z)`: `this = this * scale(x,y,z)`. Same #2183 zero check.
    pub fn prepend_scale(&mut self, x: f64, y: f64, z: f64) -> Result<(), Matrix3DError> {
        if x == 0.0 || y == 0.0 || z == 0.0 {
            return Err(Matrix3DError::ZeroScale);
        }
        let scale = scale_matrix(x, y, z);
        let result = mat_mul(&self.raw, &scale);
        self.raw = result;
        Ok(())
    }

    /// `appendRotation(degrees, axis, pivotPoint?)`.
    ///
    /// `axis`/`pivot` are `[x, y, z, w]`; w is ignored (Ruffle reads x/y/z only).
    /// `pivot = None` models a null `pivotPoint`. A null axis is host-checked
    /// (#2007 "Parameter axis must be non-null.").
    ///
    /// Semantics (corpus `matrix3d_append_rotation` - Flash truth; Ruffle is a
    /// `known_failure` here):
    /// * f64 `radian = degrees * PI / 180`, f64 cos/sin; axis normalized in f64 when
    ///   `ls != 0.0` (NaN/Inf axes produce the corpus NaN patterns via IEEE).
    /// * Diagonal: `cos` when `ls == 0.0` (zero axis at 180 degrees -> `diag(-1,-1,-1)`),
    ///   OpenFL `x2+(y2+z2)*cos` otherwise (Infinity axis poisons m22/m33 via NaN x2).
    /// * Off-diagonals: OpenFL forms; `0 * NaN` products reproduce the corpus's
    ///   all-NaN-but-[3,7,11]=0,[15]=1 pattern for NaN/Inf degrees. The translation
    ///   column stays 0 (pure rotation base).
    /// * Pivot: `translate(p) * R * translate(-p) * this` as three f32 products -
    ///   this is what makes a NaN pivot poison EVERY element (corpus: zero axis +
    ///   NaN pivot -> all NaN; a closed-form translation column cannot do that,
    ///   and folding it into R would apply the pivot twice).
    pub fn append_rotation(&mut self, degrees: f64, axis: Vec3D, pivot: Option<Vec3D>) {
        let radian = degrees * std::f64::consts::PI / 180.0;
        let cos = radian.cos();
        let sin = radian.sin();

        let mut x = axis[0];
        let mut y = axis[1];
        let mut z = axis[2];
        let mut x2 = x * x;
        let mut y2 = y * y;
        let mut z2 = z * z;
        let ls = x2 + y2 + z2;

        if ls != 0.0 {
            let l = ls.sqrt();
            x /= l;
            y /= l;
            z /= l;
            x2 /= ls;
            y2 /= ls;
            z2 /= ls;
        }

        let ccos = 1.0 - cos;

        let mut m = [0.0f64; 16];
        if ls == 0.0 {
            // Flash: zero axis degenerates to `cos * I3` (off-diagonals/translation
            // still flow through the OpenFL forms below, which is what reproduces
            // the NaN patterns for NaN/Inf degrees with a zero axis).
            m[0] = cos;
            m[5] = cos;
            m[10] = cos;
        } else {
            m[0] = x2 + (y2 + z2) * cos;
            m[5] = y2 + (x2 + z2) * cos;
            m[10] = z2 + (x2 + y2) * cos;
        }
        m[1] = x * y * ccos + z * sin;
        m[2] = x * z * ccos - y * sin;
        m[4] = x * y * ccos - z * sin;
        m[6] = y * z * ccos + x * sin;
        m[8] = x * z * ccos + y * sin;
        m[9] = y * z * ccos - x * sin;
        m[15] = 1.0;
        // The translation column stays 0: this is the PURE rotation matrix and the
        // pivot is applied through the three-product path below (folding the OpenFL
        // closed-form translation column in here would apply the pivot twice).

        let rot: [f32; 16] = std::array::from_fn(|i| m[i] as f32);

        let result = match pivot {
            None => mat_mul(&rot, &self.raw),
            Some(p) => {
                let forward = translate_matrix(p[0], p[1], p[2]);
                let backward = translate_matrix(-p[0], -p[1], -p[2]);
                let first = mat_mul(&forward, &rot);
                let second = mat_mul(&first, &backward);
                mat_mul(&second, &self.raw)
            }
        };
        self.raw = result;
    }

    /// `prependRotation(degrees, axis, pivotPoint?)` - Ruffle implements this in AS3:
    /// build `m` via `appendRotation`, then `this = this * m`.
    pub fn prepend_rotation(&mut self, degrees: f64, axis: Vec3D, pivot: Option<Vec3D>) {
        let mut m = Matrix3D::new();
        m.append_rotation(degrees, axis, pivot);
        let result = mat_mul(&self.raw, &m.raw);
        self.raw = result;
    }

    /// `deltaTransformVector(v)`: input x/y/z cast to f32 first (corpus-pinned
    /// accuracy loss), f32 3x3 product without translation; the returned w is the
    /// raw perspective term `raw[3]*x + raw[7]*y + raw[11]*z`. Input w ignored.
    /// Null argument is host-checked (#2007 "Parameter vector must be non-null.").
    pub fn delta_transform_vector(&self, v: Vec3D) -> Vec3D {
        let mr = self.raw;
        let x = v[0] as f32;
        let y = v[1] as f32;
        let z = v[2] as f32;
        [
            mr[0] * x + mr[4] * y + mr[8] * z,
            mr[1] * x + mr[5] * y + mr[9] * z,
            mr[2] * x + mr[6] * y + mr[10] * z,
            mr[3] * x + mr[7] * y + mr[11] * z,
        ]
        .map(|f| f as f64)
    }

    /// `transformVector(v)`: like [`Matrix3D::delta_transform_vector`] plus the
    /// translation column. **No perspective division** (corpus
    /// `matrix3d_transform_vector`: all-ones matrix + (1,2,3) -> w = 72).
    pub fn transform_vector(&self, v: Vec3D) -> Vec3D {
        let mr = self.raw;
        let x = v[0] as f32;
        let y = v[1] as f32;
        let z = v[2] as f32;
        [
            mr[0] * x + mr[4] * y + mr[8] * z + mr[12],
            mr[1] * x + mr[5] * y + mr[9] * z + mr[13],
            mr[2] * x + mr[6] * y + mr[10] * z + mr[14],
            mr[3] * x + mr[7] * y + mr[11] * z + mr[15],
        ]
        .map(|f| f as f64)
    }

    /// `transformVectors(vin, vout)`: f64 math on the f32-widened matrix (corpus
    /// `matrix3d_precision`: "in contrast to transformVector() ... uses 64-bit
    /// operations with higher precision"). Processes `(vin.len() / 3) * 3` input
    /// elements (a trailing partial triplet is ignored); grows `vout` with 0.0 when
    /// too small, or raises [`Matrix3DError::FixedVectorResize`] (#1126) when
    /// `vout_is_fixed`.
    ///
    /// Reads triplet `i` before writing `vout[i]`, so in-place transformation of one
    /// shared buffer is observationally identical to Ruffle's aliased vin/vout case
    /// (corpus "vin and vout are the same object"): when the host detects
    /// `vin === vout`, it should pass a snapshot of the vin range as `vin` (values
    /// read later in the loop are never written by earlier iterations).
    pub fn transform_vectors(
        &self,
        vin: &[f64],
        vout: &mut Vec<f64>,
        vout_is_fixed: bool,
    ) -> Result<(), Matrix3DError> {
        let result_len = (vin.len() / 3) * 3;
        if result_len > vout.len() {
            if vout_is_fixed {
                return Err(Matrix3DError::FixedVectorResize);
            }
            vout.resize(result_len, 0.0);
        }

        let mr: [f64; 16] = std::array::from_fn(|i| self.raw[i] as f64);

        let mut i = 0;
        while i < result_len {
            let x = vin[i];
            let y = vin[i + 1];
            let z = vin[i + 2];
            let r0 = mr[0] * x + mr[4] * y + mr[8] * z + mr[12];
            let r1 = mr[1] * x + mr[5] * y + mr[9] * z + mr[13];
            let r2 = mr[2] * x + mr[6] * y + mr[10] * z + mr[14];
            vout[i] = r0;
            vout[i + 1] = r1;
            vout[i + 2] = r2;
            i += 3;
        }
        Ok(())
    }

    /// `transpose()` in place (Ruffle's swap set: (1,4) (2,8) (3,12) (6,9) (7,13) (11,14)).
    pub fn transpose(&mut self) {
        transpose_in_place(&mut self.raw);
    }

    /// `determinant` getter: f32 evaluation. Fast path when the projection row
    /// (`raw[3]`, `raw[7]`, `raw[11]`) is zero folds `raw[15]` into the 3x3 minors
    /// (Flash factors the last element in - observable with +-Infinity, corpus
    /// `matrix3d_determinant`); otherwise a first-row Laplace expansion. Exact
    /// Ruffle expression shapes.
    pub fn determinant(&self) -> f64 {
        self.determinant_f32() as f64
    }

    /// f32 determinant (Ruffle's exact expression shapes); the public getter widens.
    fn determinant_f32(&self) -> f32 {
        let m = self.raw;
        let det = if m[3] == 0.0 && m[7] == 0.0 && m[11] == 0.0 {
            determinant_3x3([
                m[0],
                m[1],
                m[2] * m[15],
                m[4],
                m[5],
                m[6] * m[15],
                m[8],
                m[9],
                m[10] * m[15],
            ])
        } else {
            let det0 = determinant_3x3([m[5], m[6], m[7], m[9], m[10], m[11], m[13], m[14], m[15]]);
            let det4 = determinant_3x3([m[1], m[2], m[3], m[9], m[10], m[11], m[13], m[14], m[15]]);
            let det8 = determinant_3x3([m[1], m[2], m[3], m[5], m[6], m[7], m[13], m[14], m[15]]);
            let det12 = determinant_3x3([m[1], m[2], m[3], m[5], m[6], m[7], m[9], m[10], m[11]]);
            m[0] * det0 - m[4] * det4 + m[8] * det8 - m[12] * det12
        };
        det
    }

    /// `invert()`: returns `true` and replaces the matrix when `|det| > 1e-11`
    /// (Ruffle's epsilon; NaN det -> false; Inf det -> proceeds with `1/d = 0`),
    /// otherwise `false` with the matrix untouched (corpus `matrix3d_invert` never
    /// exercises the failure path, Ruffle's code leaves it unchanged). Exact Ruffle
    /// f32 cofactor expressions.
    pub fn invert(&mut self) -> bool {
        // Ruffle computes the reciprocal and all cofactors in f32.
        let d = self.determinant_f32();
        let invertible = d.abs() > 0.00000000001;
        if !invertible {
            return false;
        }
        let d = 1.0 / d;

        let m = self.raw;
        let m11 = m[0];
        let m21 = m[4];
        let m31 = m[8];
        let m41 = m[12];
        let m12 = m[1];
        let m22 = m[5];
        let m32 = m[9];
        let m42 = m[13];
        let m13 = m[2];
        let m23 = m[6];
        let m33 = m[10];
        let m43 = m[14];
        let m14 = m[3];
        let m24 = m[7];
        let m34 = m[11];
        let m44 = m[15];

        #[rustfmt::skip]
        let raw_data = [
             d * (m22 * (m33 * m44 - m43 * m34) - m32 * (m23 * m44 - m43 * m24) + m42 * (m23 * m34 - m33 * m24)),
            -d * (m12 * (m33 * m44 - m43 * m34) - m32 * (m13 * m44 - m43 * m14) + m42 * (m13 * m34 - m33 * m14)),
             d * (m12 * (m23 * m44 - m43 * m24) - m22 * (m13 * m44 - m43 * m14) + m42 * (m13 * m24 - m23 * m14)),
            -d * (m12 * (m23 * m34 - m33 * m24) - m22 * (m13 * m34 - m33 * m14) + m32 * (m13 * m24 - m23 * m14)),
            -d * (m21 * (m33 * m44 - m43 * m34) - m31 * (m23 * m44 - m43 * m24) + m41 * (m23 * m34 - m33 * m24)),
             d * (m11 * (m33 * m44 - m43 * m34) - m31 * (m13 * m44 - m43 * m14) + m41 * (m13 * m34 - m33 * m14)),
            -d * (m11 * (m23 * m44 - m43 * m24) - m21 * (m13 * m44 - m43 * m14) + m41 * (m13 * m24 - m23 * m14)),
             d * (m11 * (m23 * m34 - m33 * m24) - m21 * (m13 * m34 - m33 * m14) + m31 * (m12 * m24 - m23 * m14)),
             d * (m21 * (m32 * m44 - m42 * m34) - m31 * (m22 * m44 - m42 * m24) + m41 * (m22 * m34 - m32 * m24)),
            -d * (m11 * (m32 * m44 - m42 * m34) - m31 * (m12 * m44 - m42 * m14) + m41 * (m12 * m34 - m32 * m14)),
             d * (m11 * (m22 * m44 - m42 * m24) - m21 * (m12 * m44 - m42 * m14) + m41 * (m12 * m24 - m22 * m14)),
            -d * (m11 * (m22 * m34 - m32 * m24) - m21 * (m12 * m34 - m32 * m14) + m31 * (m12 * m24 - m22 * m14)),
            -d * (m21 * (m32 * m43 - m42 * m33) - m31 * (m22 * m43 - m42 * m23) + m41 * (m22 * m33 - m32 * m23)),
             d * (m11 * (m32 * m43 - m42 * m33) - m31 * (m12 * m43 - m42 * m13) + m41 * (m12 * m33 - m32 * m13)),
            -d * (m11 * (m22 * m43 - m42 * m23) - m21 * (m12 * m43 - m42 * m13) + m41 * (m12 * m23 - m22 * m13)),
             d * (m11 * (m22 * m33 - m32 * m23) - m21 * (m12 * m33 - m32 * m13) + m31 * (m12 * m23 - m22 * m13)),
        ];

        self.raw = raw_data;
        true
    }

    /// `recompose(components, orientationStyle)` -> Boolean.
    ///
    /// `components` models `Vector.<Vector3D>` including nulls/holes as `None`; only
    /// the first three entries matter (translation, rotation, scale); a `None` or a
    /// missing entry returns `Ok(false)` leaving the matrix untouched (corpus
    /// `matrix3d_recompose_edge_cases`). Extra entries are ignored.
    ///
    /// For [`Orientation3D::Quaternion`], Flash validates that the rotation is a unit
    /// quaternion (`norm^2` within [`QUATERNION_EPSILON`] of 1) and raises
    /// [`Matrix3DError::ArgumentError`] (#2004) otherwise, leaving the matrix
    /// untouched (corpus truth; Ruffle omits this validation).
    ///
    /// Composition: `translate * (rotation * scale)` with f32 products - the order
    /// is observable with non-finite components (Ruffle comment + corpus
    /// `matrix3d_recompose_edge_cases` all-NaN patterns).
    pub fn recompose(
        &mut self,
        components: &[Option<Vec3D>],
        orientation: Orientation3D,
    ) -> Result<bool, Matrix3DError> {
        let translation = components.first().copied().flatten();
        let rotation = components.get(1).copied().flatten();
        let scale = components.get(2).copied().flatten();
        let (Some(t), Some(r), Some(s)) = (translation, rotation, scale) else {
            return Ok(false);
        };

        if orientation == Orientation3D::Quaternion {
            let norm_sq = r[0] * r[0] + r[1] * r[1] + r[2] * r[2] + r[3] * r[3];
            if !((norm_sq - 1.0).abs() <= QUATERNION_EPSILON) {
                return Err(Matrix3DError::ArgumentError);
            }
        }

        let [tx, ty, tz, _] = t.map(|v| v as f32);
        let [rx, ry, rz, rw] = r;
        let [sx, sy, sz, _] = s.map(|v| v as f32);

        let rotation_matrix: [f32; 16] = match orientation {
            Orientation3D::EulerAngles => {
                // Corpus-verified chain (matrix3d_compose, 16/16 bit-exact):
                // trig computed in f64 then cast to f32, and the triple products
                // evaluated RIGHT-associated in f32 (sx*(sy*cz), not (sx*sy)*cz).
                let cx = (rx as f64).cos() as f32;
                let sxr = (rx as f64).sin() as f32;
                let cy = (ry as f64).cos() as f32;
                let syr = (ry as f64).sin() as f32;
                let cz = (rz as f64).cos() as f32;
                let szr = (rz as f64).sin() as f32;
                let syn_cz = syr * cz;
                let syn_sz = syr * szr;
                [
                    cy * cz,
                    cy * szr,
                    -syr,
                    0.0,
                    sxr * syn_cz - cx * szr,
                    sxr * syn_sz + cx * cz,
                    sxr * cy,
                    0.0,
                    cx * syn_cz + sxr * szr,
                    cx * syn_sz - sxr * cz,
                    cx * cy,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ]
            }
            Orientation3D::AxisAngle | Orientation3D::Quaternion => {
                // Ruffle's f64 formulas, cast to f32 (corpus bit-exact on
                // matrix3d_recompose_edge_cases / matrix3d_compose quaternion paths).
                let (mut x, mut y, mut z, mut w) = (rx, ry, rz, rw);
                if orientation == Orientation3D::AxisAngle {
                    x *= (w / 2.0).sin();
                    y *= (w / 2.0).sin();
                    z *= (w / 2.0).sin();
                    w = (w / 2.0).cos();
                }
                [
                    1.0 - 2.0 * y * y - 2.0 * z * z,
                    2.0 * x * y + 2.0 * w * z,
                    2.0 * x * z - 2.0 * w * y,
                    0.0,
                    2.0 * x * y - 2.0 * w * z,
                    1.0 - 2.0 * x * x - 2.0 * z * z,
                    2.0 * y * z + 2.0 * w * x,
                    0.0,
                    2.0 * x * z + 2.0 * w * y,
                    2.0 * y * z - 2.0 * w * x,
                    1.0 - 2.0 * x * x - 2.0 * y * y,
                    0.0,
                    0.0,
                    0.0,
                    0.0,
                    1.0,
                ]
                .map(|f| f as f32)
            }
        };

        let t_mat = translate_matrix(tx as f64, ty as f64, tz as f64);
        let s_mat = scale_matrix(sx as f64, sy as f64, sz as f64);

        // "The order of operations is observable when some of the components are not
        // finite." (Ruffle) - T * (R * S).
        let inner = mat_mul(&rotation_matrix, &s_mat);
        self.raw = mat_mul(&t_mat, &inner);
        Ok(true)
    }

    /// `decompose(orientationStyle)` -> `Vector.<Vector3D>` of
    /// `[translation, rotation, scale]`.
    ///
    /// **Flash semantics: QR (Gram-Schmidt) decomposition in f32** (corpus
    /// `matrix3d_compose` output.txt is bit-exact against this chain; Ruffle's
    /// plain per-column normalization diverges - see module docs). The orthonormal Q
    /// carries the input handedness, so no det-based scale_z sign flip is applied.
    /// Extraction formulas follow Ruffle, evaluated in f32 with f64 libm calls cast
    /// back (corpus-verified). Known unpinnable deviation: the corpus axis-angle axis
    /// y = 1.0000101327896118 is an `acos` ill-conditioning artifact of Flash's
    /// chain; this module returns the exact 1.0 (the corpus test's approximation
    /// epsilon is 0.01, so both pass there).
    pub fn decompose(&self, orientation: Orientation3D) -> Decomposed {
        let mr = self.raw;

        let translation = [mr[12] as f64, mr[13] as f64, mr[14] as f64, 0.0];

        // --- QR (Gram-Schmidt) in f32, corpus-verified chain ---
        let c0 = [mr[0], mr[1], mr[2]];
        let c1 = [mr[4], mr[5], mr[6]];
        let c2 = [mr[8], mr[9], mr[10]];

        let n0 = norm3(c0);
        let u0 = [c0[0] / n0, c0[1] / n0, c0[2] / n0];

        let d1 = dot3(c1, u0);
        let c1q = [
            c1[0] - d1 * u0[0],
            c1[1] - d1 * u0[1],
            c1[2] - d1 * u0[2],
        ];
        let n1 = norm3(c1q);
        let u1 = [c1q[0] / n1, c1q[1] / n1, c1q[2] / n1];

        let d2 = dot3(c2, u0);
        let d3 = dot3(c2, u1);
        let c2q = [
            (c2[0] - d2 * u0[0]) - d3 * u1[0],
            (c2[1] - d2 * u0[1]) - d3 * u1[1],
            (c2[2] - d2 * u0[2]) - d3 * u1[2],
        ];
        let n2 = norm3(c2q);
        let q2 = [c2q[0] / n2, c2q[1] / n2, c2q[2] / n2];

        let scale = [n0 as f64, n1 as f64, n2 as f64, 0.0];

        // Orthonormalized columns, laid out like raw_data for the extraction formulas.
        let m = [
            u0[0], u0[1], u0[2], 0.0, u1[0], u1[1], u1[2], 0.0, q2[0], q2[1], q2[2], 0.0, 0.0,
            0.0, 0.0, 1.0,
        ];

        let mut rotation = [0.0f32; 4];

        match orientation {
            Orientation3D::AxisAngle => {
                // No clamp: an out-of-range acos argument (float noise) yields NaN,
                // matching Ruffle/Flash behavior on degenerate inputs.
                rotation[3] = (((m[0] + m[5] + m[10] - 1.0) / 2.0) as f64).acos() as f32;

                let t6 = m[6] - m[9];
                let t8 = m[8] - m[2];
                let t1 = m[1] - m[4];
                let sum = t6 * t6 + t8 * t8 + t1 * t1;
                let length = (sum as f64).sqrt() as f32;

                if length != 0.0 {
                    rotation[0] = t6 / length;
                    rotation[1] = t8 / length;
                    rotation[2] = t1 / length;
                }
            }
            Orientation3D::Quaternion => {
                let trace = m[0] + m[5] + m[10];
                if trace > 0.0 {
                    rotation[3] = ((1.0 + trace) as f64).sqrt() as f32 / 2.0;
                    rotation[0] = (m[6] - m[9]) / (4.0 * rotation[3]);
                    rotation[1] = (m[8] - m[2]) / (4.0 * rotation[3]);
                    rotation[2] = (m[1] + m[4]) / (4.0 * rotation[3]);
                } else if m[0] > m[5] && m[0] > m[10] {
                    rotation[0] = ((1.0 + m[0] - m[5] - m[10]) as f64).sqrt() as f32 / 2.0;
                    rotation[3] = (m[6] - m[9]) / (4.0 * rotation[0]);
                    rotation[1] = (m[1] + m[4]) / (4.0 * rotation[0]);
                    rotation[2] = (m[8] + m[2]) / (4.0 * rotation[0]);
                } else if m[5] > m[10] {
                    rotation[1] = ((1.0 + m[5] - m[0] - m[10]) as f64).sqrt() as f32 / 2.0;
                    rotation[0] = (m[1] + m[4]) / (4.0 * rotation[1]);
                    rotation[3] = (m[8] - m[2]) / (4.0 * rotation[1]);
                    rotation[2] = (m[6] + m[9]) / (4.0 * rotation[1]);
                } else {
                    rotation[2] = ((1.0 + m[10] - m[0] - m[5]) as f64).sqrt() as f32 / 2.0;
                    rotation[0] = (m[8] + m[2]) / (4.0 * rotation[2]);
                    rotation[1] = (m[6] + m[9]) / (4.0 * rotation[2]);
                    rotation[3] = (m[1] - m[4]) / (4.0 * rotation[2]);
                }
            }
            Orientation3D::EulerAngles => {
                rotation[1] = ((-m[2]) as f64).asin() as f32;
                if m[2] != 1.0 && m[2] != -1.0 {
                    rotation[0] = (m[6] as f64).atan2(m[10] as f64) as f32;
                    rotation[2] = (m[1] as f64).atan2(m[0] as f64) as f32;
                } else {
                    rotation[2] = 0.0;
                    rotation[0] = (m[4] as f64).atan2(m[5] as f64) as f32;
                }
            }
        }

        Decomposed {
            translation,
            rotation: [
                rotation[0] as f64,
                rotation[1] as f64,
                rotation[2] as f64,
                rotation[3] as f64,
            ],
            scale,
        }
    }

    /// `copyColumnTo(column, vector3D)`: writes raw[column*4 .. +4] (x, y, z, **w**)
    /// into `out`. `column > 3` raises [`Matrix3DError::ArgumentError`] (#2004).
    /// The host must reject a null Vector3D first (#2007 - corpus pins the null
    /// check ahead of the range check).
    pub fn copy_column_to(&self, column: u32, out: &mut Vec3D) -> Result<(), Matrix3DError> {
        if column > 3 {
            return Err(Matrix3DError::ArgumentError);
        }
        let base = column as usize * 4;
        *out = [
            self.raw[base] as f64,
            self.raw[base + 1] as f64,
            self.raw[base + 2] as f64,
            self.raw[base + 3] as f64,
        ];
        Ok(())
    }

    /// `copyColumnFrom(column, vector3D)`: writes the Vector3D (x, y, z, **w**, each
    /// f32-truncated) into raw[column*4 .. +4]. #2004 for `column > 3`; validation
    /// precedes mutation (corpus: "The matrix must be left untouched when
    /// 'copyColumnFrom' throws").
    pub fn copy_column_from(&mut self, column: u32, v: Vec3D) -> Result<(), Matrix3DError> {
        if column > 3 {
            return Err(Matrix3DError::ArgumentError);
        }
        let base = column as usize * 4;
        self.raw[base] = v[0] as f32;
        self.raw[base + 1] = v[1] as f32;
        self.raw[base + 2] = v[2] as f32;
        self.raw[base + 3] = v[3] as f32;
        Ok(())
    }

    /// `copyRowTo(row, vector3D)`: writes raw[row], raw[row+4], raw[row+8],
    /// raw[row+12] (the last becoming the Vector3D **w**, corpus: "Row:
    /// Vector3D(1, 5, 9) w=13"). #2004 for `row > 3`.
    pub fn copy_row_to(&self, row: u32, out: &mut Vec3D) -> Result<(), Matrix3DError> {
        if row > 3 {
            return Err(Matrix3DError::ArgumentError);
        }
        let base = row as usize;
        *out = [
            self.raw[base] as f64,
            self.raw[base + 4] as f64,
            self.raw[base + 8] as f64,
            self.raw[base + 12] as f64,
        ];
        Ok(())
    }

    /// `copyRowFrom(row, vector3D)`: writes the Vector3D components (f32-truncated)
    /// to raw[row], raw[row+4], raw[row+8], raw[row+12]. #2004 for `row > 3`;
    /// validation precedes mutation.
    pub fn copy_row_from(&mut self, row: u32, v: Vec3D) -> Result<(), Matrix3DError> {
        if row > 3 {
            return Err(Matrix3DError::ArgumentError);
        }
        let base = row as usize;
        self.raw[base] = v[0] as f32;
        self.raw[base + 4] = v[1] as f32;
        self.raw[base + 8] = v[2] as f32;
        self.raw[base + 12] = v[3] as f32;
        Ok(())
    }

    /// `copyFrom(source)`: full copy.
    pub fn copy_from(&mut self, source: &Matrix3D) {
        self.raw = source.raw;
    }

    /// `copyToMatrix3D(dest)`: `dest` receives a copy of `this`.
    pub fn copy_to_matrix3d(&self, dest: &mut Matrix3D) {
        dest.raw = self.raw;
    }

    /// `copyRawDataFrom(source, index, transpose)`: builds a new matrix from
    /// `source[index .. index+16]` (f32-truncated; `None` holes become NaN - Ruffle
    /// panics there, this module deliberately does not), optionally transposes the
    /// NEW matrix, then replaces `self`. `index + 16 > source.len()` raises #2004
    /// before any mutation.
    pub fn copy_raw_data_from(
        &mut self,
        source: &[Option<f64>],
        index: u32,
        transpose: bool,
    ) -> Result<(), Matrix3DError> {
        let index = index as u64;
        if index + 16 > source.len() as u64 {
            return Err(Matrix3DError::ArgumentError);
        }
        let index = index as usize;
        let mut raw = [0.0f32; 16];
        for (i, slot) in raw.iter_mut().enumerate() {
            *slot = match source[index + i] {
                Some(v) => v as f32,
                None => f32::NAN,
            };
        }
        if transpose {
            transpose_in_place(&mut raw);
        }
        self.raw = raw;
        Ok(())
    }

    /// `copyRawDataTo(dest, index, transpose)`: writes this matrix's raw data
    /// (transposing a COPY when `transpose` - the source matrix is never modified)
    /// into `dest[index .. index+16]` (f64 widening). Grows `dest` with 0.0 when
    /// needed, or raises #1126 when `dest_is_fixed`.
    pub fn copy_raw_data_to(
        &self,
        dest: &mut Vec<f64>,
        index: u32,
        transpose: bool,
        dest_is_fixed: bool,
    ) -> Result<(), Matrix3DError> {
        let index = index as u64;
        let needed = index + 16;
        if needed > dest.len() as u64 {
            if dest_is_fixed {
                return Err(Matrix3DError::FixedVectorResize);
            }
            dest.resize(needed as usize, 0.0);
        }
        let index = index as usize;
        let mut raw = self.raw;
        if transpose {
            transpose_in_place(&mut raw);
        }
        for (i, value) in raw.into_iter().enumerate() {
            dest[index + i] = value as f64;
        }
        Ok(())
    }

    /// Static `Matrix3D.interpolate(from, to, percent)`.
    ///
    /// Translation is lerped linearly in f64; rotation is slerped between the
    /// quaternions read straight from the raw matrices (scale left in - the corpus
    /// `matrix3d_interpolate` rot+scale case proves this); the scale is discarded
    /// (recomposed as unit scale). The result is built via the quaternion `recompose`
    /// path, so a NaN `percent` (or any input whose slerp output fails quaternion
    /// validation) raises [`Matrix3DError::ArgumentError`] - corpus does not exercise
    /// NaN percents; documented behavior. Null arguments are host-checked (#2007
    /// "Parameter fromMat/toMat must be non-null.", fromMat first).
    ///
    /// Mirrors Ruffle's AS3 implementation (`Matrix3D.as`): quaternionOf extraction,
    /// short-arc flip on `dot < 0`, linear fallback for `dot > 0.9995`, identity on
    /// `len == 0`.
    pub fn interpolate(
        from: &Matrix3D,
        to: &Matrix3D,
        percent: f64,
    ) -> Result<Matrix3D, Matrix3DError> {
        let a = from.raw_data();
        let b = to.raw_data();

        let q0 = quaternion_of(&a);
        let q1 = quaternion_of(&b);

        let trans: Vec3D = [
            a[12] + (b[12] - a[12]) * percent,
            a[13] + (b[13] - a[13]) * percent,
            a[14] + (b[14] - a[14]) * percent,
            0.0,
        ];

        let mut dot = q0[0] * q1[0] + q0[1] * q1[1] + q0[2] * q1[2] + q0[3] * q1[3];
        let (mut x1, mut y1, mut z1, mut w1) = (q1[0], q1[1], q1[2], q1[3]);
        if dot < 0.0 {
            dot = -dot;
            x1 = -x1;
            y1 = -y1;
            z1 = -z1;
            w1 = -w1;
        }

        let (k0, k1) = if dot > 0.9995 {
            (1.0 - percent, percent)
        } else {
            let theta = dot.acos();
            let sin_theta = theta.sin();
            (
                ((1.0 - percent) * theta).sin() / sin_theta,
                (percent * theta).sin() / sin_theta,
            )
        };

        let rx = q0[0] * k0 + x1 * k1;
        let ry = q0[1] * k0 + y1 * k1;
        let rz = q0[2] * k0 + z1 * k1;
        let rw = q0[3] * k0 + w1 * k1;

        let len = (rx * rx + ry * ry + rz * rz + rw * rw).sqrt();
        let rot: Vec3D = if len == 0.0 {
            [0.0, 0.0, 0.0, 1.0]
        } else {
            [rx / len, ry / len, rz / len, rw / len]
        };

        let mut result = Matrix3D::new();
        result.recompose(
            &[Some(trans), Some(rot), Some([1.0, 1.0, 1.0, 0.0])],
            Orientation3D::Quaternion,
        )?;
        Ok(result)
    }

    /// `interpolateTo(toMat, percent)`: `this` receives the interpolated matrix
    /// (Ruffle's AS3: `this.rawData = Matrix3D.interpolate(this, toMat, percent).rawData`).
    /// Null `toMat` is host-checked (#2007 "Parameter toMat must be non-null.").
    pub fn interpolate_to(&mut self, to: &Matrix3D, percent: f64) -> Result<(), Matrix3DError> {
        let result = Matrix3D::interpolate(self, to, percent)?;
        self.raw = result.raw;
        Ok(())
    }
}

/// `quaternionOf` from Ruffle's AS3 `Matrix3D.as`: normalized rotation quaternion of
/// a raw column-major matrix taken from its upper-left 3x3 with the scale left in.
/// f64 throughout (rawData values are f64 at this boundary). NaN inputs fall through
/// the comparisons to the last branch and normalize to whatever IEEE produces.
fn quaternion_of(a: &[f64; 16]) -> Vec3D {
    let m00 = a[0];
    let m10 = a[1];
    let m20 = a[2];
    let m01 = a[4];
    let m11 = a[5];
    let m21 = a[6];
    let m02 = a[8];
    let m12 = a[9];
    let m22 = a[10];

    let (x, y, z, w);
    let trace = m00 + m11 + m22;
    if trace > 0.0 {
        let s = (trace + 1.0).sqrt() * 2.0;
        w = 0.25 * s;
        x = (m21 - m12) / s;
        y = (m02 - m20) / s;
        z = (m10 - m01) / s;
    } else if m00 > m11 && m00 > m22 {
        let s = (1.0 + m00 - m11 - m22).sqrt() * 2.0;
        w = (m21 - m12) / s;
        x = 0.25 * s;
        y = (m01 + m10) / s;
        z = (m02 + m20) / s;
    } else if m11 > m22 {
        let s = (1.0 + m11 - m00 - m22).sqrt() * 2.0;
        w = (m02 - m20) / s;
        x = (m01 + m10) / s;
        y = 0.25 * s;
        z = (m12 + m21) / s;
    } else {
        let s = (1.0 + m22 - m00 - m11).sqrt() * 2.0;
        w = (m10 - m01) / s;
        x = (m02 + m20) / s;
        y = (m12 + m21) / s;
        z = 0.25 * s;
    }

    let len = (x * x + y * y + z * z + w * w).sqrt();
    if len == 0.0 {
        return [0.0, 0.0, 0.0, 1.0];
    }
    [x / len, y / len, z / len, w / len]
}
