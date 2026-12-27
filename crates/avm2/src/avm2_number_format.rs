//! ECMAScript-style `Number` formatting for AVM2 trace output and the
//! `Number.prototype` formatting methods (`toFixed`, `toExponential`,
//! `toPrecision`).
//!
//! This is a self-contained port of the behaviour in Ruffle:
//! `core/src/avm2/value.rs` (`f64_to_string` /
//! `f64_to_string_finite_nonzero`) for [`number_to_string`], and
//! `core/src/avm2/globals/number.rs` (`to_fixed` / `to_exponential` /
//! `to_precision`, dispatched through `Number._convert`) for the other
//! three. Where Flash/Ruffle deviate from strict ECMA-262 (for example
//! `0.0.toExponential(0)` rendering as `"1e-15"`, exponent `0` being
//! dropped by `toExponential`, and `0.0.toPrecision(1)` rendering as
//! `"0e+1"`), the Ruffle/Flash behaviour is reproduced so that trace
//! output matches the reference player.
//!
//! Range validation is left to the caller, mirroring Ruffle's
//! `Number._convert`: `digits` must be `0..=20` for `to_fixed` and
//! `to_exponential`, and `1..=21` for `to_precision`. Non-finite values
//! are handled before any digit work, exactly as `_convert` does, by
//! deferring to [`number_to_string`].

/// Format a number the way AVM2 coerces it to a string (and the way
/// `trace()` prints a `Number`).
///
/// * `NaN` -> `"NaN"`, `+inf` -> `"Infinity"`, `-inf` -> `"-Infinity"`.
/// * `0.0` and `-0.0` -> `"0"`.
/// * Finite non-zero values with `1e-6 <= |n| < 1e21` use plain decimal
///   notation (Rust's shortest round-trip `Display`).
/// * Everything else uses scientific notation with an explicit sign on
///   the exponent; for positive exponents the mantissa is truncated to
///   16 characters, matching Flash's reduced precision there.
pub fn number_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_owned();
    }
    if n.is_infinite() {
        return if n.is_sign_positive() {
            "Infinity".to_owned()
        } else {
            "-Infinity".to_owned()
        };
    }
    if n == 0.0 {
        return "0".to_owned();
    }

    let (sign, n) = if n.is_sign_negative() {
        ("-", -n)
    } else {
        ("", n)
    };

    if (1e-6..1e21).contains(&n) {
        return format!("{sign}{n}");
    }

    let sci = format!("{n:e}");
    let (mantissa, exp) = sci.split_once('e').expect("scientific notation has an exponent");
    let mut mantissa = mantissa.to_string();
    let exp: i32 = exp.parse().expect("exponent parses as i32");

    if exp > 0 {
        if [0x7fe0_0000_0000_0000u64, 0x7fd0_0000_0000_0000u64].contains(&n.to_bits()) {
            // Flash renders these two values as a bare "1e+308".
            return format!("{sign}1e+308");
        }
        // Flash shows large numbers with smaller precision for some reason.
        mantissa.truncate(16);
    }

    format!("{sign}{mantissa}e{}{}", if exp < 0 { "-" } else { "+" }, exp.abs())
}

/// `Number.prototype.toExponential(digits)`: exponential notation with
/// `digits` digits after the decimal point.
///
/// Reproduces Ruffle's helper, including its Flash quirks: a zero value
/// renders as `"1e-15"` for `digits == 0` and `"0.000...e-16"` for
/// larger `digits`, and an exponent of `0` is dropped entirely
/// (`1.0.toExponential(2)` -> `"1.00"`).
pub fn to_exponential(number: f64, digits: usize) -> String {
    if !number.is_finite() {
        return number_to_string(number);
    }
    match (number, digits) {
        (0.0, 0) => "1e-15".to_owned(),
        (0.0, _) => format!("0.{}e-16", "0".repeat(digits)),
        _ => format!("{number:.digits$e}")
            .replace('e', "e+")
            .replace("e+-", "e-")
            .replace("e+0", ""),
    }
}

/// `Number.prototype.toFixed(digits)`: fixed-point notation with
/// `digits` digits after the decimal point.
///
/// The `+ 0.0` normalises `-0.0` to `0.0`, so `to_fixed(-0.0, 2)` is
/// `"0.00"` rather than `"-0.00"`.
pub fn to_fixed(number: f64, digits: usize) -> String {
    if !number.is_finite() {
        return number_to_string(number);
    }
    format!("{:.prec$}", number + 0.0, prec = digits)
}

