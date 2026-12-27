//! Flash / Ruffle AVM2 `String` semantics as pure helper functions.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_string_ops.rs`.
//!
//! All operations are defined over UTF-16 code units, exactly as
//! Flash strings are laid out: `length` counts surrogate halves
//! separately, `charAt` / `charCodeAt` index code units, and slicing
//! never splits a surrogate pair. The `*_units` functions take and
//! return `&[u16]` / `Vec<u16>`; the `&str` variants convert through
//! `encode_utf16` / `String::from_utf16_lossy` (the lossy conversion
//! only matters for unit slices that contain unpaired surrogates,
//! which a Rust `&str` cannot hold anyway).
//!
//! Numeric arguments are `f64`, matching the VM's `get_f64` path:
//! pass `f64::NAN` for a missing or `undefined` argument. The index
//! normalisation reproduces Ruffle's `string_index` /
//! `string_wrapping_index` and the `substr` length handling,
//! including its quirks (negative lengths that wrap, `-0.6` truncating
//! to zero, and the `wrapped_around as usize` saturation check).
//!
//! Limitations: `split` is string-delimiter only (RegExp splitting is
//! not part of this module); case conversion is a per-code-unit
//! mapping derived from Rust's `char` case tables, whereas Ruffle
//! uses Flash's own `wstr` case tables, so a few exotic mappings
//! differ; `localeCompare` is the plain code-unit ordering Ruffle
//! implements, with only the SWF < 11 null/undefined quirk kept.
//! `concat` is a plain join; argument coercion to strings is the
//! caller's job.

/// UTF-16 code units of a Rust string.
pub fn utf16_units(s: &str) -> Vec<u16> {
    s.encode_utf16().collect()
}

/// Decode UTF-16 code units lossily (unpaired surrogates become
/// U+FFFD).
pub fn units_to_string(units: &[u16]) -> String {
    String::from_utf16_lossy(units)
}

/// `String.length`: number of UTF-16 code units.
pub fn length(s: &str) -> usize {
    s.encode_utf16().count()
}

/// ECMAScript `ToUint32`: non-finite becomes 0, otherwise truncate
/// toward zero and reduce modulo 2^32.
fn to_uint32(value: f64) -> u32 {
    if !value.is_finite() {
        return 0;
    }
    (value.trunc() as i64).rem_euclid(1 << 32) as u32
}

/// Ruffle's `string_index`: clamp an index into `[0, len]`.
/// `+Infinity` becomes `len`, negatives become 0, NaN becomes 0.
pub fn string_index(index: f64, len: usize) -> usize {
    if index == f64::INFINITY {
        len
    } else if index < 0.0 {
        0
    } else {
        (index as usize).min(len)
    }
}

/// Ruffle's `string_wrapping_index`: values <= -1.0 count backwards
/// from `len` (truncated toward zero), `+Infinity` becomes `len`,
/// `-Infinity` becomes 0, NaN becomes 0.
pub fn string_wrapping_index(index: f64, len: usize) -> usize {
    if index <= -1.0 {
        if index.is_infinite() {
            return 0;
        }
        let offset = index as isize;
        len.saturating_sub((-offset) as usize)
    } else {
        if index.is_infinite() {
            return len;
        }
        (index as usize).min(len)
    }
}

/// `charAt` on code units: negative indices yield an empty result,
/// NaN means index 0, fractions truncate, out-of-range yields empty.
pub fn char_at_units(units: &[u16], index: f64) -> Vec<u16> {
    if index < 0.0 {
        return Vec::new();
    }
    let index = if index.is_nan() { 0 } else { index as usize };
    units.get(index).copied().map(|u| vec![u]).unwrap_or_default()
}

/// `charAt` on a string.
pub fn char_at(s: &str, index: f64) -> String {
    units_to_string(&char_at_units(&utf16_units(s), index))
}

/// `charCodeAt` on code units: negative or out-of-range indices yield
/// NaN, NaN means index 0, fractions truncate.
pub fn char_code_at_units(units: &[u16], index: f64) -> f64 {
    if index < 0.0 {
        return f64::NAN;
    }
    let index = if index.is_nan() { 0 } else { index as usize };
    units.get(index).map_or(f64::NAN, |u| *u as f64)
}

