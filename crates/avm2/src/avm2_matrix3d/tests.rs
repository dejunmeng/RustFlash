#[cfg(test)]
mod tests {
    use super::*;

    fn mat(v: [f64; 16]) -> Matrix3D {
        Matrix3D::with_raw_data(Some(&v[..]))
    }

    fn ones(v: f64) -> Matrix3D {
        mat([v; 16])
    }

    fn range16() -> [f64; 16] {
        let mut v = [0.0f64; 16];
        for (i, slot) in v.iter_mut().enumerate() {
            *slot = i as f64 + 1.0;
        }
        v
    }

    /// Exact f64 comparison against corpus values (corpus numbers are f32-widened,
    /// so equality is bit-exact); NaN matches NaN.
    fn assert_raw(m: &Matrix3D, expected: [f64; 16]) {
        let got = m.raw_data();
        for i in 0..16 {
            if expected[i].is_nan() {
                assert!(got[i].is_nan(), "element {i}: expected NaN, got {}", got[i]);
            } else {
                assert_eq!(got[i], expected[i], "element {i}: got {}, expected {}", got[i], expected[i]);
            }
        }
    }

    /// Compare like the corpus `matrix3d_interpolate` dump: round to 6 decimals.
    fn assert_close6(got: f64, expected: f64) {
        let r6 = (got * 1e6).round() / 1e6;
        assert!(
            (r6 - expected).abs() < 1e-9,
            "got {got} (r6 {r6}), expected {expected}"
        );
    }

    // ---------------------------------------------------------------- constructors

    #[test]
    fn constructor_and_identity() {
        // Corpus matrix3d_constructor_clone: null, [], [1], [1,2], 15 and 17 element
        // vectors all produce the identity; the 16-element vector is copied.
        assert_eq!(Matrix3D::with_raw_data(None), Matrix3D::new());
        assert_eq!(Matrix3D::with_raw_data(Some(&[])), Matrix3D::new());
        assert_eq!(Matrix3D::with_raw_data(Some(&[1.0])), Matrix3D::new());
        assert_eq!(Matrix3D::with_raw_data(Some(&[1.0, 2.0])), Matrix3D::new());
        let v15 = [7.0f64; 15];
        assert_eq!(Matrix3D::with_raw_data(Some(&v15[..])), Matrix3D::new());
        let v17 = [7.0f64; 17];
        assert_eq!(Matrix3D::with_raw_data(Some(&v17[..])), Matrix3D::new());

        let m = Matrix3D::with_raw_data(Some(&range16()[..]));
        assert_eq!(m.raw_data(), range16());

        // The constructor copies (corpus: mutating the source vector afterwards has
        // no effect).
        let mut src = range16();
        let m2 = Matrix3D::with_raw_data(Some(&src[..]));
        src[0] = 999.0;
        assert_eq!(src[0], 999.0); // the mutation really happened...
        assert_eq!(m2.m11(), 1.0); // ...but the matrix is unaffected

        // identity() resets.
        let mut m3 = m.clone();
        m3.identity();
        assert_eq!(m3, Matrix3D::new());

        // clone() is independent.
        let mut c = m.clone();
        c.set_m11(42.0);
        assert_eq!(m.m11(), 1.0);
        assert_eq!(c.m11(), 42.0);
    }

    #[test]
    fn raw_data_f32_truncation() {
        // Corpus matrix3d_raw_data testPrecision.
        let m = ones(1.0000001);
        assert_eq!(m.m11(), 1.0000001192092896);
        let m = ones(1.00000001);
        assert_eq!(m.m11(), 1.0);
        let m = ones(1.0e50);
        assert!(m.m11().is_infinite());

        // Special values round-trip (corpus testSpecialValues).
        let m = mat([
            f64::NAN, f64::INFINITY, -f64::INFINITY, 0.0, 1.0, f64::NAN, 2.0, 3.0,
            f64::INFINITY, -f64::INFINITY, f64::NAN, f64::INFINITY, -f64::INFINITY, 0.0, 0.0,
            f64::NAN,
        ]);
        let r = m.raw_data();
        assert!(r[0].is_nan() && r[5].is_nan() && r[10].is_nan() && r[15].is_nan());
        assert_eq!(r[1], f64::INFINITY);
        assert_eq!(r[2], -f64::INFINITY);
        assert_eq!(r[8], f64::INFINITY);
        assert_eq!(r[12], -f64::INFINITY);
    }

    #[test]
    fn set_raw_data_length_rule_and_copy() {
        // Corpus matrix3d_raw_data testSetLengths: 0, 1, 15, 17, 32 are no-ops; 16 applies.
        let original = range16();
        let mut m = mat(original);
        for len in [0usize, 1, 15, 17, 32] {
            let data = vec![100.0f64; len];
            m.set_raw_data(&data);
            assert_eq!(m.raw_data(), original, "length {len} must be a no-op");
        }
        m.set_raw_data(&[100.0f64; 16]);
        assert_eq!(m.raw_data(), [100.0f64; 16]);

        // Setter copies (corpus testSetIsCopy).
        let mut src = range16();
        let mut m2 = Matrix3D::new();
        m2.set_raw_data(&src);
        src[0] = 1000.0;
        assert_eq!(src[0], 1000.0);
        assert_eq!(m2.m11(), 1.0);

        // Getter copies (corpus testGetIsCopy).
        let m3 = mat(range16());
        let a = m3.raw_data();
        let b = m3.raw_data();
        assert_eq!(a, b);
        assert_eq!(m3.raw_data(), range16());
    }

    #[test]
    fn element_accessor_mapping() {
        // mIJ == raw[(I-1)*4 + (J-1)] (task-specified mapping; Flash rawData order).
        let m = mat(range16());
        assert_eq!(m.m11(), 1.0);
        assert_eq!(m.m12(), 2.0);
        assert_eq!(m.m13(), 3.0);
        assert_eq!(m.m14(), 4.0);
        assert_eq!(m.m21(), 5.0);
        assert_eq!(m.m22(), 6.0);
        assert_eq!(m.m23(), 7.0);
        assert_eq!(m.m24(), 8.0);
        assert_eq!(m.m31(), 9.0);
        assert_eq!(m.m32(), 10.0);
        assert_eq!(m.m33(), 11.0);
        assert_eq!(m.m34(), 12.0);
        assert_eq!(m.m41(), 13.0);
        assert_eq!(m.m42(), 14.0);
        assert_eq!(m.m43(), 15.0);
        assert_eq!(m.m44(), 16.0);

        // Setters truncate like every other write path.
        let mut m2 = Matrix3D::new();
        m2.set_m12(1.00000001);
        assert_eq!(m2.m12(), 1.0);
        m2.set_m44(1.0e50);
        assert!(m2.m44().is_infinite());
        m2.set_m23(f64::NAN);
        assert!(m2.m23().is_nan());
    }

    // ---------------------------------------------------------------- position

    #[test]
    fn position_corpus() {
        // Corpus matrix3d_position.
        let m = mat(range16());
        assert_eq!(m.position(), [13.0, 14.0, 15.0, 0.0]); // w is 0.0, not 1.0!

        // raw[15] is irrelevant (corpus "unusual rawData[15]").
        let mut m2 = mat(range16());
        m2.set_m44(f64::NAN);
        assert_eq!(m2.position(), [13.0, 14.0, 15.0, 0.0]);

        // NaN / infinities pass through.
        let mut m3 = Matrix3D::new();
        m3.set_m41(f64::NAN);
        m3.set_m42(f64::INFINITY);
        m3.set_m43(-f64::INFINITY);
        let p = m3.position();
        assert!(p[0].is_nan());
        assert_eq!(p[1], f64::INFINITY);
        assert_eq!(p[2], -f64::INFINITY);
        assert_eq!(p[3], 0.0);

        // Setter writes x/y/z only, ignores w (corpus testSetter).
        let mut m4 = mat(range16());
        m4.set_position([101.0, 102.0, 103.0, 999.0]);
        assert_eq!(m4.raw_data()[12], 101.0);
        assert_eq!(m4.raw_data()[13], 102.0);
        assert_eq!(m4.raw_data()[14], 103.0);
        assert_eq!(m4.raw_data()[15], 16.0);

        // Setter f32 truncation (corpus precision).
        m4.set_position([1.0e50, 1.00000001, 0.0, 0.0]);
        assert!(m4.raw_data()[12].is_infinite());
        assert_eq!(m4.raw_data()[13], 1.0);
    }

    // ---------------------------------------------------------------- append / prepend

