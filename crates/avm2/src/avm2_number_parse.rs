//! Flash/Ruffle string-to-number conversion for the RustFlash AVM2 runtime.
//!
//! Neutral, self-contained port of the three conversion algorithms the AVM2
//! layer needs, replicated from Ruffle (`core/src/avm2/value.rs`:
//! `string_to_f64` / `string_to_int`, `globals/toplevel.rs`: `parse_int` /
//! `parse_float`) and verified against the Flash player corpus tests
//! (`parse_int`, `parse_float`):
//!
//! * [`string_to_number`] — `Number(string)` / ToNumber(string) coercion:
//!   the strict decimal parse, falling back to the strict integer parse
//!   (this fallback is what makes hex `"0x10"` → 16 work, exactly like
//!   Ruffle chains `string_to_f64(s, _, true).unwrap_or_else(||
//!   string_to_int(s, 0, true))`).
//! * [`parse_float`] — `parseFloat(string)`: longest valid prefix, NaN when
//!   nothing parses.
//! * [`parse_int`] — `parseInt(string, radix)`: radix inference (`0x`/`0X`
//!   prefix when the radix is omitted, `undefined` or `0`), explicit radix
//!   2..=36, NaN on invalid radix or no digits.
//!
//! # Responsibilities of the AVM2 layer (not here)
//!
//! * Argument coercion: `args.get_string(0)` for the input string, and
//!   Value→i32 for the radix (`true`→1, `false`/`NaN`→0, `3.8`→3,
//!   `{}`→0). Per the `parse_int` corpus, Flash coerces an `undefined`
//!   *argument* to the string `"null"` (`parseInt(undefined, 32)` → 785077
//!   = `"null"` in base 32) — this module only ever sees the resulting
//!   `&str`.
//! * `Number.prototype` boxing / prototype-method dispatch.
//! * The SWF-version switch: Ruffle's `string_to_f64` takes a `swf_version`
//!   for a pre-AVM+11 bug-compat path (multiple decimal points re-counted
//!   from the whole string). This module always implements the modern
//!   (swf ≥ 11) behavior, which is what the corpus pins.
//!
//! # Flash/avmplus quirks replicated (differences from strict ECMA-262)
//!
//! * `"1e"` → 1 (a bare `e` with no sign/digits is not consumed at all);
//!   but `"10e-"` → NaN (an exponent *sign* with nothing after it is a hard
//!   failure — JS `parseFloat("10e-")` is 10).
//! * Exponent values accumulate in wrapping `i32`: `"1e4294967297"` → 1e1 =
//!   10, `"1e2147483648"` → 1e-2147483648 → 0 (corpus-verified).
//! * `"Infinity"` is accepted after the sign, but only when the remainder is
//!   empty or starts with whitespace — `"Infinity   a"` → Infinity (strict
//!   mode included; ECMA says NaN), `"Infinitya"` → NaN.
//! * `".   Infinity"` and `"e10   Infinity"` → Infinity: the leading junk is
//!   consumed (dot / exponent) and the trailing-whitespace skip lands on
//!   `"Infinity"` before the zero-digit check.
//! * Whitespace is Ruffle's set: `0x20 0x09 0x0a 0x0b 0x0c 0x0d`,
//!   `U+2000..=U+200B`, `U+2028`, `U+2029`, `U+205F`, `U+3000` — notably
//!   including U+200B (zero-width space) and excluding U+00A0.
//! * A trailing NUL is allowed in strict float mode (`"123\0"` → 123);
//!   strict int mode has no such exception.
//! * `parseInt` accumulates in `f64` (like avmplus): long digit strings can
//!   differ from correct rounding by an ulp, and huge inputs saturate to
//!   ±Infinity (corpus: ~367-digit string → Infinity).
//! * `parseFloat`/ToNumber on ≤15 significant digits accumulates digit-by-
//!   digit in `f64` and scales with `powi` (replicated exactly); >15 digits
//!   uses a single correctly-rounded parse (Ruffle uses exact BigInt
//!   arithmetic there — see Limitations).
//!
//! # Limitations / documented deviations
//!
//! * >15-digit strings with a *negative* effective exponent: Ruffle rounds
//!   twice (exact integer → f64, then divides by a `powi` power of ten);
//!   this module rounds once via a correctly-rounded token parse. Results
//!   can differ by 1 ulp on inputs no corpus test covers.
//! * >15-digit strings with a huge *positive* exponent: Ruffle's BigInt
//!   path computes `i64::pow(10, exp)` (panics/wraps past ~1e19); this
//!   module saturates to ±Infinity gracefully.
//! * No SWF < 11 bug-compat path (see above).
//! * Hex is only reachable through [`string_to_number`]'s integer fallback
//!   (Ruffle's structure); `parseFloat("0xff")` → 0 (stops at `x`), which
//!   the corpus confirms.
//! * This module does not implement `Number(value)` coercion for non-string
//!   values, `toLocaleString`, or radix `toString` (formatting lives in
//!   `avm2_number_format.rs`).