/// `charCodeAt` on a string.
pub fn char_code_at(s: &str, index: f64) -> f64 {
    char_code_at_units(&utf16_units(s), index)
}

/// `String.fromCharCode` on code units: each value goes through
/// `ToUint32` and is then truncated to a `u16`, so `65616` becomes
/// 16, `-65456` becomes 80, and NaN / non-finite become 0.
pub fn from_char_code_units(values: &[f64]) -> Vec<u16> {
    values.iter().map(|&v| to_uint32(v) as u16).collect()
}

/// `String.fromCharCode` on a string (lossy for unpaired surrogates).
pub fn from_char_code(values: &[f64]) -> String {
    units_to_string(&from_char_code_units(values))
}

fn find_subsequence(haystack: &[u16], needle: &[u16], from: usize) -> Option<usize> {
    if needle.is_empty() {
        return Some(from.min(haystack.len()));
    }
    if needle.len() > haystack.len().saturating_sub(from) {
        return None;
    }
    (from..=haystack.len() - needle.len())
        .find(|&start| &haystack[start..start + needle.len()] == needle)
}

fn rfind_subsequence(haystack: &[u16], needle: &[u16], upto: usize) -> Option<usize> {
    let upto = upto.min(haystack.len());
    if needle.is_empty() {
        return Some(upto);
    }
    if needle.len() > upto {
        return None;
    }
    (0..=upto - needle.len())
        .rev()
        .find(|&start| &haystack[start..start + needle.len()] == needle)
}

/// `indexOf` on code units. `None` pattern (missing / null argument)
/// yields -1; `start` is clamped with [`string_index`].
pub fn index_of_units(haystack: &[u16], pattern: Option<&[u16]>, start: f64) -> i32 {
    let Some(pattern) = pattern else {
        return -1;
    };
    let start_index = string_index(start, haystack.len());
    find_subsequence(haystack, pattern, start_index)
        .map_or(-1, |pos| pos as i32)
}

/// `indexOf` on strings.
pub fn index_of(haystack: &str, pattern: &str, start: f64) -> i32 {
    index_of_units(&utf16_units(haystack), Some(&utf16_units(pattern)), start)
}

/// `lastIndexOf` on code units, reproducing Ruffle's handling of the
/// start argument: NaN / +Infinity search the whole string,
/// -Infinity yields -1, and the start is converted through `as i32`
/// (so negative starts yield -1, fractional starts truncate).
pub fn last_index_of_units(haystack: &[u16], pattern: Option<&[u16]>, start: f64) -> i32 {
    let Some(pattern) = pattern else {
        return -1;
    };
    let start_index = if start.is_nan() || start == f64::INFINITY {
        haystack.len()
    } else if start == f64::NEG_INFINITY {
        return -1;
    } else {
        match usize::try_from(start as i32) {
            Ok(n) => n + pattern.len(),
            Err(_) => return -1,
        }
    };
    rfind_subsequence(haystack, pattern, start_index).map_or(-1, |pos| pos as i32)
}

/// `lastIndexOf` on strings.
pub fn last_index_of(haystack: &str, pattern: &str, start: f64) -> i32 {
    last_index_of_units(&utf16_units(haystack), Some(&utf16_units(pattern)), start)
}

/// `slice` on code units: both bounds use
/// [`string_wrapping_index`]; an empty or reversed range yields an
/// empty result.
pub fn slice_units(units: &[u16], start: f64, end: f64) -> Vec<u16> {
    let start_index = string_wrapping_index(start, units.len());
    let end_index = string_wrapping_index(end, units.len());
    if start_index < end_index {
        units[start_index..end_index].to_vec()
    } else {
        Vec::new()
    }
}

/// `slice` on a string.
pub fn slice(s: &str, start: f64, end: f64) -> String {
    units_to_string(&slice_units(&utf16_units(s), start, end))
}

/// `substring` on code units: both bounds use [`string_index`] and
/// are swapped when reversed.
pub fn substring_units(units: &[u16], start: f64, end: f64) -> Vec<u16> {
    let mut start_index = string_index(start, units.len());
    let mut end_index = string_index(end, units.len());
    if end_index < start_index {
        std::mem::swap(&mut start_index, &mut end_index);
    }
    units[start_index..end_index].to_vec()
}

