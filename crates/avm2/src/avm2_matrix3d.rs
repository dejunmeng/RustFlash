//! Clean-room `flash.geom.Matrix3D` math semantics for the RustFlash AVM2 runtime.
//!
//! This module is a standalone, dependency-free (std-only) reimplementation of the
//! ActionScript 3 `Matrix3D` class *mathematics*. It intentionally contains no AVM2
//! types: the integration layer (the AVM interpreter) owns argument coercion, null
//! checks, Vector3D slot access, Vector storage/resizing/fixed flags, and Error
//! object construction; this module owns the numeric semantics and the exact error
//! identities/messages Flash raises.
//!
//! # Storage model: f32 internals, f64 API boundary
//!
//! Flash stores every Matrix3D component as a **32-bit float**. The corpus
//! (`matrix3d_precision`, `matrix3d_raw_data`, `matrix3d_compose`) pins this
//! bit-for-bit:
//!
//! * `rawData` setter truncates each f64 with `as f32`
//!   (`1.0000001 -> 1.0000001192092896`, `1.00000001 -> 1.0`, `1.0e50 -> Infinity`).
//! * `appendTranslation` adds an f32 to the stored f32
//!   (`2^-23 + f32(1.0000000596046448) -> 1.0000001192092896`, NOT the f64 sum).
//! * `prependTranslation` is a full f32 matrix product whose left-to-right f32
//!   accumulation is observable (`12.000001907348633`).
//! * `determinant` overflows to `Infinity` at f32 range (`1e10` diagonal -> `Infinity`).
//! * `transformVector`/`deltaTransformVector` cast the input vector to f32 first
//!   ("losing accuracy", per Ruffle), while `transformVectors` (plural) computes in
//!   f64 ("higher precision") - both pinned by `matrix3d_precision`.
//! * `decompose` computes in f32 (its corpus values are f32 artifacts; the f64
//!   variants differ in the 8th digit and would fail `matrix3d_compose`).
//!
//! Therefore the struct stores `[f32; 16]` and every public accessor/setter crosses
//! an f64 boundary (exact widening on read, `as f32` truncation on write), exactly
//! like Ruffle's `[f32; 16]` + `Value` conversion pair. The AS3-visible `rawData`
//! is a `Vector.<Number>` (f64), which this module models as `[f64; 16]`.
//!
//! # Element layout
//!
//! Column-major, exactly like Flash `rawData`: element `raw[(col) * 4 + row]`,
//! translation in `raw[12..15]`. The task-specified `mIJ` accessors map to
//! `mIJ == raw[(I - 1) * 4 + (J - 1)]` (i.e. `m11,m12,m13,m14` are the first four
//! storage slots). Ruffle does not expose `m11..m44` at all; Flash's documented
//! rawData ordering is used here.
//!
//! # Corpus-verified semantics (ground truth: tools/ruffle_ref/tests/tests/swfs/avm2/matrix3d*)
//!
//! * `new Matrix3D()` / `identity()` -> identity. Constructor with `null`, a
//!   non-16-length vector, or (per Ruffle) any invalid input leaves the identity
//!   untouched; a valid 16-vector is copied with f32 truncation.
//! * `rawData` getter returns a fresh copy every call; setter copies and silently
//!   ignores anything whose length != 16 (corpus `matrix3d_raw_data`).
//! * `position` getter returns `Vector3D(raw[12], raw[13], raw[14], 0.0)` - **w is
//!   0.0, not 1.0** (corpus `matrix3d_position`). Setter writes only raw[12..15]
//!   x/y/z (w of the argument ignored); a null argument is a no-op (host-checked).
//! * `append(lhs)` computes `lhs * this`; `prepend(rhs)` computes `this * rhs`
//!   (Ruffle order; corpus `matrix3d_append`: `a.append(b) == b*a`).
//! * `appendTranslation(x,y,z)` adds directly to raw[12..14] (f32 adds) - it is NOT
//!   a matrix product (corpus `matrix3d_precision`). `prependTranslation` IS the
//!   product `this * translate(x,y,z)`.
//! * `appendScale`/`prependScale` raise `ArgumentError #2183 "Scale values must not
//!   be zero."` when any f64 argument `is_zero()` (±0.0; NaN does NOT trigger).
//!   `appendScale` computes `scale * this`, `prependScale` computes `this * scale`.
//!   Zero scale is allowed in `recompose` (no error there - corpus
//!   `matrix3d_recompose_edge_cases`).
//! * `appendRotation(degrees, axis, pivotPoint?)`:
//!   - `radian = degrees * PI / 180` in f64; `cos`/`sin` in f64; axis components
//!     read as f64 (w ignored); normalized when `ls = x*x+y*y+z*z != 0.0`
//!     (NaN/Inf axes normalize to the NaN/0/0 pattern seen in the corpus).
//!   - Diagonal: when `ls == 0.0` the diagonal is **`cos`** (Flash: zero axis at
//!     180 degrees gives `diag(-1,-1,-1,1)`, corpus `matrix3d_append_rotation`);
//!     otherwise the OpenFL form `x2+(y2+z2)*cos` etc. (required for the Infinity
//!     axis case where `x2` becomes NaN and must poison `m22`/`m33`).
//!   - Off-diagonals use the OpenFL forms; with NaN/Inf degrees the `0 * NaN`
//!     products naturally produce the corpus's all-NaN-but-[3,7,11]=0,[15]=1
//!     pattern. The translation column stays **0** (the base matrix is the pure
//!     rotation).
//!   - The formula is evaluated in f64 and each element cast `as f32`.
//!   - **Pivot**: Flash computes `translate(p) * R * translate(-p) * this` as three
//!     f32 matrix products (corpus: zero axis + NaN pivot yields ALL NaN because
//!     `NaN * 0` poisons every entry; the OpenFL closed-form translation column
//!     cannot reproduce that, and folding it into R would apply the pivot twice).
//!     With a null pivot: `R * this`.
//!   - `prependRotation` (Ruffle implements it in AS3): builds `m` via
//!     `appendRotation`, then `this.prepend(m)` i.e. `this = this * m`.
//! * `transformVector`/`deltaTransformVector`: input x/y/z cast to f32 first, f32
//!   4-term dot products, translation added for `transformVector` only; the result
//!   w component is the raw perspective term (`mr3*x+mr7*y+mr11*z(+mr15)`) with
//!   **NO perspective division** (corpus `matrix3d_transform_vector`: all-ones
//!   matrix + (1,2,3) -> w = 72, not 1). Input w is ignored.
//! * `transformVectors(vin, vout)`: f64 math on f32-widened matrix; processes
//!   `(vin.len()/3)*3` elements; resizes vout (f64 zeros) when too small, raising
//!   `RangeError #1126 "Cannot change the length of a fixed Vector."` when vout is
//!   fixed. Reads triplet i before writing vout[i] (in-place safe when the host
//!   passes the same buffer contents; see the method docs for aliasing).
//! * `transpose` swaps (1,4) (2,8) (3,12) (6,9) (7,13) (11,14) in place.
//! * `determinant` (a GETTER in Flash): f32; fast path when `raw[3]==0 &&
//!   raw[7]==0 && raw[11]==0` folds `raw[15]` into the 3x3 minors (observable with
//!   +-Infinity, corpus `matrix3d_determinant`), otherwise a first-row Laplace
//!   expansion, both with Ruffle's exact expression shapes.
//! * `invert`: returns `false` and leaves the matrix untouched when
//!   `|det| <= 1e-11` (NaN det -> false; Inf det -> proceeds with `1/d = 0`);
//!   otherwise replaces with Ruffle's exact f32 cofactor formulas and returns true.
//! * `copyColumnTo/From(column, v3d)` / `copyRowTo/From(row, v3d)`: `column > 3` /
//!   `row > 3` raise `ArgumentError #2004 "One of the parameters is invalid."`;
//!   validation happens before any mutation. The host must check null Vector3D
//!   arguments FIRST (corpus `matrix3d_copy_column`: `copyColumnTo(4, null)`
//!   reports #2007, not #2004). Column w = raw[base+3]; row w = raw[row+12].
//! * `copyRawDataFrom(source, index, transpose)`: `index + 16 > source.len()`
//!   raises #2004; holes (None) become NaN here (Ruffle unwraps and panics - this
//!   module deliberately does not panic). `copyRawDataTo(dest, index, transpose)`:
//!   resizes dest when needed (#1126 if fixed); transposes a COPY (source matrix
//!   untouched).
//! * `recompose(components, orientationStyle)` -> Boolean: a null (or missing)
//!   component among the first three entries returns `false` leaving the matrix
//!   untouched; extra entries are ignored. Invalid style strings raise #2187 (host
//!   maps `Orientation3D::from_name == None`). **Flash validates quaternion
//!   rotations**: `x*x+y*y+z*z+w*w` must be within `QUATERNION_EPSILON` of 1.0 or
//!   `ArgumentError #2004` is raised and the matrix is left untouched (corpus
//!   `matrix3d_recompose_edge_cases`; Ruffle does not validate - the corpus
//!   output.txt is Flash truth). Composition is `translate * (rotation * scale)`
//!   with f32 products ("the order of operations is observable when some of the
//!   components are not finite", per Ruffle). The EulerAngles rotation matrix is
//!   computed with **f32 trig and f32 right-associated triple products**
//!   (`sx*(sy*cz)`), which reproduces the corpus `matrix3d_compose` values
//!   bit-for-bit; the Quaternion/AxisAngle rotation matrix uses Ruffle's f64
//!   formulas cast to f32 (also bit-for-bit on the corpus).
//! * `decompose(orientationStyle)`: **Flash performs a QR (Gram-Schmidt)
//!   decomposition in f32** - col0 normalized, col1 orthogonalized against col0,
//!   col2 orthogonalized against both - NOT the plain per-column normalization
//!   Ruffle uses. Verified bit-for-bit against `matrix3d_compose` output.txt
//!   (scale_z = 1.9954469203948975 vs plain-normalization 1.9997144597282779;
//!   quaternion y = 0.034846510738134384 vs 0.0185092; euler y = 0.06970713287591934).
//!   The QR Q carries the matrix handedness, so no det-based scale_z sign flip is
//!   applied (unpinnable from the corpus; plain normalization + flip is what makes
//!   Ruffle diverge). Extraction (axis-angle / quaternion / euler) follows Ruffle's
//!   formulas evaluated in f32 (f64 libm calls cast back to f32, matching the
//!   corpus). Known unpinnable deviation: corpus axis-angle axis y = 1.0000101327896118
//!   is an acos ill-conditioning artifact; this module returns the exact 1.0 (within
//!   the corpus test's 0.01 approximation epsilon).
//! * `Matrix3D.interpolate(from, to, percent)` (static) / `interpolateTo`:
//!   translation lerped linearly in f64; rotation slerped between quaternions read
//!   straight from the raw matrices (scale left in - corpus `matrix3d_interpolate`
//!   shows a scale(4)+rot90 midpoint of 0.847998/0.529999 instead of the naive
//!   0.707107); scale discarded (recomposed as unit scale via the quaternion
//!   path). Short-arc handling: `dot < 0` flips q1; `dot > 0.9995` falls back to
//!   linear; `len == 0` yields identity. Null arguments are host-checked
//!   (`TypeError #2007 "Parameter fromMat/toMat must be non-null."`).
//! * `pointAt` is a stub in Ruffle and is out of scope here.
//!
//! # Errors
//!
//! [`Matrix3DError`] carries Flash's exact error ids, classes and messages:
//! #2007 TypeError "Parameter {name} must be non-null.", #2004 ArgumentError "One
//! of the parameters is invalid.", #2183 ArgumentError "Scale values must not be
//! zero.", #2187 Error "Invalid orientation style {s}.  Value must be one of
//! 'Orientation3D.EULER_ANGLES', 'Orientation3D.AXIS_ANGLE', or
//! 'Orientation3D.QUATERNION'." (note the double space), #1126 RangeError "Cannot
//! change the length of a fixed Vector.".
//!
//! # Deviations from Ruffle (all corpus-driven, see above)
//!
//! 1. `decompose` uses QR/Gram-Schmidt (Flash truth per `matrix3d_compose`
//!    output.txt) instead of plain column normalization.
//! 2. `recompose` validates quaternion rotations (#2004) like Flash; Ruffle
//!    stubs/omits the validation.
//! 3. `appendRotation` uses Flash's zero-axis diagonal (`cos`) and the three-product
//!    pivot path; Ruffle uses the OpenFL closed form (the corpus marks
//!    `matrix3d_append_rotation` as `known_failure` for Ruffle - output.txt is
//!    Flash truth).
//! 4. `copyRawDataFrom` maps source holes to NaN instead of Ruffle's panic.

#![allow(dead_code)] // integration surface may exceed what this file's tests use

include!("avm2_matrix3d/matrix3d_math.rs");
include!("avm2_matrix3d/tests.rs");
