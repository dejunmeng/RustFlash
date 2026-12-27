//! Flash / Ruffle-exact `Number` formatting and `Number.prototype`
//! methods, ported verbatim from Ruffle:
//! `core/src/avm2/value.rs` (`f64_to_string_finite_nonzero`) and
//! `core/src/avm2/globals/number.rs` (`_convert`, `to_fixed`,
//! `to_exponential`, `to_precision`, `print_with_radix`,
//! `to_string`), including the AS3 wrapper behaviour in
//! `core/src/avm2/globals/Number.as`.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_number_format_exact.rs`.
//!
//! Digit arguments are `Option<f64>` and go through a `ToInt32`
//! coercion, exactly like the AS3 wrappers' `int(digits)` call:
//! `None` (omitted / `undefined`) means 0 for `toFixed` and
//! `toExponential`, while for `toPrecision` it selects the
//! `toString()` fallback (the wrapper checks `digits == undefined`,
//! which `null` also satisfies). Range validation happens before
//! the non-finite check, so `NaN.toFixed(21)` is a #1002 error
//! rather than `"NaN"`. The Flash quirks are reproduced: `0.0`
//! renders as `"1e-15"` / `"0.000...e-16"` in `toExponential`, an
//! exponent of 0 is dropped there, `toPrecision` scales with
//! `floor()` (negatives round away from zero), radix conversion
//! drops the fractional part and uses lowercase digits, and
//! `number_to_string` truncates the mantissa to 16 characters for
//! positive exponents (with the two `1e+308` bit-pattern specials).

use std::fmt;

/// Errors raised by the formatting methods, mirroring the
/// `RangeError`s Flash throws (#1002 / #1003).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum NumberFormatError {
    /// Digits outside the expected range (0..=20 for `toFixed` /
    /// `toExponential`, 1..=21 for `toPrecision`).
    Range,
    /// Radix outside 2..=36.
    Radix(i32),
}

impl fmt::Display for NumberFormatError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            NumberFormatError::Range => write!(
                f,
                "RangeError: Error #1002: Number.toPrecision has a range of 1 to 21. \
                 Number.toFixed and Number.toExponential have a range of 0 to 20. \
                 Specified value is not within expected range."
            ),
            NumberFormatError::Radix(radix) => write!(
                f,
                "RangeError: Error #1003: The radix argument must be between 2 and 36; got {}.",
                radix
            ),
        }
    }
}

impl std::error::Error for NumberFormatError {}

/// ECMA-262 `ToInt32`: non-finite becomes 0, otherwise truncate
/// toward zero and reduce modulo 2^32, reinterpreted as `i32`.
fn to_int32(value: f64) -> i32 {
    if !value.is_finite() {
        return 0;
    }
    ((value.trunc() as i64).rem_euclid(1 << 32) as u32) as i32
}

/// Coerce a digit argument the way the AS3 wrappers do
/// (`int(digits)`), with `None` mapping to 0.
fn coerce_digits(digits: Option<f64>) -> i32 {
    digits.map_or(0, to_int32)
}

/// Format a number the way AVM2 coerces it to a string (and the way
/// `trace()` prints a `Number`): `NaN` / `Infinity` / `-Infinity`,
/// `0` and `-0` as `"0"`, plain decimal for `1e-6 <= |n| < 1e21`,
/// otherwise scientific notation with an explicit exponent sign,
/// a 16-character mantissa truncation for positive exponents, and
/// the two `1e+308` bit-pattern specials.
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

    if n >= 0.000001 && n < 1e+21 {
        return format!("{sign}{n}");
    }

    let sci = format!("{n:e}");
    let (mantissa, exp) = sci.split_once('e').expect("scientific notation has an exponent");
    let mut mantissa = mantissa.to_string();
    let exp: i32 = exp.parse().expect("exponent parses as i32");

    if exp > 0 {
        if [0x7fe0_0000_0000_0000u64, 0x7fd0_0000_0000_0000u64].contains(&n.to_bits()) {
            // These two values look like a weird bug in Flash.
            return format!("{sign}1e+308");
        }
        // Flash shows large numbers with smaller precision for some reason.
        mantissa.truncate(16);
    }

    format!(
        "{sign}{mantissa}e{}{}",
        if exp < 0 { "-" } else { "+" },
        exp.abs()
    )
}