/// `substring` on a string.
pub fn substring(s: &str, start: f64, end: f64) -> String {
    units_to_string(&substring_units(&utf16_units(s), start, end))
}

/// `substr` on code units, porting Ruffle's length handling exactly:
/// NaN length becomes 0, lengths above 2^31-1 clamp, a length of
/// -Infinity becomes 0, lengths in (-1, 0) truncate to 0, and
/// lengths <= -1 wrap around from the end with an early empty result
/// when the wrapped range would reach or pass the start.
pub fn substr_units(units: &[u16], start: f64, len: f64) -> Vec<u16> {
    let start_index = string_wrapping_index(start, units.len());
    let mut len = if len.is_nan() {
        0.0
    } else {
        len.min(0x7FFF_FFFF as f64)
    };
    if len < 0.0 {
        if len.is_infinite() {
            len = 0.0;
        } else if len <= -1.0 {
            let wrapped_around = units.len() as f64 + len;
            if wrapped_around as usize + start_index >= units.len() {
                return Vec::new();
            }
            len = wrapped_around;
        } else {
            len = (len as isize) as f64;
        }
    }
    let end_index = units.len().min(start_index + len as usize);
    units[start_index..end_index].to_vec()
}

/// `substr` on a string.
pub fn substr(s: &str, start: f64, len: f64) -> String {
    units_to_string(&substr_units(&utf16_units(s), start, len))
}

/// `split` on code units with a string delimiter. `None` delimiter
/// splits on the literal `"undefined"` (Ruffle coerces a missing
/// argument to that string); `None` limit is unlimited, otherwise
/// the limit goes through `ToUint32` and 0 yields an empty vector.
/// An empty delimiter splits into single code units (Flash does not
/// add the leading/trailing empties a naive split would produce).
pub fn split_units(
    units: &[u16],
    delimiter: Option<&[u16]>,
    limit: Option<f64>,
) -> Vec<Vec<u16>> {
    let limit = match limit {
        None => usize::MAX,
        Some(value) => to_uint32(value) as usize,
    };
    if limit == 0 {
        return Vec::new();
    }
    let delimiter: Vec<u16> = match delimiter {
        Some(d) => d.to_vec(),
        None => "undefined".encode_utf16().collect(),
    };
    if delimiter.is_empty() {
        if units.is_empty() {
            return vec![Vec::new()];
        }
        return units
            .iter()
            .take(limit)
            .map(|&unit| vec![unit])
            .collect();
    }
    let mut parts = Vec::new();
    let mut rest = &units[..];
    while parts.len() < limit {
        match find_subsequence(rest, &delimiter, 0) {
            Some(pos) => {
                parts.push(rest[..pos].to_vec());
                rest = &rest[pos + delimiter.len()..];
            }
            None => {
                parts.push(rest.to_vec());
                break;
            }
        }
    }
    parts
}

/// `split` on a string.
pub fn split(s: &str, delimiter: Option<&str>, limit: Option<f64>) -> Vec<String> {
    split_units(
        &utf16_units(s),
        delimiter.map(utf16_units).as_deref(),
        limit,
    )
    .into_iter()
    .map(|part| units_to_string(&part))
    .collect()
}

/// `concat` on code units (argument coercion is the caller's job).
pub fn concat_units(base: &[u16], parts: &[&[u16]]) -> Vec<u16> {
    let mut out = base.to_vec();
    for part in parts {
        out.extend_from_slice(part);
    }
    out
}

/// `concat` on strings.
pub fn concat(base: &str, parts: &[&str]) -> String {
    let mut out = String::from(base);
    for part in parts {
        out.push_str(part);
    }
    out
}

fn map_case_unit(unit: u16, lower: bool) -> u16 {
    if unit < 0x80 {
        let byte = unit as u8;
        return if lower {
            byte.to_ascii_lowercase() as u16
        } else {
            byte.to_ascii_uppercase() as u16
        };
    }
    let Some(ch) = char::from_u32(unit as u32) else {
        return unit; // lone surrogate: unchanged
    };
    let mapped: Vec<char> = if lower {
        ch.to_lowercase().collect()
    } else {
        ch.to_uppercase().collect()
    };
    // Flash's case tables are one-to-one per code unit; keep the
    // unit when the Unicode mapping expands or is not a BMP scalar.
    if mapped.len() == 1 {
        let code = mapped[0] as u32;
        if code <= 0xFFFF && !(0xD800..0xE000).contains(&code) {
            return code as u16;
        }
    }
    unit
}