// ---------------------------------------------------------------------------
// Character classes (Ruffle's `skip_spaces` / `parse_sign` / digit helpers)
// ---------------------------------------------------------------------------

/// The exact whitespace set Ruffle's `skip_spaces` accepts (WStr units).
fn is_space_char(c: char) -> bool {
    matches!(
        c as u32,
        0x20 | 0x09 | 0x0d | 0x0a | 0x0c | 0x0b
            | 0x2000..=0x200b
            | 0x2028
            | 0x2029
            | 0x205f
            | 0x3000
    )
}

/// Consume leading whitespace; `*i` advances past it.
fn skip_spaces(chars: &[char], i: &mut usize) {
    while *i < chars.len() && is_space_char(chars[*i]) {
        *i += 1;
    }
}

/// Consume one optional sign; returns `true` for `-`.
fn parse_sign(chars: &[char], i: &mut usize) -> bool {
    if *i < chars.len() && chars[*i] == '-' {
        *i += 1;
        return true;
    }
    if *i < chars.len() && chars[*i] == '+' {
        *i += 1;
    }
    false
}

/// ASCII-only decimal digit value (Ruffle filters through `u8::try_from`,
/// so non-ASCII Unicode digits never count).
fn decimal_digit(c: char) -> Option<u32> {
    if (c as u32) < 128 && c.is_ascii_digit() {
        Some(c as u32 - '0' as u32)
    } else {
        None
    }
}

const INFINITY_CHARS: [char; 8] = ['I', 'n', 'f', 'i', 'n', 'i', 't', 'y'];

// ---------------------------------------------------------------------------
// Public API
// ---------------------------------------------------------------------------

/// ToNumber(string): the `Number("...")` coercion.
///
/// Empty or whitespace-only input → `0.0`. Valid decimal/Infinity literals
/// parse; otherwise the strict integer parse (radix 0: `0x`/`0X` prefix →
/// hex, else decimal) is tried, which is how `"0x10"` → 16 works. Anything
/// else → NaN. See the module docs for the exact quirk list.
pub fn string_to_number(s: &str) -> f64 {
    string_to_f64_inner(s, true, 11).unwrap_or_else(|| string_to_int_inner(s, 0, true))
}

/// `parseFloat(string)`: the longest valid numeric prefix, or NaN.
///
/// Trailing garbage is ignored; blank input is NaN (unlike strict mode).
pub fn parse_float(s: &str) -> f64 {
    string_to_f64_inner(s, false, 11).unwrap_or(f64::NAN)
}

/// `parseFloat(string)` with the SWF version selecting the pre-11 bug-compat
/// scan (Ruffle `string_to_f64`: SWF < 11 ignores the token end and rescans
/// the whole remainder, letting a second `.` reset the fraction counter).
pub fn parse_float_with_version(s: &str, swf_version: u8) -> f64 {
    string_to_f64_inner(s, false, swf_version).unwrap_or(f64::NAN)
}

/// `parseInt(string, radix)`.
///
/// `radix`: `None` (argument omitted / `undefined`) or `Some(0)` → infer
/// (`0x`/`0X` prefix → 16, else 10); `Some(2..=36)` → explicit radix (the
/// prefix is *not* consumed then — `"0x100"` radix 36 parses `x` as digit
/// 33); any other value → NaN. Leading whitespace and one sign are allowed;
/// scanning stops at the first invalid digit; no digits → NaN. The result
/// accumulates in `f64` (avmplus behavior): huge inputs saturate to
/// ±Infinity.
pub fn parse_int(s: &str, radix: Option<i32>) -> f64 {
    string_to_int_inner(s, radix.unwrap_or(0), false)
}