    #[test]
    fn append_prepend_corpus() {
        // Corpus matrix3d main: mat.prepend(mat) on [1..12,29,31,33,36] -> square.
        let mut m = mat([
            1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 29.0, 31.0, 33.0,
            36.0,
        ]);
        let snapshot = m.clone();
        m.prepend(&snapshot); // aliased prepend (safe-Rust form; see method docs)
        assert_raw(
            &m,
            [
                154.0, 168.0, 182.0, 200.0, 330.0, 364.0, 398.0, 440.0, 506.0, 560.0, 614.0,
                680.0, 1525.0, 1690.0, 1855.0, 2056.0,
            ],
        );

        // Corpus matrix3d_append: values.append(identity) == values and
        // identity.append(values) == values.
        let v = mat(range16());
        let mut a = v.clone();
        a.append(&Matrix3D::new());
        assert_eq!(a.raw_data(), v.raw_data());
        let mut b = Matrix3D::new();
        b.append(&v);
        assert_eq!(b.raw_data(), v.raw_data());

        // append(lhs) == lhs * this; prepend(rhs) == this * rhs; the two orders of
        // the same pair agree across methods and disagree between methods.
        let mut r = Matrix3D::new();
        r.append_rotation(90.0, [0.0, 0.0, 1.0, 0.0], None);
        let mut t = Matrix3D::new();
        t.append_translation(10.0, 0.0, 0.0);
        let mut c1 = r.clone();
        c1.append(&t); // r * t? no: append(t) = t * r
        let mut c2 = t.clone();
        c2.prepend(&r); // t * r - same product
        assert_eq!(c1.raw_data(), c2.raw_data());
        let mut c3 = r.clone();
        c3.prepend(&t); // r * t - the other order
        assert_ne!(c1.raw_data(), c3.raw_data());

        // NaN in the lhs propagates (corpus "NaN lhs").
        let mut nan_m = Matrix3D::new();
        nan_m.set_m41(f64::NAN);
        let mut target = mat(range16());
        target.append(&nan_m);
        assert!(target.m41().is_nan());
    }

    #[test]
    fn append_translation_precision_corpus() {
        // Corpus matrix3d_precision testAppendTranslation: f32 add of an f32-cast
        // argument - the cast point is observable.
        let mut m = ones(1.1920928955078125e-7); // 2^-23
        let f = 1.0000000596046448; // f32 -> 1.0
        m.append_translation(f, f, f);
        assert_eq!(m.raw_data()[12], 1.0000001192092896); // f32(1 + 2^-23)
        assert_eq!(m.raw_data()[13], 1.0000001192092896);
        assert_eq!(m.raw_data()[14], 1.0000001192092896);
    }

    #[test]
    fn prepend_translation_precision_corpus() {
        // Corpus matrix3d_precision testPrependTranslation: full f32 product with
        // observable left-to-right accumulation.
        let mut m = ones(3.0);
        m.prepend_translation(1.0000001, 1.0000001, 1.0000001);
        assert_eq!(m.raw_data()[12], 12.000001907348633);
        assert_eq!(m.raw_data()[13], 12.000001907348633);
        assert_eq!(m.raw_data()[14], 12.000001907348633);
    }

    #[test]
    fn scale_corpus_and_zero_error() {
        // Corpus matrix3d_precision testAppendScale/testPrependScale:
        // f32(1.0000000596046448) == 1.0 so 3 x 1 == 3.
        let f = 1.0000000596046448;
        let mut m = ones(3.0);
        m.append_scale(f, f, f).unwrap();
        assert_eq!(m.raw_data()[0], 3.0);
        assert_eq!(m.raw_data()[5], 3.0);
        assert_eq!(m.raw_data()[10], 3.0);

        let mut m = ones(3.0);
        m.prepend_scale(f, f, f).unwrap();
        assert_eq!(m.raw_data()[0], 3.0);
        assert_eq!(m.raw_data()[5], 3.0);
        assert_eq!(m.raw_data()[10], 3.0);

        // #2183 on zero (corpus matrix3d_append_prepend_scale).
        let mut m = mat(range16());
        let e = m.append_scale(0.0, 1.0, 1.0).unwrap_err();
        assert_eq!(e, Matrix3DError::ZeroScale);
        assert_eq!(e.error_id(), 2183);
        assert_eq!(e.error_class(), "ArgumentError");
        assert_eq!(e.message(), "Scale values must not be zero.");
        assert_eq!(m.raw_data(), range16()); // untouched on error

        let mut m = mat(range16());
        assert_eq!(
            m.prepend_scale(1.0, -0.0, 1.0).unwrap_err(),
            Matrix3DError::ZeroScale
        );
        assert_eq!(m.raw_data(), range16());

        // NaN does NOT trigger the check (Ruffle's is_zero() shape).
        let mut m = Matrix3D::new();
        m.append_scale(f64::NAN, 1.0, 1.0).unwrap();
        assert!(m.m11().is_nan());
        assert_eq!(m.m22(), 1.0);
    }

    // ---------------------------------------------------------------- append_rotation

    #[test]
    fn append_rotation_zero_degrees() {
        // Corpus matrix3d_append_rotation testDegreesZero: 0 degrees gives the
        // identity for unit, non-unit and -0 degrees alike.
        for axis in [
            [1.0, 0.0, 0.0, 0.0],
            [0.0, 1.0, 0.0, 0.0],
            [0.0, 0.0, 1.0, 0.0],
            [3.0, 4.0, 0.0, 0.0],
        ] {
            let mut m = Matrix3D::new();
            m.append_rotation(0.0, axis, None);
            assert_eq!(m, Matrix3D::new(), "axis {axis:?}");
        }
        let mut m = Matrix3D::new();
        m.append_rotation(-0.0, [1.0, 0.0, 0.0, 0.0], None);
        assert_eq!(m, Matrix3D::new());
    }

    #[test]
    fn append_rotation_special_axes() {
        // Corpus: NaN axis and infinite axis at 0 degrees both give
        // NaN,NaN,NaN,0,NaN,NaN,NaN,0,NaN,NaN,NaN,0,NaN,NaN,NaN,1
        let nan_pattern = [
            f64::NAN, f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN, f64::NAN, 0.0, f64::NAN,
            f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN, f64::NAN, 1.0,
        ];
        let mut m = Matrix3D::new();
        m.append_rotation(0.0, [f64::NAN, 0.0, 0.0, 0.0], None);
        assert_raw(&m, nan_pattern);

        let mut m = Matrix3D::new();
        m.append_rotation(0.0, [f64::INFINITY, 0.0, 0.0, 0.0], None);
        assert_raw(&m, nan_pattern);
    }

    #[test]
    fn append_rotation_special_degrees() {
        // Corpus testDegreesSpecial: NaN/Infinity degrees give the same all-NaN
        // pattern (with [3,7,11] = 0 and [15] = 1) for unit and zero axes.
        let nan_pattern = [
            f64::NAN, f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN, f64::NAN, 0.0, f64::NAN,
            f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN, f64::NAN, 1.0,
        ];
        let mut m = Matrix3D::new();
        m.append_rotation(f64::NAN, [1.0, 0.0, 0.0, 0.0], None);
        assert_raw(&m, nan_pattern);

        let mut m = Matrix3D::new();
        m.append_rotation(f64::NAN, [0.0, 0.0, 0.0, 0.0], None);
        assert_raw(&m, nan_pattern);

        let mut m = Matrix3D::new();
        m.append_rotation(f64::INFINITY, [1.0, 0.0, 0.0, 0.0], None);
        assert_raw(&m, nan_pattern);

        let mut m = Matrix3D::new();
        m.append_rotation(f64::INFINITY, [0.0, 0.0, 0.0, 0.0], None);
        assert_raw(&m, nan_pattern);
    }

    #[test]
    fn append_rotation_zero_axis() {
        // Corpus testAxisZero: Flash's zero-axis diagonal is `cos` (NOT the OpenFL
        // 0): 180 degrees gives diag(-1,-1,-1,1). This is one of the two Ruffle
        // known_failures - output.txt is Flash truth.
        let mut m = Matrix3D::new();
        m.append_rotation(0.0, [0.0, 0.0, 0.0, 0.0], None);
        assert_eq!(m, Matrix3D::new());

        let mut m = Matrix3D::new();
        m.append_rotation(180.0, [0.0, 0.0, 0.0, 0.0], None);
        assert_raw(
            &m,
            [
                -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0,
                1.0,
            ],
        );
    }

    #[test]
    fn append_rotation_pivot() {
        // Corpus testPivotPoint.
        let mut m = Matrix3D::new();
        m.append_rotation(0.0, [1.0, 2.0, 3.0, 0.0], Some([10.0, 20.0, 30.0, 0.0]));
        assert_eq!(m, Matrix3D::new());

        let mut m = Matrix3D::new();
        m.append_rotation(0.0, [1.0, 2.0, 3.0, 0.0], None);
        assert_eq!(m, Matrix3D::new());

        // Zero axis + NaN pivot: ALL 16 elements NaN - the three-product pivot path
        // poisons every entry through 0*NaN (the second Ruffle known_failure).
        let mut m = Matrix3D::new();
        m.append_rotation(
            90.0,
            [0.0, 0.0, 0.0, 0.0],
            Some([f64::NAN, f64::NAN, f64::NAN, 0.0]),
        );
        assert_raw(&m, [f64::NAN; 16]);

        // Pivot semantics: 180 degrees about Z through (10,0,0) fixes (10,0,0) and
        // maps (20,0,0) to (0,0,0).
        let mut m = Matrix3D::new();
        m.append_rotation(180.0, [0.0, 0.0, 1.0, 0.0], Some([10.0, 0.0, 0.0, 0.0]));
        let p1 = m.transform_vector([10.0, 0.0, 0.0, 0.0]);
        assert!((p1[0] - 10.0).abs() < 1e-9, "pivot not fixed: {p1:?}");
        assert!(p1[1].abs() < 1e-9 && p1[2].abs() < 1e-9);
        let p2 = m.transform_vector([20.0, 0.0, 0.0, 0.0]);
        assert!(p2[0].abs() < 1e-9, "expected (0,0,0), got {p2:?}");
        assert!(p2[1].abs() < 1e-9 && p2[2].abs() < 1e-9);
    }