/// `toLowerCase` on code units (see module docs for the mapping
/// source).
pub fn to_lower_case_units(units: &[u16]) -> Vec<u16> {
    units.iter().map(|&unit| map_case_unit(unit, true)).collect()
}

/// `toUpperCase` on code units (see module docs for the mapping
/// source).
pub fn to_upper_case_units(units: &[u16]) -> Vec<u16> {
    units.iter().map(|&unit| map_case_unit(unit, false)).collect()
}

/// `toLowerCase` on a string.
pub fn to_lower_case(s: &str) -> String {
    units_to_string(&to_lower_case_units(&utf16_units(s)))
}

/// `toUpperCase` on a string.
pub fn to_upper_case(s: &str) -> String {
    units_to_string(&to_upper_case_units(&utf16_units(s)))
}

/// `localeCompare` on code units: the first differing code unit
/// decides by its signed difference, otherwise the shorter string
/// is "less" by 1.
pub fn locale_compare_units(a: &[u16], b: &[u16]) -> i32 {
    for (x, y) in a.iter().zip(b.iter()) {
        let diff = *x as i32 - *y as i32;
        if diff != 0 {
            return diff;
        }
    }
    if a.len() < b.len() {
        -1
    } else if a.len() > b.len() {
        1
    } else {
        0
    }
}

/// `localeCompare` on strings.
pub fn locale_compare(a: &str, b: &str) -> i32 {
    locale_compare_units(&utf16_units(a), &utf16_units(b))
}