/// `Number.prototype.toExponential(digits)`: exponential notation
/// with `digits` digits after the decimal point. `None` digits mean
/// 0. Reproduces Ruffle's helper, including its zero quirks and the
/// dropped exponent-0.
pub fn to_exponential(number: f64, digits: Option<f64>) -> Result<String, NumberFormatError> {
    let digits = coerce_digits(digits);
    if !(0..=20).contains(&digits) {
        return Err(NumberFormatError::Range);
    }
    if !number.is_finite() {
        return Ok(number_to_string(number));
    }
    Ok(match (number, digits as usize) {
        (0.0, 0) => "1e-15".to_owned(),
        (0.0, d) => format!("0.{}e-16", "0".repeat(d)),
        _ => format!("{number:.digits$e}", digits = digits as usize)
            .replace('e', "e+")
            .replace("e+-", "e-")
            .replace("e+0", ""),
    })
}

/// `Number.prototype.toFixed(digits)`: fixed-point notation with
/// `digits` digits after the decimal point. `None` digits mean 0.
/// The `+ 0.0` normalises `-0.0` to `0.0`.
pub fn to_fixed(number: f64, digits: Option<f64>) -> Result<String, NumberFormatError> {
    let digits = coerce_digits(digits);
    if !(0..=20).contains(&digits) {
        return Err(NumberFormatError::Range);
    }
    if !number.is_finite() {
        return Ok(number_to_string(number));
    }
    Ok(format!("{:.prec$}", number + 0.0, prec = digits as usize))
}

/// `Number.prototype.toPrecision(digits)`: significant-digit
/// notation, switching to exponential form when `digits` does not
/// exceed the decimal exponent of the value. `None` digits (and,
/// in the AS3 wrapper, `null`) fall back to `number_to_string`.
pub fn to_precision(number: f64, precision: Option<f64>) -> Result<String, NumberFormatError> {
    let Some(precision) = precision else {
        return Ok(number_to_string(number));
    };
    let digits = to_int32(precision);
    if !(0..=20).contains(&(digits - 1)) {
        return Err(NumberFormatError::Range);
    }
    if !number.is_finite() {
        return Ok(number_to_string(number));
    }
    let wanted_digits = digits as usize;
    let mut available_digits = number.abs().log10().floor();
    if available_digits.is_nan() || available_digits.is_infinite() {
        available_digits = 1.0;
    }

    let scale = 10.0_f64.powf(wanted_digits as f64 - available_digits - 1.0);
    let precision_value = (number * scale).floor() / scale;

    Ok(if (wanted_digits as f64) <= available_digits {
        format!(
            "{}e{}{}",
            precision_value / 10.0_f64.powf(available_digits),
            if available_digits < 0.0 { "-" } else { "+" },
            available_digits.abs()
        )
    } else {
        format!("{precision_value}")
    })
}