/// `Number.prototype.toPrecision(digits)`: significant-digit notation,
/// switching to exponential form when `digits` does not exceed the
/// decimal exponent of the value.
///
/// This follows Ruffle's helper (including its handling of `0.0`, which
/// it treats as exponent `1.0`).
pub fn to_precision(number: f64, wanted_digits: usize) -> String {
    if !number.is_finite() {
        return number_to_string(number);
    }
    let mut available_digits = number.abs().log10().floor();
    if available_digits.is_nan() || available_digits.is_infinite() {
        available_digits = 1.0;
    }

    let scale = 10.0_f64.powf(wanted_digits as f64 - available_digits - 1.0);
    let precision = (number * scale).floor() / scale;

    if (wanted_digits as f64) <= available_digits {
        format!(
            "{}e{}{}",
            precision / 10.0_f64.powf(available_digits),
            if available_digits < 0.0 { "-" } else { "+" },
            available_digits.abs()
        )
    } else {
        format!("{precision}")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_to_string_special_values() {
        assert_eq!(number_to_string(f64::NAN), "NaN");
        assert_eq!(number_to_string(f64::INFINITY), "Infinity");
        assert_eq!(number_to_string(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(number_to_string(0.0), "0");
        assert_eq!(number_to_string(-0.0), "0");
    }

    #[test]
    fn number_to_string_plain_and_integers() {
        assert_eq!(number_to_string(1.0), "1");
        assert_eq!(number_to_string(42.0), "42");
        assert_eq!(number_to_string(1.4), "1.4");
        assert_eq!(number_to_string(-990.123), "-990.123");
        assert_eq!(number_to_string(3.141592653589793), "3.141592653589793");
    }

    #[test]
    fn number_to_string_scientific_thresholds() {
        // Lower threshold: 1e-6 stays plain, 1e-7 goes scientific.
        assert_eq!(number_to_string(1e-6), "0.000001");
        assert_eq!(number_to_string(-1e-6), "-0.000001");
        assert_eq!(number_to_string(1e-7), "1e-7");
        assert_eq!(number_to_string(1.5e-7), "1.5e-7");
        assert_eq!(number_to_string(0.00001), "0.00001");
        // Upper threshold: just below 1e21 stays plain, 1e21 goes scientific.
        assert_eq!(number_to_string(1e20), "100000000000000000000");
        assert_eq!(number_to_string(1e21), "1e+21");
        assert_eq!(number_to_string(-1e21), "-1e+21");
        assert_eq!(number_to_string(1.5e21), "1.5e+21");
        assert_eq!(number_to_string(1.23e25), "1.23e+25");
    }

    #[test]
    fn number_to_string_large_mantissa_truncation() {
        // Positive exponents truncate the mantissa to 16 characters.
        assert_eq!(number_to_string(1.2345678901234567e300), "1.23456789012345e+300");
        assert_eq!(number_to_string(9.999999999999999e20), "999999999999999900000");
    }

    #[test]
    fn to_fixed_rounding_and_padding() {
        assert_eq!(to_fixed(123.456, 2), "123.46");
        assert_eq!(to_fixed(123.456, 0), "123");
        assert_eq!(to_fixed(-123.456, 2), "-123.46");
        assert_eq!(to_fixed(3.14159, 2), "3.14");
        assert_eq!(to_fixed(3.14159, 4), "3.1416");
        assert_eq!(to_fixed(1.999, 0), "2");
        assert_eq!(to_fixed(9.99, 1), "10.0");
        assert_eq!(to_fixed(0.0, 3), "0.000");
        assert_eq!(to_fixed(-0.0, 2), "0.00");
        assert_eq!(to_fixed(1.0, 20), "1.00000000000000000000");
    }

    #[test]
    fn to_fixed_non_finite() {
        assert_eq!(to_fixed(f64::NAN, 2), "NaN");
        assert_eq!(to_fixed(f64::INFINITY, 2), "Infinity");
        assert_eq!(to_fixed(f64::NEG_INFINITY, 2), "-Infinity");
    }

    #[test]
    fn to_exponential_basic() {
        assert_eq!(to_exponential(123.456, 2), "1.23e+2");
        assert_eq!(to_exponential(123.456, 0), "1e+2");
        assert_eq!(to_exponential(123.456, 5), "1.23456e+2");
        assert_eq!(to_exponential(0.00123, 2), "1.23e-3");
        assert_eq!(to_exponential(-0.00123, 2), "-1.23e-3");
        assert_eq!(to_exponential(1e21, 2), "1.00e+21");
        // Exponent 0 is dropped, as in Ruffle/Flash.
        assert_eq!(to_exponential(1.0, 2), "1.00");
        assert_eq!(to_exponential(9.0, 0), "9");
    }

    #[test]
    fn to_exponential_zero_quirk() {
        assert_eq!(to_exponential(0.0, 0), "1e-15");
        assert_eq!(to_exponential(-0.0, 0), "1e-15");
        assert_eq!(to_exponential(0.0, 1), "0.0e-16");
        assert_eq!(to_exponential(0.0, 2), "0.00e-16");
    }

    #[test]
    fn to_exponential_non_finite() {
        assert_eq!(to_exponential(f64::NAN, 2), "NaN");
        assert_eq!(to_exponential(f64::INFINITY, 2), "Infinity");
        assert_eq!(to_exponential(f64::NEG_INFINITY, 2), "-Infinity");
    }

    #[test]
    fn to_precision_plain_and_exponential() {
        assert_eq!(to_precision(100.0, 3), "100");
        assert_eq!(to_precision(100.0, 2), "1e+2");
        assert_eq!(to_precision(100.0, 1), "1e+2");
        assert_eq!(to_precision(123.456, 2), "1.2e+2");
        assert_eq!(to_precision(0.00123456, 1), "0.001");
        // Ruffle scales with floor(), so negatives round away from zero.
        assert_eq!(to_precision(-123.456, 2), "-1.3e+2");
    }

    #[test]
    fn to_precision_zero_and_non_finite() {
        assert_eq!(to_precision(0.0, 1), "0e+1");
        assert_eq!(to_precision(0.0, 2), "0");
        assert_eq!(to_precision(0.0, 5), "0");
        assert_eq!(to_precision(f64::NAN, 3), "NaN");
        assert_eq!(to_precision(f64::INFINITY, 3), "Infinity");
        assert_eq!(to_precision(f64::NEG_INFINITY, 3), "-Infinity");
    }
}