/// Version-aware `localeCompare`: on SWF < 11 a null/undefined
/// `other` (`None`) yields 1 when `a` is empty and 0 otherwise;
/// on SWF >= 11 it compares against the literal `"undefined"`.
pub fn locale_compare_versioned(a: &[u16], other: Option<&[u16]>, swf_version: u8) -> i32 {
    match other {
        Some(other) => locale_compare_units(a, other),
        None if swf_version < 11 => {
            if a.is_empty() {
                1
            } else {
                0
            }
        }
        None => locale_compare_units(a, &"undefined".encode_utf16().collect::<Vec<_>>()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn u(s: &str) -> Vec<u16> {
        utf16_units(s)
    }

    #[test]
    fn length_counts_utf16_units() {
        assert_eq!(length(""), 0);
        assert_eq!(length("abc012aáâ"), 9);
        assert_eq!(length("😀"), 2);
        assert_eq!(length("👨\u{200D}👨\u{200D}👧\u{200D}👦"), 11);
        assert_eq!(length("你好こんにちは"), 7);
    }

    #[test]
    fn char_at_edges() {
        assert_eq!(char_at("abcdefg", f64::NAN), "a");
        assert_eq!(char_at("abcdefg", 1.1), "b");
        assert_eq!(char_at("abcdefg", 1.5), "b");
        assert_eq!(char_at("abcdefg", 7.0), "");
        assert_eq!(char_at("abcdefg", -1.0), "");
        assert_eq!(char_at("abcdefg", f64::INFINITY), "");
        assert_eq!(char_at("abcdefg", f64::NEG_INFINITY), "");
        assert_eq!(char_at("", 0.0), "");
        assert_eq!(char_at("あいうえお", 1.0), "い");
        assert_eq!(char_at_units(&u("😀"), 0.0), vec![0xD83D]);
    }

    #[test]
    fn char_code_at_edges() {
        assert_eq!(char_code_at("abcdefg", f64::NAN), 97.0);
        assert_eq!(char_code_at("abcdefg", 1.5), 98.0);
        assert!(char_code_at("abcdefg", 7.0).is_nan());
        assert!(char_code_at("abcdefg", -1.0).is_nan());
        assert!(char_code_at("abcdefg", f64::INFINITY).is_nan());
        assert_eq!(char_code_at("あいうえお", 1.0), 12356.0);
        assert_eq!(char_code_at("😀", 0.0), 55357.0);
    }

    #[test]
    fn from_char_code_truncates_to_u16() {
        assert_eq!(from_char_code(&[80.0]), "P");
        assert_eq!(from_char_code_units(&[12345.0]), vec![12345]);
        assert_eq!(from_char_code_units(&[65616.0]), vec![80]); // low 16 bits of 0x10050
        assert_eq!(from_char_code_units(&[-65456.0]), vec![80]);
        assert_eq!(from_char_code_units(&[f64::NAN]), vec![0]);
        assert_eq!(from_char_code(&[80.0, 81.0, 82.0]), "PQR");
        assert_eq!(from_char_code_units(&[]), Vec::<u16>::new());
    }

    #[test]
    fn index_of_corpus() {
        let s = "aaatestFOOtestaaanull";
        assert_eq!(index_of(s, "a", 0.0), 0);
        assert_eq!(index_of(s, "a", 16.0), 16);
        assert_eq!(index_of(s, "a", 13.0), 14);
        assert_eq!(index_of(s, "test", f64::NAN), 3);
        assert_eq!(index_of(s, "test", 4.0), 10);
        assert_eq!(index_of(s, "test", 100.0), -1);
        assert_eq!(index_of(s, "test", -1.0), 3);
        assert_eq!(index_of(s, "test", 4_294_967_300.0), -1);
        assert_eq!(index_of(s, "", 0.0), 0);
        assert_eq!(index_of(s, "", 5.0), 5);
        assert_eq!(index_of(s, "", 100.0), 21);
        assert_eq!(index_of_units(&u(s), None, 0.0), -1);
        assert_eq!(index_of("", "x", 0.0), -1);
    }

    #[test]
    fn last_index_of_corpus() {
        let s = "aaatestFOOtestaaanull";
        assert_eq!(last_index_of(s, "a", f64::NAN), 16);
        assert_eq!(last_index_of(s, "a", 16.0), 16);
        assert_eq!(last_index_of(s, "a", 14.0), 14);
        assert_eq!(last_index_of(s, "test", f64::NAN), 10);
        assert_eq!(last_index_of(s, "test", 4.0), 3);
        assert_eq!(last_index_of(s, "a", -1.0), -1);
        assert_eq!(last_index_of(s, "a", f64::NEG_INFINITY), -1);
        assert_eq!(last_index_of(s, "a", f64::INFINITY), 16);
        assert_eq!(last_index_of_units(&u(s), None, 0.0), -1);
        assert_eq!(last_index_of("abcabc", "", f64::NAN), 6);
    }

    #[test]
    fn slice_corpus() {
        assert_eq!(slice("123456789", 0.0, 9.0), "123456789");
        assert_eq!(slice("123456789", 0.0, -1.0), "12345678");
        assert_eq!(slice("123456789", -6.0, -1.0), "45678");
        assert_eq!(slice("123456789", 4.0, -3.0), "56");
        assert_eq!(slice("123456789", -5.0, 9.0), "56789");
        assert_eq!(slice("123456789", 2.0, f64::NAN), "");
        assert_eq!(slice("123456789", f64::NAN, 2.0), "12");
        assert_eq!(slice("123456789", 2.0, f64::NAN), "");
        assert_eq!(slice("123456789", 5.0, f64::INFINITY), "6789");
        assert_eq!(slice("123456789", f64::INFINITY, 5.0), "");
        assert_eq!(slice("123456789", -0.01, 0.0), "");
        assert_eq!(slice("123456789", 0.0, 1.0), "1");
        assert_eq!(slice("", f64::NAN, f64::NAN), "");
    }

    #[test]
    fn substring_swaps_and_clamps() {
        assert_eq!(substring("123456789", 5.0, 2.0), "345");
        assert_eq!(substring("123456789", -1.0, 3.0), "123");
        assert_eq!(substring("123456789", 2.0, f64::INFINITY), "3456789");
        assert_eq!(substring("123456789", f64::NAN, f64::NAN), "");
        assert_eq!(substring("123456789", 100.0, 200.0), "");
    }

    #[test]
    fn substr_negative_corpus() {
        assert_eq!(substr("abcdefg", 3.0, 5.0), "defg");
        assert_eq!(substr("abcdefg", 0.0, -2.0), "abcde");
        assert_eq!(substr("abcdefg", 1.0, -2.0), "bcdef");
        assert_eq!(substr("abcdefg", 2.0, -2.0), "");
        assert_eq!(substr("abcdefg", 1.0, -4.0), "bcd");
        assert_eq!(substr("abcdefg", 1.0, f64::NEG_INFINITY), "");
        assert_eq!(substr("abcdefg", 2.0, -1.0), "");
        assert_eq!(substr("abcdefg", 0.0, -3.0), "abcd");
        assert_eq!(substr("abcdefg", 2.0, -7.0), "");
        assert_eq!(substr("abcdefg", 5.0, -10.0), "");
    }

    #[test]
    fn substr_weird_edges() {
        assert_eq!(substr("123456789", 0.0, f64::INFINITY), "123456789");
        assert_eq!(substr("123456789", 0.0, f64::NEG_INFINITY), "");
        assert_eq!(substr("123456789", 0.0, f64::NAN), "");
        assert_eq!(substr("123456789", 0.0, 1.001), "1");
        assert_eq!(substr("123456789", 0.0, -0.6), "");
        assert_eq!(substr("123456789", 0.0, -1.0), "12345678");
        assert_eq!(substr("123456789", 0.0, 1e21), "123456789");
        assert_eq!(substr("123456789", f64::INFINITY, f64::INFINITY), "");
        assert_eq!(substr("123456789", f64::NEG_INFINITY, f64::INFINITY), "123456789");
        assert_eq!(substr("123456789", -0.01, -0.01), "");
    }

    #[test]
    fn split_corpus() {
        assert_eq!(split("a.b.c", Some("."), None), vec!["a", "b", "c"]);
        assert_eq!(split("a.b.c", Some(""), None), vec!["a", ".", "b", ".", "c"]);
        assert_eq!(split("a.b.c", None, None), vec!["a.b.c"]);
        assert_eq!(split("a.b.c", Some("a.b.c"), None), vec!["", ""]);
        assert_eq!(split("", Some(""), None), vec![""]);
        assert_eq!(split("a.b.c", Some("."), Some(0.0)), Vec::<String>::new());
        assert_eq!(split("a.b.c", Some("."), Some(2.0)), vec!["a", "b"]);
        assert_eq!(split("abc", Some("x"), None), vec!["abc"]);
    }

    #[test]
    fn concat_basic() {
        assert_eq!(concat("5", &[]), "5");
        assert_eq!(concat("5", &["1", "5"]), "515");
        assert_eq!(concat("a", &["b", "c"]), "abc");
    }

    #[test]
    fn case_conversion() {
        assert_eq!(to_lower_case("teST😋"), "test😋");
        assert_eq!(to_upper_case("teST😋"), "TEST😋");
        assert_eq!(to_lower_case("ÀÉÎ"), "àéî");
        assert_eq!(to_upper_case("àéî"), "ÀÉÎ");
        assert_eq!(to_lower_case("ΑΒΓ"), "αβγ");
        assert_eq!(to_upper_case("абв"), "АБВ");
        assert_eq!(to_lower_case("ABC-123"), "abc-123");
        assert_eq!(to_upper_case("abc-123"), "ABC-123");
    }

    #[test]
    fn locale_compare_ordering() {
        assert_eq!(locale_compare("abc", "abc"), 0);
        assert_eq!(locale_compare("abc", "abd"), -1);
        assert_eq!(locale_compare("abd", "abc"), 1);
        assert_eq!(locale_compare("aaaaaa", "aaaazz"), -25);
        assert_eq!(locale_compare("aaaazz", "aaaaaa"), 25);
        assert_eq!(locale_compare("aaaaa", "aaaaaa"), -1);
        assert_eq!(locale_compare("aaaaaaa", "aaaaaz"), -25);
        assert_eq!(locale_compare("😋", "a"), 55260);
        assert_eq!(locale_compare("", "a"), -1);
    }

    #[test]
    fn locale_compare_null_other_version_quirk() {
        // SWF < 11: null/undefined other -> 1 if empty, else 0.
        assert_eq!(locale_compare_versioned(&u("abc"), None, 10), 0);
        assert_eq!(locale_compare_versioned(&u(""), None, 10), 1);
        // SWF >= 11: compares against the literal "undefined".
        assert_eq!(locale_compare_versioned(&u("abc"), None, 11), -20);
        assert_eq!(locale_compare_versioned(&u("abc"), Some(&u("abd")), 11), -1);
    }
}