// ---------------------------------------------------------------------------
// Core float parser (Ruffle `string_to_f64`, swf >= 11 behavior)
// ---------------------------------------------------------------------------

fn string_to_f64_inner(s: &str, strict: bool, swf_version: u8) -> Option<f64> {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0usize;

    // Leading whitespace; blank string: strict -> 0, loose -> fail.
    skip_spaces(&chars, &mut i);
    if i == len {
        return if strict { Some(0.0) } else { None };
    }

    // Optional sign.
    let is_negative = parse_sign(&chars, &mut i);
    let after_sign = i;

    // Digits before the decimal point.
    let int_start = i;
    while i < len && chars[i].is_ascii_digit() {
        i += 1;
    }
    let mut total_digits = i - int_start;

    // At most one decimal point, then fraction digits.
    if i < len && chars[i] == '.' {
        i += 1;
        let frac_start = i;
        while i < len && chars[i].is_ascii_digit() {
            i += 1;
        }
        total_digits += i - frac_start;
    }

    // Exponent: 'e' or 'E', optional sign, wrapping i32 digits.
    let mut exponent: i32 = 0;
    if i < len && (chars[i] == 'e' || chars[i] == 'E') {
        i += 1;
        let exp_negative = parse_sign(&chars, &mut i);
        // Flash quirk: "e-" at the very end is a hard failure, but a bare
        // "e" (no sign, no digits) is simply never consumed.
        if exp_negative && i == len {
            return None;
        }
        while i < len && chars[i].is_ascii_digit() {
            exponent = exponent.wrapping_mul(10);
            exponent = exponent.wrapping_add(decimal_digit(chars[i]).unwrap_or(0) as i32);
            i += 1;
        }
        if exp_negative {
            exponent = exponent.wrapping_neg();
        }
    }
    let consumed_end = i;

    // Trailing whitespace.
    skip_spaces(&chars, &mut i);

    // No digits at all: only a signed "Infinity" is valid, and the text
    // after it must be empty or start with whitespace.
    if total_digits == 0 {
        if chars[i..].starts_with(&INFINITY_CHARS[..]) {
            let rest = &chars[i + INFINITY_CHARS.len()..];
            if rest.is_empty() || is_space_char(rest[0]) {
                return Some(if is_negative {
                    f64::NEG_INFINITY
                } else {
                    f64::INFINITY
                });
            }
            return None;
        }
        return None;
    }

    // Strict mode: only trailing whitespace (or one trailing NUL) may follow.
    if strict && i != len && chars[i] != '\0' {
        return None;
    }

    // Bug compatibility (Mozilla bug 513018, Ruffle `string_to_f64`):
    // SWF >= 11 rescans only the consumed token; SWF < 11 rescans the whole
    // remainder after the sign, so a second decimal point can reset the
    // fraction counter.
    let scan_end = if swf_version >= 11 { i.max(consumed_end) } else { len };
    let scan: Vec<char> = chars[after_sign..scan_end]
        .iter()
        .copied()
        .take_while(|&c| c.is_ascii_digit() || c == '.')
        .collect();

    let mut exponent = exponent;
    let result = if total_digits > 15 {
        // More than 15 significant digits: Ruffle accumulates the exact
        // integer in a BigInt, scales by any positive exponent, converts to
        // f64, then divides by a `powi` power of ten for negative exponents
        // (the double rounding this produces is observable).
        let mut digits = String::new();
        let mut decimal_digits: i32 = -1;
        for &c in &scan {
            if let Some(d) = decimal_digit(c) {
                if decimal_digits != -1 {
                    decimal_digits += 1;
                }
                digits.push(char::from(b'0' + d as u8));
            } else if c == '.' {
                decimal_digits = 0;
            } else {
                break;
            }
        }
        if decimal_digits > 0 {
            exponent -= decimal_digits;
        }
        if exponent > 0 {
            let exp = exponent as usize;
            if digits.len().saturating_add(exp) > 400 {
                if is_negative {
                    return Some(f64::NEG_INFINITY);
                }
                return Some(f64::INFINITY);
            }
            for _ in 0..exp {
                digits.push('0');
            }
        }
        match digits.parse::<f64>() {
            Ok(v) => v,
            Err(_) => return None, // unreachable for validated syntax
        }
    } else {
        // 15 or fewer significant digits: replicate the avmplus/Ruffle f64
        // accumulation bit-for-bit (digit loop, decimal-point counting,
        // powi scaling).
        let mut result = 0.0f64;
        let mut decimal_digits: i32 = -1;
        for &c in &scan {
            if let Some(d) = decimal_digit(c) {
                if decimal_digits != -1 {
                    decimal_digits += 1;
                }
                result *= 10.0;
                result += d as f64;
            } else if c == '.' {
                decimal_digits = 0;
            } else {
                break;
            }
        }
        if decimal_digits > 0 {
            exponent -= decimal_digits;
        }
        if exponent > 0 {
            result *= f64::powi(10.0, exponent);
        }
        result
    };

    // Negative exponent scaling (shared by both paths, as in Ruffle).
    let mut result = result;
    if exponent < 0 {
        if exponent < -307 {
            let diff = exponent + 307;
            result /= f64::powi(10.0, -diff);
            exponent = -307;
        }
        result /= f64::powi(10.0, -exponent);
    }

    Some(if is_negative { -result } else { result })
}