    #[test]
    fn append_rotation_integration() {
        // Corpus testIntegration: appending a 0-degree rotation to a distinct-entry
        // matrix leaves it untouched (exercises the R * this multiply).
        let mut m = mat(range16());
        m.append_rotation(0.0, [1.0, 0.0, 0.0, 0.0], None);
        assert_eq!(m.raw_data(), range16());
    }

    #[test]
    fn prepend_rotation_corpus() {
        // Corpus matrix3d main: prependRotation(90, X_AXIS) on the row-copied matrix.
        let mut m = mat([
            100.0, 500.0, 900.0, 1300.0, 200.0, 600.0, 1000.0, 1400.0, 300.0, 700.0, 1100.0,
            1500.0, 400.0, 800.0, 1200.0, 1600.0,
        ]);
        m.prepend_rotation(90.0, [1.0, 0.0, 0.0, 0.0], None);
        assert_raw(
            &m,
            [
                100.0, 500.0, 900.0, 1300.0, 300.0, 700.0, 1100.0, 1500.0, -200.0, -600.0,
                -1000.0, -1400.0, 400.0, 800.0, 1200.0, 1600.0,
            ],
        );

        // prependRotation(90) == prepend(appendRotation matrix): this = this * m.
        let base = mat(range16());
        let mut a = base.clone();
        a.prepend_rotation(33.0, [1.0, 2.0, 3.0, 0.0], None);
        let mut b = base.clone();
        let mut m = Matrix3D::new();
        m.append_rotation(33.0, [1.0, 2.0, 3.0, 0.0], None);
        b.prepend(&m);
        assert_eq!(a.raw_data(), b.raw_data());
    }

    // ---------------------------------------------------------------- transpose

    #[test]
    fn transpose_corpus() {
        // Corpus matrix3d_transpose.
        let mut m = mat(range16());
        m.transpose();
        assert_raw(
            &m,
            [
                1.0, 5.0, 9.0, 13.0, 2.0, 6.0, 10.0, 14.0, 3.0, 7.0, 11.0, 15.0, 4.0, 8.0, 12.0,
                16.0,
            ],
        );
        m.transpose();
        assert_eq!(m.raw_data(), range16()); // double transpose

        // Swap-set check: (1,4) (2,8) (3,12) (6,9) (7,13) (11,14); diagonal fixed.
        let mut m = Matrix3D::new();
        m.set_m12(1.0);
        m.set_m13(2.0);
        m.set_m14(3.0);
        m.set_m23(4.0);
        m.set_m24(5.0);
        m.set_m34(6.0);
        m.set_m21(11.0);
        m.set_m31(12.0);
        m.set_m41(13.0);
        m.set_m32(14.0);
        m.set_m42(15.0);
        m.set_m43(16.0);
        m.set_m11(100.0);
        m.set_m22(200.0);
        m.set_m33(300.0);
        m.set_m44(400.0);
        m.transpose();
        assert_eq!(m.m21(), 1.0);
        assert_eq!(m.m12(), 11.0);
        assert_eq!(m.m31(), 2.0);
        assert_eq!(m.m13(), 12.0);
        assert_eq!(m.m41(), 3.0);
        assert_eq!(m.m14(), 13.0);
        assert_eq!(m.m32(), 4.0);
        assert_eq!(m.m23(), 14.0);
        assert_eq!(m.m42(), 5.0);
        assert_eq!(m.m24(), 15.0);
        assert_eq!(m.m43(), 6.0);
        assert_eq!(m.m34(), 16.0);
        assert_eq!(m.m11(), 100.0);
        assert_eq!(m.m22(), 200.0);
        assert_eq!(m.m33(), 300.0);
        assert_eq!(m.m44(), 400.0);
    }

    // ---------------------------------------------------------------- determinant

    #[test]
    fn determinant_corpus() {
        assert_eq!(Matrix3D::new().determinant(), 1.0);

        let mut m = Matrix3D::new();
        m.append_scale(2.0, 3.0, 4.0).unwrap();
        assert_eq!(m.determinant(), 24.0);

        // Mirrored x: -1.
        let mut m = Matrix3D::new();
        m.set_m11(-1.0);
        assert_eq!(m.determinant(), -1.0);

        // Translation only: 1 (fast path ignores the translation column).
        let mut m = Matrix3D::new();
        m.append_translation(5.0, 6.0, 7.0);
        assert_eq!(m.determinant(), 1.0);

        // Zero matrix: 0.
        assert_eq!(mat([0.0; 16]).determinant(), 0.0);

        // Corpus matrix3d_determinant: the fast path ignores raw[12..14] entirely,
        // even NaN ("zero index 12 = NaN: 0"), but raw[15] folds in ("zero index 15
        // = NaN: NaN").
        let mut m = mat([0.0; 16]);
        m.set_m41(f64::NAN);
        assert_eq!(m.determinant(), 0.0);
        m.set_m41(0.0);
        m.set_m42(f64::NAN);
        assert_eq!(m.determinant(), 0.0);
        m.set_m42(0.0);
        m.set_m43(f64::NAN);
        assert_eq!(m.determinant(), 0.0);
        m.set_m43(0.0);
        m.set_m44(f64::NAN);
        assert!(m.determinant().is_nan());

        // "identity index 0 = Infinity: Infinity" / "identity index 1 = Infinity:
        // NaN" - the 0*Inf contamination shape.
        let mut m = Matrix3D::new();
        m.set_m11(f64::INFINITY);
        assert!(m.determinant().is_infinite());
        let mut m = Matrix3D::new();
        m.set_m12(f64::INFINITY);
        assert!(m.determinant().is_nan());
        let mut m = Matrix3D::new();
        m.set_m11(-f64::INFINITY);
        assert_eq!(m.determinant(), f64::NEG_INFINITY);
    }

    #[test]
    fn determinant_precision_corpus() {
        // Corpus matrix3d_precision testDeterminant: f32 overflow of the folded
        // product, plus the two Laplace +-Infinity cases.
        let m = mat([
            1.0e10, 0.0, 0.0, 0.0, 0.0, 1.0e10, 0.0, 0.0, 0.0, 0.0, 1.0e10, 0.0, 0.0, 0.0, 0.0,
            1.0e10,
        ]);
        assert!(m.determinant().is_infinite());

        let m = mat([
            0.0, 10.0, 20.0, 10.0, 1.0e37, 20.0, 30.0, 10.0, 0.0, 30.0, 10.0, 20.0, 1.0e37,
            10.0, 20.0, 30.0,
        ]);
        assert!(m.determinant().is_infinite());

        let m = mat([
            1.0e37, 10.0, 20.0, 10.0, 0.0, 20.0, 30.0, 10.0, 1.0e37, 30.0, 10.0, 20.0, 0.0, 10.0,
            20.0, 30.0,
        ]);
        assert_eq!(m.determinant(), f64::NEG_INFINITY);
    }

    // ---------------------------------------------------------------- invert

    #[test]
    fn invert_corpus() {
        // Corpus matrix3d_invert.
        let mut m = Matrix3D::new();
        assert!(m.invert());
        assert_eq!(m, Matrix3D::new());

        let mut m = Matrix3D::new();
        m.append_translation(10.0, 20.0, 30.0);
        assert_eq!(m.determinant(), 1.0);
        assert!(m.invert());
        assert_raw(
            &m,
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, -10.0, -20.0, -30.0,
                1.0,
            ],
        );

        let mut m = Matrix3D::new();
        m.append_scale(2.0, 2.0, 2.0).unwrap();
        assert_eq!(m.determinant(), 8.0);
        assert!(m.invert());
        assert_raw(
            &m,
            [
                0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 0.5, 0.0, 0.0, 0.0, 0.0, 1.0,
            ],
        );

        let mut m = Matrix3D::new();
        m.append_scale(2.0, 3.0, 4.0).unwrap();
        assert_eq!(m.determinant(), 24.0);
        assert!(m.invert());
        assert_eq!(m.m11(), 0.5);
        assert_eq!(m.m22(), 0.3333333432674408); // f32 1/3
        assert_eq!(m.m33(), 0.25);