/// `Number.prototype.toString(radix)`: radix 10 (or `None`) uses
/// [`number_to_string`]; other radices convert the integer part
/// only (the fractional part is dropped), with lowercase digits.
/// Radices outside 2..=36 are a #1003 error.
pub fn to_string_radix(number: f64, radix: Option<f64>) -> Result<String, NumberFormatError> {
    let radix = radix.map_or(10, to_int32);
    if !(2..=36).contains(&radix) {
        return Err(NumberFormatError::Radix(radix));
    }
    if radix == 10 {
        return Ok(number_to_string(number));
    }
    if number.is_nan() {
        return Ok("NaN".to_owned());
    }
    if number.is_infinite() {
        return Ok(if number < 0.0 {
            "-Infinity".to_owned()
        } else {
            "Infinity".to_owned()
        });
    }

    let sign = number.signum();
    let mut number = number.abs();
    let mut digits = Vec::new();
    loop {
        let digit = number % radix as f64;
        number /= radix as f64;

        const DIGIT_CHARS: [char; 36] = [
            '0', '1', '2', '3', '4', '5', '6', '7', '8', '9', 'a', 'b', 'c', 'd', 'e', 'f', 'g',
            'h', 'i', 'j', 'k', 'l', 'm', 'n', 'o', 'p', 'q', 'r', 's', 't', 'u', 'v', 'w', 'x',
            'y', 'z',
        ];
        digits.push(DIGIT_CHARS[digit as usize]);

        if number < 1.0 {
            break;
        }
    }

    if sign < 0.0 {
        digits.push('-');
    }
    Ok(digits.into_iter().rev().collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_to_string_basic() {
        assert_eq!(number_to_string(f64::NAN), "NaN");
        assert_eq!(number_to_string(f64::INFINITY), "Infinity");
        assert_eq!(number_to_string(f64::NEG_INFINITY), "-Infinity");
        assert_eq!(number_to_string(0.0), "0");
        assert_eq!(number_to_string(-0.0), "0");
        assert_eq!(number_to_string(0.1), "0.1");
        assert_eq!(number_to_string(1.0 / 3.0), "0.3333333333333333");
        assert_eq!(number_to_string(3.14159265358979), "3.14159265358979");
        assert_eq!(number_to_string(123456789.0), "123456789");
        assert_eq!(number_to_string(1e10), "10000000000");
        assert_eq!(number_to_string(0.0001), "0.0001");
        assert_eq!(number_to_string(f64::from_bits(0x3cb0000000000000)), "2.220446049250313e-16");
    }

    #[test]
    fn number_to_string_thresholds_and_truncation() {
        assert_eq!(number_to_string(1e-6), "0.000001");
        assert_eq!(number_to_string(f64::from_bits(0x3eb0c6f7a0b5ed8c)), "9.999999999999997e-7");
        assert_eq!(number_to_string(f64::from_bits(0x444b1ae4d6e2ef4f)), "999999999999999900000");
        assert_eq!(number_to_string(1e21), "1e+21");
        assert_eq!(number_to_string(f64::from_bits(0x444b1ae4d6e2ef51)), "1.00000000000000e+21");
        assert_eq!(number_to_string(f64::from_bits(0x444b1ae4d6e2ef9c)), "1.00000000000001e+21");
        assert_eq!(number_to_string(1.2345678901234567e300), "1.23456789012345e+300");
        // The two 1e+308 bit-pattern specials.
        assert_eq!(number_to_string(f64::from_bits(0x7fe0000000000000)), "1e+308");
        assert_eq!(number_to_string(f64::from_bits(0x7fd0000000000000)), "1e+308");
        assert_eq!(
            number_to_string(f64::from_bits(0x7fd0000000000001)),
            "4.49423283715579e+307"
        );
    }

    #[test]
    fn to_fixed_corpus_values() {
        assert_eq!(to_fixed(1.2315e-8, None).unwrap(), "0");
        assert_eq!(to_fixed(1.2315e-8, Some(8.0)).unwrap(), "0.00000001");
        assert_eq!(to_fixed(1.2315e-8, Some(9.0)).unwrap(), "0.000000012");
        assert_eq!(to_fixed(1.2315e-8, Some(20.0)).unwrap(), "0.00000001231500000000");
        // Rust-format exact expansion (corpus compares with 0.1%
        // relative tolerance; Flash rounds large values to fewer
        // significant digits, e.g. "1231500000000000000000").
        assert_eq!(to_fixed(1.2315e21, Some(0.0)).unwrap(), "1231500000000000131072");
        assert_eq!(to_fixed(1.2315e21, Some(1.0)).unwrap(), "1231500000000000131072.0");
        assert_eq!(to_fixed(1.2315e21, Some(4.0)).unwrap(), "1231500000000000131072.0000");
        assert_eq!(to_fixed(1.2315e21, Some(20.0)).unwrap(), "1231500000000000131072.00000000000000000000");
        assert_eq!(to_fixed(123.456, Some(2.0)).unwrap(), "123.46");
        assert_eq!(to_fixed(-123.456, Some(2.0)).unwrap(), "-123.46");
        assert_eq!(to_fixed(-0.0, Some(2.0)).unwrap(), "0.00");
        assert_eq!(to_fixed(9.99, Some(1.0)).unwrap(), "10.0");
        assert_eq!(to_fixed(1.0, Some(20.0)).unwrap(), "1.00000000000000000000");
    }

    #[test]
    fn to_fixed_non_finite_and_range() {
        assert_eq!(to_fixed(f64::NAN, Some(2.0)).unwrap(), "NaN");
        assert_eq!(to_fixed(f64::INFINITY, Some(2.0)).unwrap(), "Infinity");
        assert_eq!(to_fixed(f64::NEG_INFINITY, Some(2.0)).unwrap(), "-Infinity");
        // Range check precedes the non-finite check.
        assert_eq!(to_fixed(f64::NAN, Some(21.0)), Err(NumberFormatError::Range));
        assert_eq!(to_fixed(1.0, Some(21.0)), Err(NumberFormatError::Range));
        assert_eq!(to_fixed(1.0, Some(-1.0)), Err(NumberFormatError::Range));
        // Fractional digits truncate like int(digits); NaN coerces to 0.
        assert_eq!(to_fixed(1.5, Some(1.9)).unwrap(), "1.5");
        assert_eq!(to_fixed(1.5, Some(f64::NAN)).unwrap(), "2");
    }

    #[test]
    fn to_exponential_corpus_values() {
        assert_eq!(to_exponential(1.2315e-8, None).unwrap(), "1e-8");
        assert_eq!(to_exponential(1.2315e-8, Some(2.0)).unwrap(), "1.23e-8");
        assert_eq!(to_exponential(1.2315e21, Some(0.0)).unwrap(), "1e+21");
        assert_eq!(to_exponential(1.2315e21, Some(20.0)).unwrap(), "1.23150000000000013107e+21");
        assert_eq!(to_exponential(123.456, Some(2.0)).unwrap(), "1.23e+2");
        assert_eq!(to_exponential(0.00123, Some(2.0)).unwrap(), "1.23e-3");
        assert_eq!(to_exponential(-0.00123, Some(2.0)).unwrap(), "-1.23e-3");
        // Exponent 0 is dropped.
        assert_eq!(to_exponential(1.0, Some(2.0)).unwrap(), "1.00");
        assert_eq!(to_exponential(9.0, Some(0.0)).unwrap(), "9");
    }

    #[test]
    fn to_exponential_zero_and_non_finite() {
        assert_eq!(to_exponential(0.0, Some(0.0)).unwrap(), "1e-15");
        assert_eq!(to_exponential(-0.0, Some(0.0)).unwrap(), "1e-15");
        assert_eq!(to_exponential(0.0, Some(1.0)).unwrap(), "0.0e-16");
        assert_eq!(to_exponential(0.0, Some(2.0)).unwrap(), "0.00e-16");
        assert_eq!(to_exponential(0.0, Some(20.0)).unwrap(), "0.00000000000000000000e-16");
        assert_eq!(to_exponential(f64::NAN, Some(2.0)).unwrap(), "NaN");
        assert_eq!(to_exponential(f64::INFINITY, Some(2.0)).unwrap(), "Infinity");
        assert_eq!(to_exponential(f64::NEG_INFINITY, Some(2.0)).unwrap(), "-Infinity");
        assert_eq!(to_exponential(f64::NAN, Some(21.0)), Err(NumberFormatError::Range));
    }

    #[test]
    fn to_precision_corpus_values() {
        // Ruffle's floor-scaling formula verbatim (corpus compares
        // with 0.1% relative tolerance).
        assert_eq!(to_precision(1.2315e21, Some(1.0)).unwrap(), "1.0000000000000002e+21");
        assert_eq!(to_precision(1.2315e21, Some(4.0)).unwrap(), "1.231e+21");
        assert_eq!(to_precision(1.2315e21, Some(5.0)).unwrap(), "1.2314999999999998e+21");
        assert_eq!(to_precision(1.2315e21, Some(20.0)).unwrap(), "1.2315e+21");
        assert_eq!(to_precision(1.2315e21, Some(21.0)).unwrap(), "1.2315e+21");
        assert_eq!(to_precision(1.2315e2, Some(21.0)).unwrap(), "123.15");
        assert_eq!(to_precision(100.0, Some(3.0)).unwrap(), "100");
        assert_eq!(to_precision(100.0, Some(2.0)).unwrap(), "1e+2");
        assert_eq!(to_precision(123.456, Some(2.0)).unwrap(), "1.2e+2");
        // floor() scaling: negatives round away from zero.
        assert_eq!(to_precision(-123.456, Some(2.0)).unwrap(), "-1.3e+2");
        // The Ruffle helper treats 0 as exponent 1.0.
        assert_eq!(to_precision(0.0, Some(1.0)).unwrap(), "0e+1");
        assert_eq!(to_precision(0.0, Some(2.0)).unwrap(), "0");
        assert_eq!(to_precision(0.0, Some(5.0)).unwrap(), "0");
    }

    #[test]
    fn to_precision_none_and_range() {
        // undefined (and null, via ==) fall back to toString().
        assert_eq!(to_precision(123.0, None).unwrap(), "123");
        assert_eq!(to_precision(f64::NAN, None).unwrap(), "NaN");
        assert_eq!(to_precision(f64::NAN, Some(0.0)), Err(NumberFormatError::Range));
        assert_eq!(to_precision(123.0, Some(0.0)), Err(NumberFormatError::Range));
        assert_eq!(to_precision(123.0, Some(22.0)), Err(NumberFormatError::Range));
        assert_eq!(to_precision(123.0, Some(21.0)).unwrap(), "123");
        assert_eq!(to_precision(f64::INFINITY, Some(3.0)).unwrap(), "Infinity");
    }

    #[test]
    fn to_string_radix_corpus_values() {
        assert_eq!(to_string_radix(1.2315e-8, None).unwrap(), "1.2315e-8");
        assert_eq!(to_string_radix(1.2315e-8, Some(10.0)).unwrap(), "1.2315e-8");
        // Fractional values truncate toward zero in other radices.
        assert_eq!(to_string_radix(1.2315e-8, Some(2.0)).unwrap(), "0");
        assert_eq!(to_string_radix(1.2315e-8, Some(36.0)).unwrap(), "0");
        assert_eq!(
            to_string_radix(1.2315e19, Some(2.0)).unwrap(),
            "1010101011100111101010110100000010011000111011111000000000000000"
        );
        assert_eq!(to_string_radix(255.0, Some(16.0)).unwrap(), "ff");
        assert_eq!(to_string_radix(35.0, Some(36.0)).unwrap(), "z");
        assert_eq!(to_string_radix(123.456, Some(16.0)).unwrap(), "7b");
        assert_eq!(to_string_radix(-255.0, Some(16.0)).unwrap(), "-ff");
        assert_eq!(to_string_radix(-0.0, Some(16.0)).unwrap(), "-0");
    }

    #[test]
    fn to_string_radix_non_finite_and_range() {
        assert_eq!(to_string_radix(f64::NAN, Some(16.0)).unwrap(), "NaN");
        assert_eq!(to_string_radix(f64::INFINITY, Some(16.0)).unwrap(), "Infinity");
        assert_eq!(to_string_radix(f64::NEG_INFINITY, Some(16.0)).unwrap(), "-Infinity");
        assert_eq!(to_string_radix(1.0, Some(1.0)), Err(NumberFormatError::Radix(1)));
        assert_eq!(to_string_radix(1.0, Some(37.0)), Err(NumberFormatError::Radix(37)));
        assert_eq!(to_string_radix(1.0, Some(0.0)), Err(NumberFormatError::Radix(0)));
        assert_eq!(
            NumberFormatError::Radix(37).to_string(),
            "RangeError: Error #1003: The radix argument must be between 2 and 36; got 37."
        );
        // Fractional radices truncate like int(radix).
        assert_eq!(to_string_radix(255.0, Some(16.9)).unwrap(), "ff");
    }
}