// ---------------------------------------------------------------------------
// Core integer parser (Ruffle `string_to_int`)
// ---------------------------------------------------------------------------

fn string_to_int_inner(s: &str, radix_in: i32, strict: bool) -> f64 {
    let chars: Vec<char> = s.chars().collect();
    let len = chars.len();
    let mut i = 0usize;

    // Leading whitespace, then one optional sign.
    skip_spaces(&chars, &mut i);
    let is_negative = parse_sign(&chars, &mut i);

    // Radix inference: a "0x"/"0X" prefix is consumed only when the radix
    // is 0 or 16; radix 0 without a prefix defaults to 10.
    let mut radix = radix_in;
    if radix == 16 || radix == 0 {
        if i + 1 < len && chars[i] == '0' && (chars[i + 1] == 'x' || chars[i + 1] == 'X') {
            i += 2;
            radix = 16;
        } else if radix == 0 {
            radix = 10;
        }
    }

    // Invalid radix or nothing left -> NaN.
    if !(2..=36).contains(&radix) || i == len {
        return f64::NAN;
    }

    // Scan digits in the radix (ASCII-only, case-insensitive), accumulating
    // in f64 exactly like avmplus does (huge inputs saturate to ±Infinity).
    let mut result = 0.0f64;
    let start = i;
    while i < len {
        let c = chars[i];
        let digit = if (c as u32) < 128 {
            c.to_digit(radix as u32)
        } else {
            None
        };
        match digit {
            Some(d) => {
                result *= radix as f64;
                result += d as f64;
                i += 1;
            }
            None => break,
        }
    }

    // No digits consumed -> NaN.
    if i == start {
        return f64::NAN;
    }

    // Strict mode: trailing whitespace allowed, anything else -> NaN.
    if strict {
        skip_spaces(&chars, &mut i);
        if i != len {
            return f64::NAN;
        }
    }

    if is_negative {
        result = -result;
    }
    result
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn nan(v: f64) -> bool {
        v.is_nan()
    }

    fn approx(a: f64, b: f64) -> bool {
        // Relative tolerance; both finite.
        let scale = a.abs().max(b.abs());
        scale == 0.0 || (a - b).abs() / scale < 1e-12
    }

    // -- parseInt: corpus values (parse_int/output.txt) -------------------

    #[test]
    fn parse_int_corpus_values() {
        let cases: &[(&str, Option<i32>, f64)] = &[
            ("123", None, 123.0),
            ("100", Some(10), 100.0),
            ("100", Some(0), 100.0), // radix 0 -> infer -> 10
            ("100", Some(2), 4.0),
            ("100", Some(36), 1296.0),
            ("0x123", None, 291.0),
            ("0xabc", None, 2748.0),
            ("010", Some(2), 2.0),
            ("-0100", None, -100.0),
            ("-0100z", None, -100.0), // stops at 'z'
            ("0x100", Some(36), 1540944.0), // 'x' = digit 33, no prefix strip
            (" 0x100", Some(36), 1540944.0),
            ("0y100", Some(36), 1587600.0), // 'y' = 34
            (" 0y100", Some(36), 1587600.0),
            ("-0x100", Some(36), -1540944.0),
            (" -0x100", Some(36), -1540944.0),
            ("-0y100", Some(36), -1587600.0),
            (" -0y100", Some(36), -1587600.0),
            ("-0x100", None, -256.0), // prefix inferred -> 16
            ("0-100", None, 0.0),     // stops at '-'
            ("+0x123", Some(33), 0.0),  // 'x' invalid in radix 33 -> stops at 0
            ("+0x123", Some(34), 1298259.0), // 'x' = 33 valid in radix 34
            ("0", None, 0.0),
            (" 0", None, 0.0),
            (" 0 ", None, 0.0),
            ("077", None, 77.0), // no octal in radix 10
            ("  077", None, 77.0),
            ("  077   ", None, 77.0),
            ("  -077", None, -77.0),
            ("077 ", None, 77.0),
            ("11", Some(2), 3.0),
            ("11", Some(3), 4.0),
            ("0x12", None, 18.0),
            ("0x12", Some(16), 18.0),
            ("12aaa", None, 12.0), // stops at 'a' in radix 10
            // Corpus parseInt(undefined, 32) -> 785077: Flash coerces the
            // undefined argument to "null" (AVM-layer fact; string level here).
            ("null", Some(32), 785077.0),
            ("undefined", Some(32), 33790067563981.0),
            // Corpus: parseInt(String.fromCharCode(0x2000) + "123") -> 123
            ("\u{2000}123", None, 123.0),
            ("\u{3000}-45", None, -45.0),
        ];
        for &(input, radix, expected) in cases {
            assert_eq!(
                parse_int(input, radix),
                expected,
                "parse_int({:?}, {:?})",
                input,
                radix
            );
        }
    }

    #[test]
    fn parse_int_corpus_nan() {
        let cases: &[(&str, Option<i32>)] = &[
            ("", None),
            ("   ", None),
            ("100", Some(1)),  // invalid radix
            ("100", Some(37)), // invalid radix
            ("100", Some(-1)), // invalid radix
            ("++1", None),
            ("0x+0X100", None), // '+' invalid after prefix
            ("0x  ", Some(16)),
            ("0x", Some(16)),
            ("0x", None),
            ("0x-100", None),
            (" 0x-100", None),
            ("0x -100", None),
            ("undefined", None), // 'u' invalid in radix 10
            ("\u{131}", None),   // corpus String.fromCharCode(305)
        ];
        for &(input, radix) in cases {
            assert!(
                nan(parse_int(input, radix)),
                "parse_int({:?}, {:?}) should be NaN",
                input,
                radix
            );
        }
    }

    #[test]
    fn parse_int_radix_inference() {
        // Prefix consumed only for radix 0 / omitted / explicit 16.
        assert_eq!(parse_int("0x10", None), 16.0);
        assert_eq!(parse_int("0x10", Some(0)), 16.0);
        assert_eq!(parse_int("0x10", Some(16)), 16.0);
        assert_eq!(parse_int("0X10", Some(16)), 16.0);
        // Explicit non-16 radix: 'x' is either a digit or a stop.
        assert_eq!(parse_int("0x10", Some(18)), 0.0); // 'x'=33 invalid in 18 -> stops at 0
        assert_eq!(parse_int("0x10", Some(32)), 0.0); // 'x'=33 invalid in 32
        // "0x10" radix 34: 0, x(33), 1, 0 -> ((33*34+1)*34+0) = 38182
        assert_eq!(parse_int("0x10", Some(34)), 38182.0);
        // No prefix -> decimal for radix 0.
        assert_eq!(parse_int("10", Some(0)), 10.0);
        // Uppercase hex digits.
        assert_eq!(parse_int("0XABC", None), 2748.0);
        assert_eq!(parse_int("0xFF", None), 255.0);
    }

    #[test]
    fn parse_int_huge_saturates() {
        // Corpus: ~367-digit decimal string -> Infinity (f64 accumulation).
        let huge = format!("1{}", "0".repeat(366));
        assert_eq!(parse_int(&huge, None), f64::INFINITY);
        // Corpus: huge hex string -> Infinity.
        let huge_hex = format!("0x1{}", "0".repeat(300)); // 16^300 ~ 10^361
        assert_eq!(parse_int(&huge_hex, None), f64::INFINITY);
        let neg_huge = format!("-1{}", "0".repeat(366));
        assert_eq!(parse_int(&neg_huge, None), f64::NEG_INFINITY);
    }

    #[test]
    fn parse_int_f64_accumulation() {
        // f64 accumulation rounds 2^53+1 to the nearest double.
        assert_eq!(parse_int("9007199254740993", None), 9007199254740992.0);
        // Exact small values stay exact.
        assert_eq!(parse_int("123456789", None), 123456789.0);
    }

    // -- parseFloat: corpus values (parse_float/output.txt) ----------------

    #[test]
    fn parse_float_corpus_values() {
        assert_eq!(parse_float("12345"), 12345.0);
        assert_eq!(parse_float("012345.67890"), 12345.6789);
        assert_eq!(parse_float("    99999.99999          "), 99999.99999);
        // 17 digits -> exact-integer path -> correctly rounded (corpus:
        // -22222222222222224).
        assert_eq!(parse_float("-22222222222222222"), -22222222222222224.0);
        assert!(approx(
            parse_float("-22222222.222222222"),
            "-22222222.222222222".parse::<f64>().unwrap()
        ));
        assert_eq!(parse_float(".0000000000000000000000005"), 5e-25);
        assert_eq!(parse_float("0000.12345GIBBERISH"), 0.12345);
        assert_eq!(parse_float("9e99999"), f64::INFINITY);
        assert!(approx(parse_float("+100e-100"), 1e-98));
        assert!(approx(parse_float("-123.234E+66"), -1.23234e68));
        assert_eq!(parse_float(".2E20E1"), 2e19); // stops at second 'E'
        assert_eq!(parse_float("-034.1+e20"), -34.1); // stops at '+'
        assert_eq!(parse_float("10e"), 10.0); // bare 'e' not consumed
        assert_eq!(parse_float("1.2345.678"), 1.2345);
        assert_eq!(parse_float("1.2345.6e50"), 1.2345);
        assert_eq!(parse_float("1   Infinity"), 1.0); // digits win over Infinity
        assert_eq!(parse_float("0xff"), 0.0); // no hex in parseFloat
    }

    #[test]
    fn parse_float_corpus_nan() {
        let cases: &[&str] = &[
            "",
            "-",
            "e10",
            "10e-",
            "Infinitya",
            "BADBAD",
            "\u{131}", // corpus String.fromCharCode(305)
        ];
        for &input in cases {
            assert!(nan(parse_float(input)), "parse_float({:?}) should be NaN", input);
        }
    }

    #[test]
    fn parse_float_infinity_forms() {
        assert_eq!(parse_float("Infinity"), f64::INFINITY);
        assert_eq!(parse_float("-Infinity"), f64::NEG_INFINITY);
        assert_eq!(parse_float("+Infinity"), f64::INFINITY);
        // Trailing whitespace after "Infinity" is OK; trailing junk is not.
        assert_eq!(parse_float("Infinity   a"), f64::INFINITY);
        assert!(nan(parse_float("Infinitya")));
        // Leading junk consumed before the trailing-whitespace skip lands
        // on "Infinity" (corpus-verified Flash behavior).
        assert_eq!(parse_float(".   Infinity"), f64::INFINITY);
        assert_eq!(parse_float("e10   Infinity"), f64::INFINITY);
        assert_eq!(parse_float(".e10   Infinity"), f64::INFINITY);
        assert!(nan(parse_float("infinity"))); // case-sensitive
        assert!(nan(parse_float("-INFINITY")));
    }

    #[test]
    fn parse_float_exponent_wrapping() {
        // Exponent digits accumulate in wrapping i32 (corpus-verified).
        assert_eq!(parse_float("1e4294967297"), 10.0); // 2^32+1 wraps to 1
        assert_eq!(parse_float("1e2147483648"), 0.0); // wraps to -2^31 -> underflow
        assert_eq!(parse_float("1e-2147483648"), 0.0); // wrapping_neg is a no-op
        assert!(approx(parse_float("1e308"), 1e308));
        assert_eq!(parse_float("1e309"), f64::INFINITY);
        assert_eq!(parse_float("1e-400"), 0.0); // -307 split underflow
    }

    #[test]
    fn parse_float_exponent_quirks() {
        // "e-" at end-of-string is a hard failure ...
        assert!(nan(parse_float("10e-")));
        // ... but a sign followed by whitespace is not.
        assert_eq!(parse_float("1e-   "), 1.0);
        assert_eq!(parse_float("1e+"), 1.0); // '+' with no digits -> exponent 0
        assert_eq!(parse_float("1e"), 1.0); // bare 'e' -> not consumed
        assert_eq!(parse_float("1e-0"), 1.0);
        assert_eq!(parse_float("1e0007"), 1e7); // leading zeros in exponent
    }

    #[test]
    fn parse_float_big_digit_path() {
        // >15 significant digits -> single correctly-rounded parse.
        assert_eq!(parse_float("9007199254740993"), 9007199254740992.0);
        assert_eq!(parse_float("123456789012345678"), 123456789012345680.0);
        // 25-digit fraction (corpus ".0000000000000000000000005").
        assert_eq!(parse_float(".0000000000000000000000005"), 5e-25);
        // Leading dot + >15 digits + exponent.
        assert!(approx(
            parse_float(".123456789012345678e3"),
            123.45678901234568
        ));
    }

    #[test]
    fn parse_float_le15_accumulation() {
        // <=15 digits: f64 accumulation + powi scaling (avmplus-exact).
        assert_eq!(parse_float("0.1"), 0.1);
        assert_eq!(parse_float("-0.5"), -0.5);
        assert_eq!(parse_float("5."), 5.0);
        assert_eq!(parse_float(".5"), 0.5);
        assert_eq!(parse_float("123456789012345"), 123456789012345.0); // 15 digits, exact
        assert!(approx(parse_float("1.5e10"), 1.5e10));
        assert_eq!(parse_float("0"), 0.0);
        assert_eq!(parse_float("-0"), -0.0);
        assert!(parse_float("-0").is_sign_negative());
    }

    // -- ToNumber(string) --------------------------------------------------

    #[test]
    fn string_to_number_basics() {
        // Empty / whitespace-only -> 0 (strict mode).
        assert_eq!(string_to_number(""), 0.0);
        assert_eq!(string_to_number("   "), 0.0);
        assert_eq!(string_to_number("\u{2000}"), 0.0);
        assert_eq!(string_to_number("123"), 123.0);
        assert_eq!(string_to_number("+5"), 5.0);
        assert_eq!(string_to_number("5.5"), 5.5);
        assert_eq!(string_to_number(".5"), 0.5);
        assert_eq!(string_to_number("5."), 5.0);
        assert_eq!(string_to_number("1e3"), 1000.0);
        assert_eq!(string_to_number("-0"), -0.0);
        assert!(string_to_number("-0").is_sign_negative());
        assert_eq!(string_to_number("  42  "), 42.0);
        assert_eq!(string_to_number("\u{2000}42\u{2000}"), 42.0);
        assert_eq!(string_to_number("\u{200b}7"), 7.0); // U+200B is whitespace here
    }

    #[test]
    fn string_to_number_hex_via_int_fallback() {
        assert_eq!(string_to_number("0x10"), 16.0);
        assert_eq!(string_to_number("0X10"), 16.0);
        assert_eq!(string_to_number("-0x10"), -16.0);
        assert_eq!(string_to_number("+0x10"), 16.0);
        assert_eq!(string_to_number(" 0x10 "), 16.0);
        assert_eq!(string_to_number("0x1234abcd"), 305441741.0);
        // Prefix without digits -> NaN.
        assert!(nan(string_to_number("0x")));
        assert!(nan(string_to_number("0X")));
        // Fractional hex -> NaN.
        assert!(nan(string_to_number("0x10.5")));
        // Decimal still wins over any hex reading.
        assert_eq!(string_to_number("10"), 10.0);
    }

    #[test]
    fn string_to_number_invalid() {
        let cases: &[&str] = &[
            "abc", "5x", "1.2345.6", "--1", "++1", "NaN", "1_000", "123abc", "e", ".", "-",
            "+", "0x", "infinity", "1.2.3",
        ];
        for &input in cases {
            assert!(
                nan(string_to_number(input)),
                "string_to_number({:?}) should be NaN",
                input
            );
        }
        // Note: " " (whitespace-only) is 0.0, not NaN - strict mode treats
        // blank input as zero (tested in string_to_number_basics).
    }

    #[test]
    fn string_to_number_quirks() {
        // "1e" -> 1 (Ruffle/Flash: bare 'e' is not consumed; ECMA strict
        // Number("1e") would be NaN).
        assert_eq!(string_to_number("1e"), 1.0);
        // "10e-" -> NaN (exponent sign with nothing after it).
        assert!(nan(string_to_number("10e-")));
        // Overflow / underflow.
        assert_eq!(string_to_number("1e400"), f64::INFINITY);
        assert_eq!(string_to_number("-1e400"), f64::NEG_INFINITY);
        assert_eq!(string_to_number("1e-400"), 0.0);
        // >15 digits: correctly rounded.
        assert_eq!(string_to_number("9007199254740993"), 9007199254740992.0);
        // Trailing NUL allowed in strict float mode (Flash quirk).
        assert_eq!(string_to_number("123\0"), 123.0);
        // ... but not in the strict int fallback: "0x10\0" -> NaN.
        assert!(nan(string_to_number("0x10\0")));
    }

    #[test]
    fn string_to_number_infinity() {
        assert_eq!(string_to_number("Infinity"), f64::INFINITY);
        assert_eq!(string_to_number("-Infinity"), f64::NEG_INFINITY);
        assert_eq!(string_to_number("+Infinity"), f64::INFINITY);
        assert!(nan(string_to_number("Infinitya")));
        assert!(nan(string_to_number("NaN")));
        // Quirk: trailing *whitespace* then junk still yields Infinity in
        // Ruffle (the strict check is skipped on the Infinity path);
        // ECMA would say NaN.
        assert_eq!(string_to_number("Infinity   a"), f64::INFINITY);
    }

    // -- whitespace set & consistency --------------------------------------

    #[test]
    fn whitespace_set_exact() {
        // Every character in Ruffle's skip_spaces set, leading and trailing.
        let spaces = [
            ' ', '\t', '\n', '\r', '\u{0b}', '\u{0c}', '\u{2000}', '\u{2005}', '\u{200b}',
            '\u{2028}', '\u{2029}', '\u{205f}', '\u{3000}',
        ];
        for &c in &spaces {
            assert_eq!(parse_float(&format!("{}123", c)), 123.0, "leading {:?}", c);
            assert_eq!(parse_float(&format!("123{}", c)), 123.0, "trailing {:?}", c);
            assert_eq!(parse_int(&format!("{}45", c), None), 45.0, "int leading {:?}", c);
        }
        // NOT whitespace: U+00A0 (Ruffle's set excludes it).
        assert!(nan(parse_float("\u{a0}123")));
        assert!(nan(string_to_number("\u{a0}123")));
    }

    #[test]
    fn parse_float_and_to_number_agree_on_valid_literals() {
        let cases: &[&str] = &[
            "123", "-45.67", "1e10", ".5", "5.", "+7", "0.001", "  9  ", "-0", "1e-7", "0xff",
        ];
        for &s in cases {
            // "0xff" differs by design (parseFloat stops at 'x'); compare
            // only non-hex literals here.
            if s.contains('x') || s.contains('X') {
                continue;
            }
            assert_eq!(
                parse_float(s),
                string_to_number(s),
                "mismatch on {:?} (except hex-by-design)",
                s
            );
        }
    }
}