        // Rotation corpus (0.3 X, 0.5 Y, 0.7 Z appended).
        let mut m = Matrix3D::new();
        m.append_rotation(0.3, [1.0, 0.0, 0.0, 0.0], None);
        m.append_rotation(0.5, [0.0, 1.0, 0.0, 0.0], None);
        m.append_rotation(0.7, [0.0, 0.0, 1.0, 0.0], None);
        assert!((m.determinant() - 0.9999999403953552).abs() < 1e-6);
        assert!(m.invert());
        let expected = [
            0.9998874068260193, -0.012171145528554916, 0.008789733052253723, 0.0,
            0.012216536328196526, 0.9999122023582458, -0.00512896291911602, 0.0,
            -0.00872653815895319, 0.005235764663666487, 0.999948263168335, 0.0, 0.0, 0.0, 0.0,
            1.0,
        ];
        let got = m.raw_data();
        for i in 0..16 {
            assert!(
                (got[i] - expected[i]).abs() < 1e-6,
                "element {i}: got {}, expected {}",
                got[i], expected[i]
            );
        }
    }

    #[test]
    fn invert_singular_and_edge() {
        // Singular: false + untouched.
        let mut m = mat([0.0; 16]);
        assert!(!m.invert());
        assert_eq!(m.raw_data(), [0.0; 16]);

        // |det| within the 1e-11 epsilon: false + untouched.
        let before = {
            let mut m = Matrix3D::new();
            m.append_scale(1.0e-6, 1.0e-6, 1.0e-6).unwrap();
            m
        };
        let mut m = before.clone();
        assert!(!m.invert());
        assert_eq!(m.raw_data(), before.raw_data());

        // NaN determinant: false + untouched.
        let mut m = mat(range16());
        m.set_m11(f64::NAN);
        let snapshot = m.raw_data();
        assert!(!m.invert());
        let after = m.raw_data();
        for i in 0..16 {
            if snapshot[i].is_nan() {
                assert!(after[i].is_nan());
            } else {
                assert_eq!(after[i], snapshot[i]);
            }
        }

        // Infinite determinant: proceeds (1/d = 0) and returns true.
        let mut m = Matrix3D::new();
        m.set_m11(f64::INFINITY);
        assert!(m.invert());
        assert_eq!(m.m11(), 0.0);
    }

    // ---------------------------------------------------------------- transform vectors

    #[test]
    fn transform_vector_corpus() {
        // Corpus matrix3d_transform_vector.
        let m = mat(range16());
        assert_eq!(m.transform_vector([1.0, 2.0, 3.0, 0.0]), [51.0, 58.0, 65.0, 72.0]);
        // w set -> ignored; NO perspective division (w stays 72, not 1).
        assert_eq!(m.transform_vector([1.0, 2.0, 3.0, 999.0]), [51.0, 58.0, 65.0, 72.0]);

        for v in [
            [f64::NAN, 2.0, 3.0, 0.0],
            [1.0, f64::NAN, 3.0, 0.0],
            [1.0, 2.0, f64::NAN, 0.0],
            [f64::INFINITY, -f64::INFINITY, f64::NAN, 0.0],
        ] {
            let r = m.transform_vector(v);
            assert!(r.iter().all(|x| x.is_nan()), "{v:?} -> {r:?}");
        }

        // Corpus matrix3d_precision: f32 input cast is observable.
        let ones_m = ones(1.0);
        // 1.00000001 -> f32 1.0: 1+1+1+1 = 4 (division would give 1).
        assert_eq!(
            ones_m.transform_vector([1.00000001, 1.00000001, 1.00000001, 0.0]),
            [4.0, 4.0, 4.0, 4.0]
        );
        // 1e50 -> f32 Infinity.
        let r = ones_m.transform_vector([1.0e50, 1.0e50, 1.0e50, 0.0]);
        assert!(r.iter().all(|x| x.is_infinite()));
        // matrix8 x 4e37: f32 overflow (transformVectors below stays finite).
        let m8 = ones(8.0);
        let r = m8.transform_vector([4.0e37, 4.0e37, 4.0e37, 0.0]);
        assert!(r.iter().all(|x| x.is_infinite()));
    }

    #[test]
    fn delta_transform_vector_corpus() {
        let m = mat(range16());
        assert_eq!(m.delta_transform_vector([1.0, 2.0, 3.0, 0.0]), [38.0, 44.0, 50.0, 56.0]);
        assert_eq!(m.delta_transform_vector([1.0, 2.0, 3.0, 999.0]), [38.0, 44.0, 50.0, 56.0]);

        for v in [
            [f64::NAN, 2.0, 3.0, 0.0],
            [1.0, f64::NAN, 3.0, 0.0],
            [1.0, 2.0, f64::NAN, 0.0],
            [f64::INFINITY, -f64::INFINITY, f64::NAN, 0.0],
        ] {
            let r = m.delta_transform_vector(v);
            assert!(r.iter().all(|x| x.is_nan()), "{v:?} -> {r:?}");
        }

        // Corpus matrix3d_precision: f32 cast of the input.
        let ones_m = ones(1.0);
        assert_eq!(
            ones_m.delta_transform_vector([1.00000001, 1.00000001, 1.00000001, 0.0]),
            [3.0, 3.0, 3.0, 3.0]
        );
        let r = ones_m.delta_transform_vector([1.0e50, 1.0e50, 1.0e50, 0.0]);
        assert!(r.iter().all(|x| x.is_infinite()));
    }

    #[test]
    fn transform_vectors_corpus() {
        // Corpus matrix3d main: the post-prepend matrix over vin [1..10].
        let m = mat([
            154.0, 168.0, 182.0, 200.0, 330.0, 364.0, 398.0, 440.0, 506.0, 560.0, 614.0, 680.0,
            1525.0, 1690.0, 1855.0, 2056.0,
        ]);
        let mut vout = Vec::new();
        m.transform_vectors(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0],
            &mut vout,
            false,
        )
        .unwrap();
        assert_eq!(
            vout,
            vec![
                3857.0, 4266.0, 4675.0, 6827.0, 7542.0, 8257.0, 9797.0, 10818.0, 11839.0
            ]
        );

        // Corpus matrix3d_precision testTransformVectors: f64 ("higher precision").
        let ones_m = ones(1.0);
        let mut vout = Vec::new();
        ones_m
            .transform_vectors(
                &[1.0e50, 1.0e50, 1.0e50],
                &mut vout,
                false,
            )
            .unwrap();
        // 1e50+1e50+1e50 rounds to 3.0000000000000002e50 in f64; Flash's trace
        // rounds to 15 significant digits ("3.00000000000000e+50").
        assert_eq!(vout, vec![3.0000000000000002e50, 3.0000000000000002e50, 3.0000000000000002e50]);

        let m8 = ones(8.0);
        let mut vout = Vec::new();
        m8.transform_vectors(&[4.0e37, 4.0e37, 4.0e37], &mut vout, false)
            .unwrap();
        assert!(vout[0].is_finite()); // 24 * 4e37 = 9.6e38, finite in f64
        assert!((vout[0] - 9.6e38).abs() < 1e25);

        let mut vout = Vec::new();
        m8.transform_vectors(&[5.0e37, 5.0e37, 5.0e37], &mut vout, false)
            .unwrap();
        assert!(vout[0].is_finite());
        assert!((vout[0] - 1.2e39).abs() < 1e26);
    }

    #[test]
    fn transform_vectors_length_rules() {
        // Corpus matrix3d_transform_vector testTransformVectors.
        let m = mat(range16());

        // vin not a multiple of 3: trailing partial triplet ignored.
        let mut vout = Vec::new();
        m.transform_vectors(&[1.0, 2.0, 3.0, 4.0], &mut vout, false).unwrap();
        assert_eq!(vout, vec![51.0, 58.0, 65.0]);

        // Empty vout grows to the result length.
        let mut vout = Vec::new();
        m.transform_vectors(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &mut vout, false)
            .unwrap();
        assert_eq!(vout, vec![51.0, 58.0, 65.0, 96.0, 112.0, 128.0]);

        // vout longer than needed: tail untouched, no shrink.
        let mut vout = vec![101.0, 102.0, 103.0, 104.0, 105.0];
        m.transform_vectors(&[1.0, 2.0, 3.0], &mut vout, false).unwrap();
        assert_eq!(vout, vec![51.0, 58.0, 65.0, 104.0, 105.0]);

        // Empty vin: no writes, no resize.
        let mut vout = vec![101.0, 102.0, 103.0];
        m.transform_vectors(&[], &mut vout, false).unwrap();
        assert_eq!(vout, vec![101.0, 102.0, 103.0]);

        // Fixed vout with enough room: works, fixed flag irrelevant.
        let mut vout = vec![0.0; 6];
        m.transform_vectors(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &mut vout, true)
            .unwrap();
        assert_eq!(vout, vec![51.0, 58.0, 65.0, 96.0, 112.0, 128.0]);

        // Corpus main: fixed vout length 10 with vin length 10 -> 9 written, slot 9
        // untouched ("3857,...,11839,0").
        let m2 = mat([
            154.0, 168.0, 182.0, 200.0, 330.0, 364.0, 398.0, 440.0, 506.0, 560.0, 614.0, 680.0,
            1525.0, 1690.0, 1855.0, 2056.0,
        ]);
        let mut vout = vec![0.0; 10];
        m2.transform_vectors(
            &[1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0],
            &mut vout,
            true,
        )
        .unwrap();
        assert_eq!(
            vout,
            vec![
                3857.0, 4266.0, 4675.0, 6827.0, 7542.0, 8257.0, 9797.0, 10818.0, 11839.0, 0.0
            ]
        );

        // Fixed vout too small: #1126, vout untouched.
        let mut vout = vec![0.0; 3];
        let e = m
            .transform_vectors(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0], &mut vout, true)
            .unwrap_err();
        assert_eq!(e, Matrix3DError::FixedVectorResize);
        assert_eq!(e.error_id(), 1126);
        assert_eq!(e.error_class(), "RangeError");
        assert_eq!(e.message(), "Cannot change the length of a fixed Vector.");
        assert_eq!(vout, vec![0.0; 3]);
    }

    #[test]
    fn transform_vectors_special_and_inplace() {
        let m = mat(range16());

        // Corpus: special values (NaN, Inf, -Inf) -> NaN outputs.
        let mut vout = Vec::new();
        m.transform_vectors(
            &[f64::NAN, f64::INFINITY, -f64::INFINITY],
            &mut vout,
            false,
        )
        .unwrap();
        assert!(vout.iter().all(|x| x.is_nan()), "{vout:?}");

        // Corpus "vin and vout are the same object": sequential read-then-write per
        // triplet; a snapshot of vin passed alongside the same buffer reproduces it.
        let mut buf = vec![1.0, 2.0, 3.0, 4.0, 5.0, 6.0];
        let snapshot = buf.clone();
        m.transform_vectors(&snapshot, &mut buf, false).unwrap();
        assert_eq!(buf, vec![51.0, 58.0, 65.0, 96.0, 112.0, 128.0]);
    }

    // ---------------------------------------------------------------- copy column/row

    #[test]
    fn copy_column_corpus() {
        // Corpus matrix3d_copy_column + matrix3d main.
        let mut m = mat(range16());
        let mut out = [0.0f64; 4];
        m.copy_column_to(0, &mut out).unwrap();
        assert_eq!(out, [1.0, 2.0, 3.0, 4.0]);
        m.copy_column_to(1, &mut out).unwrap();
        assert_eq!(out, [5.0, 6.0, 7.0, 8.0]);
        m.copy_column_to(2, &mut out).unwrap();
        assert_eq!(out, [9.0, 10.0, 11.0, 12.0]);
        m.copy_column_to(3, &mut out).unwrap();
        assert_eq!(out, [13.0, 14.0, 15.0, 16.0]); // w = raw[base+3]

        // Out of range -> #2004.
        let e = m.copy_column_to(4, &mut out).unwrap_err();
        assert_eq!(e, Matrix3DError::ArgumentError);
        assert_eq!(e.error_id(), 2004);
        assert_eq!(e.error_class(), "ArgumentError");
        assert_eq!(e.message(), "One of the parameters is invalid.");
        assert_eq!(
            m.copy_column_to(0xFFFFFFFF, &mut out).unwrap_err(),
            Matrix3DError::ArgumentError
        );
        assert_eq!(
            m.copy_column_from(4, [1.0; 4]).unwrap_err(),
            Matrix3DError::ArgumentError
        );

        // copyColumnFrom writes x,y,z,w (corpus main: "3,4,5,6" columns).
        let mut m2 = mat([0.0; 16]);
        for column in 0..4u32 {
            m2.copy_column_from(column, [3.0, 4.0, 5.0, 6.0]).unwrap();
        }
        assert_eq!(
            m2.raw_data(),
            [
                3.0, 4.0, 5.0, 6.0, 3.0, 4.0, 5.0, 6.0, 3.0, 4.0, 5.0, 6.0, 3.0, 4.0, 5.0, 6.0
            ]
        );

        // Error leaves the matrix untouched (corpus "Untouched after error").
        let mut m3 = mat(range16());
        assert!(m3.copy_column_from(4, [101.0, 102.0, 103.0, 104.0]).is_err());
        assert_eq!(m3.raw_data(), range16());

        // Special values round-trip (corpus testSpecial).
        let mut m4 = Matrix3D::new();
        m4.copy_column_from(0, [f64::NAN, f64::INFINITY, -f64::INFINITY, f64::NAN])
            .unwrap();
        let mut out2 = [0.0f64; 4];
        m4.copy_column_to(0, &mut out2).unwrap();
        assert!(out2[0].is_nan());
        assert_eq!(out2[1], f64::INFINITY);
        assert_eq!(out2[2], -f64::INFINITY);
        assert!(out2[3].is_nan());
    }

    #[test]
    fn copy_row_corpus() {
        // Corpus matrix3d main: "Row: Vector3D(1, 5, 9) w=13".
        let mut m = mat(range16());
        let mut out = [0.0f64; 4];
        m.copy_row_to(0, &mut out).unwrap();
        assert_eq!(out, [1.0, 5.0, 9.0, 13.0]);
        m.copy_row_to(1, &mut out).unwrap();
        assert_eq!(out, [2.0, 6.0, 10.0, 14.0]);
        m.copy_row_to(2, &mut out).unwrap();
        assert_eq!(out, [3.0, 7.0, 11.0, 15.0]);
        m.copy_row_to(3, &mut out).unwrap();
        assert_eq!(out, [4.0, 8.0, 12.0, 16.0]);
        assert_eq!(
            m.copy_row_to(4, &mut out).unwrap_err(),
            Matrix3DError::ArgumentError
        );
        assert_eq!(
            m.copy_row_from(4, [1.0; 4]).unwrap_err(),
            Matrix3DError::ArgumentError
        );

        // Corpus main row-copy sequence -> exact matrix.
        let mut m2 = mat(range16());
        m2.copy_row_from(0, [100.0, 200.0, 300.0, 400.0]).unwrap();
        m2.copy_row_from(1, [500.0, 600.0, 700.0, 800.0]).unwrap();
        m2.copy_row_from(2, [900.0, 1000.0, 1100.0, 1200.0]).unwrap();
        m2.copy_row_from(3, [1300.0, 1400.0, 1500.0, 1600.0]).unwrap();
        assert_eq!(
            m2.raw_data(),
            [
                100.0, 500.0, 900.0, 1300.0, 200.0, 600.0, 1000.0, 1400.0, 300.0, 700.0, 1100.0,
                1500.0, 400.0, 800.0, 1200.0, 1600.0
            ]
        );

        // Row-from error leaves the matrix untouched.
        let snapshot = m2.raw_data();
        assert!(m2.copy_row_from(4, [0.0; 4]).is_err());
        assert_eq!(m2.raw_data(), snapshot);
    }

    #[test]
    fn copy_semantics() {
        let a = mat(range16());
        let mut b = Matrix3D::new();
        b.copy_from(&a);
        assert_eq!(b.raw_data(), a.raw_data());
        b.set_m11(99.0);
        assert_eq!(a.m11(), 1.0); // copy, not alias

        let mut c = Matrix3D::new();
        a.copy_to_matrix3d(&mut c);
        assert_eq!(c.raw_data(), a.raw_data());
        c.set_m44(99.0);
        assert_eq!(a.m44(), 16.0);
    }

    #[test]
    fn copy_raw_data_corpus() {
        // Corpus matrix3d main: out.length = 20.
        let m = mat([
            154.0, 168.0, 182.0, 200.0, 330.0, 364.0, 398.0, 440.0, 506.0, 560.0, 614.0, 680.0,
            1525.0, 1690.0, 1855.0, 2056.0,
        ]);
        let mut out = vec![0.0f64; 20];
        m.copy_raw_data_to(&mut out, 1, false, false).unwrap();
        assert_eq!(
            out,
            vec![
                0.0, 154.0, 168.0, 182.0, 200.0, 330.0, 364.0, 398.0, 440.0, 506.0, 560.0, 614.0,
                680.0, 1525.0, 1690.0, 1855.0, 2056.0, 0.0, 0.0, 0.0
            ]
        );

        // Corpus: transposed write at index 2 (source matrix untouched).
        m.copy_raw_data_to(&mut out, 2, true, false).unwrap();
        assert_eq!(
            out,
            vec![
                0.0, 154.0, 154.0, 330.0, 506.0, 1525.0, 168.0, 364.0, 560.0, 1690.0, 182.0,
                398.0, 614.0, 1855.0, 200.0, 440.0, 680.0, 2056.0, 0.0, 0.0
            ]
        );
        assert_eq!(m.m12(), 168.0); // transpose worked on a copy

        // Resize when needed.
        let mut out = Vec::new();
        m.copy_raw_data_to(&mut out, 0, false, false).unwrap();
        assert_eq!(out.len(), 16);
        assert_eq!(out[0], 154.0);
        assert_eq!(out[15], 2056.0);

        // Fixed + too small -> #1126, untouched.
        let mut out = vec![0.0f64; 10];
        let e = m.copy_raw_data_to(&mut out, 0, false, true).unwrap_err();
        assert_eq!(e, Matrix3DError::FixedVectorResize);
        assert_eq!(out, vec![0.0; 10]);

        // copyRawDataFrom with an index offset (corpus matrix3d_copy_raw_data_from).
        let src: Vec<Option<f64>> = (0..20i32).map(|i| Some(i as f64)).collect();
        let mut m2 = Matrix3D::new();
        m2.copy_raw_data_from(&src, 1, false).unwrap();
        assert_eq!(m2.raw_data(), [1.0, 2.0, 3.0, 4.0, 5.0, 6.0, 7.0, 8.0, 9.0, 10.0, 11.0, 12.0, 13.0, 14.0, 15.0, 16.0]);

        // Transposed copy.
        let mut m3 = Matrix3D::new();
        m3.copy_raw_data_from(&src, 0, true).unwrap();
        assert_eq!(
            m3.raw_data(),
            [0.0, 4.0, 8.0, 12.0, 1.0, 5.0, 9.0, 13.0, 2.0, 6.0, 10.0, 14.0, 3.0, 7.0, 11.0, 15.0]
        );

        // index + 16 > len -> #2004, untouched (corpus: 15 entries, offset 13, and
        // 16 entries at offset 1 all throw).
        let short: Vec<Option<f64>> = vec![Some(1.0); 15];
        let mut m4 = ones(9.0);
        assert_eq!(
            m4.copy_raw_data_from(&short, 0, false).unwrap_err(),
            Matrix3DError::ArgumentError
        );
        assert_eq!(m4.raw_data(), [9.0; 16]);
        let exact: Vec<Option<f64>> = vec![Some(2.0); 16];
        assert!(m4.copy_raw_data_from(&exact, 1, false).is_err());
        assert_eq!(m4.raw_data(), [9.0; 16]);
        m4.copy_raw_data_from(&exact, 0, false).unwrap();
        assert_eq!(m4.m11(), 2.0);

        // Holes become NaN (documented deviation: Ruffle panics on holes here).
        let holed: Vec<Option<f64>> = (0..16).map(|i| if i == 1 { None } else { Some(i as f64) }).collect();
        let mut m5 = Matrix3D::new();
        m5.copy_raw_data_from(&holed, 0, false).unwrap();
        assert!(m5.m12().is_nan());
        assert_eq!(m5.m11(), 0.0);
        assert_eq!(m5.m13(), 2.0);
    }

    // ---------------------------------------------------------------- recompose

    #[test]
    fn recompose_euler_corpus() {
        // Corpus matrix3d_compose: T=(1,2,3), rot=(4,5,6) radians, S=(7,8,9).
        // Bit-exact against the f32 right-associated trig chain.
        let mut m = ones(9.0);
        let components = [
            Some([1.0, 2.0, 3.0, 0.0]),
            Some([4.0, 5.0, 6.0, 0.0]),
            Some([7.0, 8.0, 9.0, 0.0]),
        ];
        assert!(m.recompose(&components, Orientation3D::EulerAngles).unwrap());
        assert_raw(
            &m,
            [
                1.9065481424331665, -0.554817259311676, 6.712470054626465, 0.0,
                4.113384246826172, -6.6430840492248535, -1.7174100875854492, 0.0,
                7.31962776184082, 4.96370792388916, -1.668725848197937, 0.0, 1.0, 2.0, 3.0, 1.0,
            ],
        );
    }

    #[test]
    fn recompose_axis_angle_corpus() {
        // Corpus matrix3d_recompose_edge_cases testAxisAngle (recompose side):
        // angle 0 gives the identity rotation regardless of the axis; non-finite
        // angles give the all-NaN matrix (0*NaN contamination through T*(R*S)).
        let mut m = ones(9.0);
        let components = [
            Some([1.0, 2.0, 3.0, 0.0]),
            Some([0.0, 0.0, 0.0, 0.0]),
            Some([1.0, 1.0, 1.0, 0.0]),
        ];
        assert!(m.recompose(&components, Orientation3D::AxisAngle).unwrap());
        assert_raw(
            &m,
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 2.0, 3.0, 1.0,
            ],
        );

        let mut m = ones(9.0);
        let components = [
            Some([1.0, 2.0, 3.0, 0.0]),
            Some([1.0, 2.0, 3.0, 0.0]), // axis (1,2,3), angle 0
            Some([1.0, 1.0, 1.0, 0.0]),
        ];
        assert!(m.recompose(&components, Orientation3D::AxisAngle).unwrap());
        assert_raw(
            &m,
            [
                1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 2.0, 3.0, 1.0,
            ],
        );

        for rot in [
            [f64::NAN, 0.0, 0.0, 0.0],
            [0.0, 0.0, 0.0, f64::NAN],
            [0.0, 0.0, 0.0, f64::INFINITY],
        ] {
            let mut m = ones(9.0);
            let components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some(rot),
                Some([1.0, 1.0, 1.0, 0.0]),
            ];
            assert!(m.recompose(&components, Orientation3D::AxisAngle).unwrap());
            assert_raw(&m, [f64::NAN; 16]);
        }
    }

    #[test]
    fn recompose_zero_scale_corpus() {
        // Corpus matrix3d_recompose_edge_cases testZeroScale: zero scale components
        // are ALLOWED in recompose (no #2183 here - that check belongs to
        // appendScale/prependScale only).
        let cases: [([f64; 4], [f64; 16]); 8] = [
            (
                [7.0, 8.0, 9.0, 0.0],
                [7.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [0.0, 8.0, 9.0, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [7.0, 0.0, 9.0, 0.0],
                [7.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [7.0, 8.0, 0.0, 0.0],
                [7.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [0.0, 0.0, 9.0, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [0.0, 8.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [7.0, 0.0, 0.0, 0.0],
                [7.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [0.0, 0.0, 0.0, 0.0],
                [0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
        ];
        for (scale, expected) in cases {
            let mut m = mat(range16());
            let components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some([0.0, 0.0, 0.0, 0.0]),
                Some(scale),
            ];
            assert!(m.recompose(&components, Orientation3D::EulerAngles).unwrap());
            assert_raw(&m, expected);
        }
    }

    #[test]
    fn recompose_negative_scale_corpus() {
        // Corpus: negative scale mirrors the matrix (no error, no flip).
        let mut m = mat(range16());
        let components = [
            Some([1.0, 2.0, 3.0, 0.0]),
            Some([0.0, 0.0, 0.0, 0.0]),
            Some([-7.0, 8.0, -9.0, 0.0]),
        ];
        assert!(m.recompose(&components, Orientation3D::EulerAngles).unwrap());
        assert_raw(
            &m,
            [
                -7.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, -9.0, 0.0, 1.0, 2.0, 3.0, 1.0,
            ],
        );
    }

    #[test]
    fn recompose_null_and_count_corpus() {
        // Corpus testNullComponents: a null among the first three -> false, matrix
        // untouched.
        for i in 0..3 {
            let mut components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some([4.0, 5.0, 6.0, 0.0]),
                Some([7.0, 8.0, 9.0, 0.0]),
            ];
            components[i] = None;
            let mut m = mat(range16());
            assert!(!m.recompose(&components, Orientation3D::EulerAngles).unwrap());
            assert_eq!(m.raw_data(), range16());
        }

        // Corpus testComponentCount: 0/1/2 -> false; 3 -> true; 4 -> true (the extra
        // entry is ignored even when it would be null).
        let mut m = mat(range16());
        assert!(!m.recompose(&[], Orientation3D::EulerAngles).unwrap());
        assert!(!m.recompose(&[Some([1.0, 2.0, 3.0, 0.0])], Orientation3D::EulerAngles).unwrap());
        assert!(
            !m.recompose(
                &[Some([1.0, 2.0, 3.0, 0.0]), Some([0.0, 0.0, 0.0, 0.0])],
                Orientation3D::EulerAngles
            )
            .unwrap()
        );
        assert_eq!(m.raw_data(), range16());

        let mut m = mat(range16());
        assert!(m
            .recompose(
                &[
                    Some([1.0, 2.0, 3.0, 0.0]),
                    Some([0.0, 0.0, 0.0, 0.0]),
                    Some([7.0, 8.0, 9.0, 0.0]),
                    None, // extra entry, ignored
                ],
                Orientation3D::EulerAngles
            )
            .unwrap());
        assert_raw(
            &m,
            [7.0, 0.0, 0.0, 0.0, 0.0, 8.0, 0.0, 0.0, 0.0, 0.0, 9.0, 0.0, 1.0, 2.0, 3.0, 1.0],
        );
    }

    #[test]
    fn recompose_quaternion_unit_corpus() {
        // Corpus testQuaternion: unit quaternions only.
        let cases: [([f64; 4], [f64; 16]); 5] = [
            (
                [0.0, 0.0, 0.0, 1.0],
                [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [0.0, 0.0, 0.0, -1.0],
                [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [1.0, 0.0, 0.0, 0.0],
                [1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [0.5, 0.5, 0.5, 0.5],
                [0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
            (
                [-0.5, 0.5, -0.5, 0.5],
                [0.0, -1.0, 0.0, 0.0, 0.0, 0.0, -1.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 2.0, 3.0, 1.0],
            ),
        ];
        for (rot, expected) in cases {
            let mut m = mat(range16());
            let components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some(rot),
                Some([1.0, 1.0, 1.0, 0.0]),
            ];
            assert!(m.recompose(&components, Orientation3D::Quaternion).unwrap());
            assert_raw(&m, expected);
        }
    }

    #[test]
    fn recompose_quaternion_validation_corpus() {
        // Corpus: Flash rejects non-unit quaternions with #2004, matrix untouched.
        // (Ruffle does not validate - output.txt is Flash truth.)
        let bad: [[f64; 4]; 7] = [
            [0.0, 0.0, 0.0, 0.0],
            [0.5, 0.0, 0.0, 0.0],
            [2.0, 0.0, 0.0, 0.0],
            [1.0, 1.0, 1.0, 1.0],
            [f64::NAN, 0.0, 0.0, 1.0],
            [0.0, 0.0, 0.0, f64::NAN],
            [f64::INFINITY, 0.0, 0.0, 0.0],
        ];
        for rot in bad {
            let mut m = mat(range16());
            let components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some(rot),
                Some([1.0, 1.0, 1.0, 0.0]),
            ];
            let e = m
                .recompose(&components, Orientation3D::Quaternion)
                .unwrap_err();
            assert_eq!(e, Matrix3DError::ArgumentError, "rot {rot:?}");
            assert_eq!(e.error_id(), 2004);
            assert_eq!(e.message(), "One of the parameters is invalid.");
            assert_eq!(m.raw_data(), range16()); // untouched
        }

        // Epsilon band: 1+5e-7 passes, 1+2e-6 fails.
        let mut m = Matrix3D::new();
        let w_ok = (1.0 + 5e-7f64).sqrt();
        assert!(m
            .recompose(
                &[Some([0.0, 0.0, 0.0, 0.0]), Some([0.0, 0.0, 0.0, w_ok]), Some([1.0, 1.0, 1.0, 0.0])],
                Orientation3D::Quaternion
            )
            .unwrap());
        let w_bad = (1.0 + 2e-6f64).sqrt();
        assert!(m
            .recompose(
                &[Some([0.0, 0.0, 0.0, 0.0]), Some([0.0, 0.0, 0.0, w_bad]), Some([1.0, 1.0, 1.0, 0.0])],
                Orientation3D::Quaternion
            )
            .is_err());

        // Null component wins over invalid quaternion (documented order choice).
        let mut m = mat(range16());
        assert!(!m
            .recompose(
                &[Some([1.0, 2.0, 3.0, 0.0]), None, Some([1.0, 1.0, 1.0, 0.0])],
                Orientation3D::Quaternion
            )
            .unwrap());
    }

    #[test]
    fn recompose_special_values_corpus() {
        // Corpus testSpecialValues.
        // NaN scale and infinite scale both give the same 0*NaN-contaminated pattern.
        for scale in [[f64::NAN, 1.0, 1.0, 0.0], [f64::INFINITY, 1.0, 1.0, 0.0]] {
            let mut m = mat(range16());
            let components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some([0.0, 0.0, 0.0, 0.0]),
                Some(scale),
            ];
            assert!(m.recompose(&components, Orientation3D::EulerAngles).unwrap());
            assert_raw(
                &m,
                [
                    f64::NAN, f64::NAN, f64::NAN, f64::NAN, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
                    0.0, 1.0, 2.0, 3.0, 1.0,
                ],
            );
        }

        // NaN / infinite rotation (euler) -> all NaN.
        for rot in [
            [f64::NAN, 0.0, 0.0, 0.0],
            [f64::INFINITY, 0.0, 0.0, 0.0],
        ] {
            let mut m = mat(range16());
            let components = [
                Some([1.0, 2.0, 3.0, 0.0]),
                Some(rot),
                Some([1.0, 1.0, 1.0, 0.0]),
            ];
            assert!(m.recompose(&components, Orientation3D::EulerAngles).unwrap());
            assert_raw(&m, [f64::NAN; 16]);
        }

        // Special translation: rotation/scale parts stay clean, translation column
        // carries the specials; the 0*Inf contamination hits the first three rows.
        let mut m = mat(range16());
        let components = [
            Some([f64::INFINITY, -f64::INFINITY, f64::NAN, 0.0]),
            Some([0.0, 0.0, 0.0, 0.0]),
            Some([1.0, 1.0, 1.0, 0.0]),
        ];
        assert!(m.recompose(&components, Orientation3D::EulerAngles).unwrap());
        assert_raw(
            &m,
            [
                f64::NAN, f64::NAN, f64::NAN, 0.0, f64::NAN, f64::NAN, f64::NAN, 0.0, f64::NAN,
                f64::NAN, f64::NAN, 0.0, f64::INFINITY, -f64::INFINITY, f64::NAN, 1.0,
            ],
        );
    }

    // ---------------------------------------------------------------- decompose

    #[test]
    fn decompose_corpus_quaternion() {
        // Corpus matrix3d_compose testDecompose: the appendRotation(1,Y) +
        // appendTranslation(100,200,300) + appendScale(0.5,3,2) matrix.
        let m = mat([
            0.49992385506629944, 0.0, -0.03490481153130531, 0.0, 0.0, 3.0, 0.0, 0.0,
            0.008726202882826328, 0.0, 1.9996954202651978, 0.0, 50.0, 600.0, 600.0, 1.0,
        ]);
        let d = m.decompose(Orientation3D::Quaternion);
        assert_eq!(d.translation, [50.0, 600.0, 600.0, 0.0]);
        assert_eq!(d.scale, [0.5011408925056458, 3.0, 1.9954469203948975, 0.0]);
        assert_eq!(d.rotation[0], 0.0);
        assert_eq!(d.rotation[1], 0.034846510738134384); // bit-exact (QR chain)
        assert_eq!(d.rotation[2], 0.0);
    }

    #[test]
    fn decompose_corpus_euler() {
        let m = mat([
            0.49992385506629944, 0.0, -0.03490481153130531, 0.0, 0.0, 3.0, 0.0, 0.0,
            0.008726202882826328, 0.0, 1.9996954202651978, 0.0, 50.0, 600.0, 600.0, 1.0,
        ]);
        let d = m.decompose(Orientation3D::EulerAngles);
        assert_eq!(d.translation, [50.0, 600.0, 600.0, 0.0]);
        assert_eq!(d.scale, [0.5011408925056458, 3.0, 1.9954469203948975, 0.0]);
        // Bit-exact against the corpus (f32 asin of the QR-orthogonalized column).
        assert_eq!(d.rotation, [0.0, 0.06970713287591934, 0.0, 0.0]);
    }

    #[test]
    fn decompose_corpus_axis_angle() {
        let m = mat([
            0.49992385506629944, 0.0, -0.03490481153130531, 0.0, 0.0, 3.0, 0.0, 0.0,
            0.008726202882826328, 0.0, 1.9996954202651978, 0.0, 50.0, 600.0, 600.0, 1.0,
        ]);
        let d = m.decompose(Orientation3D::AxisAngle);
        assert_eq!(d.translation, [50.0, 600.0, 600.0, 0.0]);
        assert_eq!(d.scale, [0.5011408925056458, 3.0, 1.9954469203948975, 0.0]);
        // Corpus shows y = 1.0000101327896118 - an acos ill-conditioning artifact of
        // Flash's chain (the exact-arithmetic value is 1.0; the corpus test's
        // approximation epsilon is 0.01, so both pass there). Documented deviation.
        assert_eq!(d.rotation[0], 0.0);
        assert_eq!(d.rotation[1], 1.0);
        assert_eq!(d.rotation[2], 0.0);
        assert!((d.rotation[3] - 0.0697067454457283).abs() < 1e-9);
    }

    #[test]
    fn decompose_identity_and_pure() {
        // Identity decomposes to zero translation, unit scale, identity rotation.
        let id = Matrix3D::new();
        let d = id.decompose(Orientation3D::Quaternion);
        assert_eq!(d.translation, [0.0, 0.0, 0.0, 0.0]);
        assert_eq!(d.scale, [1.0, 1.0, 1.0, 0.0]);
        assert_eq!(d.rotation, [0.0, 0.0, 0.0, 1.0]);

        let d = id.decompose(Orientation3D::EulerAngles);
        assert_eq!(d.rotation, [0.0, 0.0, 0.0, 0.0]);

        let d = id.decompose(Orientation3D::AxisAngle);
        assert_eq!(d.rotation, [0.0, 0.0, 0.0, 0.0]); // trace 3 -> acos(1) = 0, length 0 -> axis 0

        // Pure translation+scale (append_scale scales the translation too).
        let mut m = Matrix3D::new();
        m.append_translation(10.0, 20.0, 30.0);
        m.append_scale(2.0, 3.0, 4.0).unwrap();
        let d = m.decompose(Orientation3D::Quaternion);
        assert_eq!(d.translation, [20.0, 60.0, 120.0, 0.0]);
        assert_eq!(d.scale, [2.0, 3.0, 4.0, 0.0]);
        assert_eq!(d.rotation, [0.0, 0.0, 0.0, 1.0]);
    }

    #[test]
    fn decompose_quaternion_roundtrip_corpus() {
        // Corpus matrix3d_compose: decompose(quaternion) -> recompose gives the
        // corpus "Recomposed" matrix bit-for-bit (verified chain).
        let m = mat([
            0.49992385506629944, 0.0, -0.03490481153130531, 0.0, 0.0, 3.0, 0.0, 0.0,
            0.008726202882826328, 0.0, 1.9996954202651978, 0.0, 50.0, 600.0, 600.0, 1.0,
        ]);
        let d = m.decompose(Orientation3D::Quaternion);
        let mut m2 = Matrix3D::new();
        assert!(m2
            .recompose(
                &[Some(d.translation), Some(d.rotation), Some(d.scale)],
                Orientation3D::Quaternion
            )
            .unwrap());
        assert_raw(
            &m2,
            [
                0.49992385506629944, 0.0, -0.03490481153130531, 0.0, 0.0, 3.0, 0.0, 0.0,
                0.13898426294326782, 0.0, 1.9906009435653687, 0.0, 50.0, 600.0, 600.0, 1.0,
            ],
        );
    }

    // ---------------------------------------------------------------- interpolate

    #[test]
    fn interpolate_corpus() {
        // Corpus matrix3d_interpolate.
        let t0 = Matrix3D::new();
        let mut t1 = Matrix3D::new();
        t1.append_translation(10.0, 20.0, 30.0);

        let r = Matrix3D::interpolate(&t0, &t1, 0.0).unwrap();
        assert_raw(
            &r,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        );
        let r = Matrix3D::interpolate(&t0, &t1, 0.5).unwrap();
        assert_raw(
            &r,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 5.0, 10.0, 15.0, 1.0],
        );
        let r = Matrix3D::interpolate(&t0, &t1, 1.0).unwrap();
        assert_raw(
            &r,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 10.0, 20.0, 30.0, 1.0],
        );

        // Scale is discarded entirely.
        let mut s0 = Matrix3D::new();
        s0.append_scale(1.0, 1.0, 1.0).unwrap();
        let mut s1 = Matrix3D::new();
        s1.append_scale(3.0, 5.0, 7.0).unwrap();
        let r = Matrix3D::interpolate(&s0, &s1, 0.5).unwrap();
        assert_raw(
            &r,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0],
        );

        // Rotation: identity -> 90 degrees about Z; midpoint is 45 degrees.
        let r0 = Matrix3D::new();
        let mut r1 = Matrix3D::new();
        r1.append_rotation(90.0, [0.0, 0.0, 1.0, 0.0], None);
        let r = Matrix3D::interpolate(&r0, &r1, 0.5).unwrap();
        let d = r.raw_data();
        assert_close6(d[0], 0.707107);
        assert_close6(d[1], 0.707107);
        assert_close6(d[4], -0.707107);
        assert_close6(d[5], 0.707107);
        assert_close6(d[10], 1.0);
        let r = Matrix3D::interpolate(&r0, &r1, 1.0).unwrap();
        let d = r.raw_data();
        assert_close6(d[0], 0.0);
        assert_close6(d[1], 1.0);
        assert_close6(d[4], -1.0);
        assert_close6(d[5], 0.0);
        assert_close6(d[10], 1.0);

        // Rotation combined with scale: the quaternion is read from the raw (scaled)
        // matrix, so the midpoint is NOT the naive 45 degrees (corpus quirk).
        let mut rs0 = Matrix3D::new();
        rs0.append_scale(2.0, 2.0, 2.0).unwrap();
        let mut rs1 = Matrix3D::new();
        rs1.append_scale(4.0, 4.0, 4.0).unwrap();
        rs1.append_rotation(90.0, [0.0, 0.0, 1.0, 0.0], None);
        let r = Matrix3D::interpolate(&rs0, &rs1, 0.5).unwrap();
        let d = r.raw_data();
        assert_close6(d[0], 0.529999);
        assert_close6(d[1], 0.847998);
        assert_close6(d[4], -0.847998);
        assert_close6(d[5], 0.529999);
        assert_close6(d[10], 1.0);

        // interpolate(A, A, t) == A when A has no scale.
        let r = Matrix3D::interpolate(&t1, &t1, 0.5).unwrap();
        assert_raw(&r, t1.raw_data());

        // interpolateTo mutates the receiver in place.
        let mut m = Matrix3D::new();
        let target = {
            let mut x = Matrix3D::new();
            x.append_translation(8.0, 8.0, 8.0);
            x
        };
        m.interpolate_to(&target, 0.25).unwrap();
        assert_raw(
            &m,
            [1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 2.0, 2.0, 2.0, 1.0],
        );
    }

    #[test]
    fn interpolate_nan_percent() {
        // Documented behavior: a NaN percent produces a NaN quaternion that fails
        // recompose's validation -> #2004 (corpus does not exercise this).
        let a = Matrix3D::new();
        let b = Matrix3D::new();
        let e = Matrix3D::interpolate(&a, &b, f64::NAN).unwrap_err();
        assert_eq!(e, Matrix3DError::ArgumentError);
    }

    // ---------------------------------------------------------------- misc

    #[test]
    fn orientation_names() {
        assert_eq!(
            Orientation3D::from_name("eulerAngles"),
            Some(Orientation3D::EulerAngles)
        );
        assert_eq!(Orientation3D::from_name("axisAngle"), Some(Orientation3D::AxisAngle));
        assert_eq!(
            Orientation3D::from_name("quaternion"),
            Some(Orientation3D::Quaternion)
        );
        // Case-sensitive (corpus: "EulerAngles" raises #2187); coerced non-strings
        // ("5", "true") and "" also raise #2187 at the host level.
        assert_eq!(Orientation3D::from_name("EulerAngles"), None);
        assert_eq!(Orientation3D::from_name("AXISANGLE"), None);
        assert_eq!(Orientation3D::from_name("quaternions"), None);
        assert_eq!(Orientation3D::from_name(""), None);
        assert_eq!(Orientation3D::from_name("5"), None);
        assert_eq!(Orientation3D::from_name("true"), None);

        assert_eq!(Orientation3D::EulerAngles.as_name(), "eulerAngles");
        assert_eq!(Orientation3D::AxisAngle.as_name(), "axisAngle");
        assert_eq!(Orientation3D::Quaternion.as_name(), "quaternion");
    }

    #[test]
    fn error_identity_and_messages() {
        // Corpus-exact strings (matrix3d_append_rotation, matrix3d_copy_column,
        // matrix3d_recompose_edge_cases, matrix3d_transform_vector,
        // matrix3d_append_prepend_scale).
        let e = Matrix3DError::NullParameter("lhs");
        assert_eq!(e.error_id(), 2007);
        assert_eq!(e.error_class(), "TypeError");
        assert_eq!(e.message(), "Parameter lhs must be non-null.");
        assert_eq!(e.to_string(), "TypeError #2007: Parameter lhs must be non-null.");

        let e = Matrix3DError::ArgumentError;
        assert_eq!(e.error_id(), 2004);
        assert_eq!(e.error_class(), "ArgumentError");
        assert_eq!(e.message(), "One of the parameters is invalid.");

        let e = Matrix3DError::ZeroScale;
        assert_eq!(e.error_id(), 2183);
        assert_eq!(e.error_class(), "ArgumentError");
        assert_eq!(e.message(), "Scale values must not be zero.");

        let e = Matrix3DError::InvalidOrientationStyle("EulerAngles".to_string());
        assert_eq!(e.error_id(), 2187);
        assert_eq!(e.error_class(), "Error");
        assert_eq!(
            e.message(),
            "Invalid orientation style EulerAngles.  Value must be one of 'Orientation3D.EULER_ANGLES', 'Orientation3D.AXIS_ANGLE', or 'Orientation3D.QUATERNION'."
        );
        // Note the double space after the period - corpus-exact.

        let e = Matrix3DError::FixedVectorResize;
        assert_eq!(e.error_id(), 1126);
        assert_eq!(e.error_class(), "RangeError");
        assert_eq!(e.message(), "Cannot change the length of a fixed Vector.");
    }
}