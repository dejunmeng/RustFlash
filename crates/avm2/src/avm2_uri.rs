//! Flash / Ruffle global URI and string escaping for AVM2.
//!
//! Pure Rust, no external crates, standalone testable with
//! `rustc --edition 2021 --test src/avm2_uri.rs`.
//!
//! The functions mirror `core/src/avm2/globals/toplevel.rs` in the
//! Ruffle reference:
//!
//! * [`escape`] / [`unescape`] work on UTF-16 code units, the way
//!   Flash strings are laid out. `escape` emits `%XX` for code units
//!   up to 0xFF and `%uXXXX` above that, with uppercase hex; `unescape`
//!   accepts both forms (lowercase `u` only) and leaves malformed
//!   sequences literal. Unpaired surrogates are preserved by both.
//! * [`encode_uri`] / [`encode_uri_component`] percent-encode UTF-8
//!   bytes (uppercase hex) except for their respective unreserved
//!   sets. Surrogate pairs are combined into one scalar before encoding
//!   regardless of the SWF version passed in (matching Ruffle, whose
//!   SWF 10 behaviour is marked `known_failure`). Unpaired surrogates
//!   are an error.
//! * [`decode_uri`] / [`decode_uri_component`] decode percent-encoded
//!   UTF-8 strictly (truncated sequences, bad continuation bytes and
//!   invalid UTF-8 are errors). `decodeURI` re-emits reserved
//!   characters (`#$&+,/:;=?@`) still percent-encoded; the component
//!   variant decodes everything.
//!
//! Errors are reported as [`UriError`], carrying Flash error code
//! 1052 (`URIError: Error #1052: Invalid URI passed to <function>
//! function.`), so the VM can turn them into a thrown `URIError`.
//!
//! Notes:
//!
//! * `flash.utils.escapeMultiByte` / `unescapeMultiByte` operate on
//!   byte buffers; see [`escape_multi_byte`] and [`unescape_multi_byte`].
//! * `unescape` returns UTF-16 code units (`Vec<u16>`) because its
//!   output may contain unpaired surrogates, which a Rust `String`
//!   cannot hold.

use std::fmt;

/// A URI error suitable for the VM to throw as a Flash `URIError`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct UriError {
    /// Flash error code (always 1052 for these functions).
    pub code: u16,
    /// Name of the failing global function, e.g. `"decodeURI"`.
    pub function: &'static str,
    /// Full message, in the form Flash reports it.
    pub message: String,
}

impl UriError {
    fn invalid_uri(function: &'static str) -> Self {
        Self {
            code: 1052,
            function,
            message: format!("URIError: Error #1052: Invalid URI passed to {function} function."),
        }
    }
}

impl fmt::Display for UriError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.message)
    }
}

impl std::error::Error for UriError {}

// ---------------------------------------------------------------------------
// escape / unescape (UTF-16 code units)
// ---------------------------------------------------------------------------

const ESCAPE_UNRESERVED: &str = "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ@-_.*+/";

/// Flash `escape`: percent-encode every code unit outside the
/// unreserved set. Code units up to 0xFF become `%XX`, larger ones
/// become `%uXXXX`; hex digits are uppercase.
pub fn escape_units(input: &[u16]) -> String {
    let mut out = String::new();
    for &raw_unit in input {
        // Private-use marker range used by the AVM UTF-8 decoder to carry
        // lone surrogate code units inside a Rust `String`.
        let unit = if (0xE000..=0xE7FF).contains(&raw_unit) {
            0xD800 + (raw_unit - 0xE000)
        } else {
            raw_unit
        };
        if let Some(c) = char::from_u32(unit as u32) {
            if c.is_ascii() && ESCAPE_UNRESERVED.contains(c) {
                out.push(c);
                continue;
            }
        }
        if unit <= u8::MAX as u16 {
            out.push_str(&format!("%{unit:02X}"));
        } else {
            out.push_str(&format!("%u{unit:04X}"));
        }
    }
    out
}

/// Flash `escape` on a Rust string (converted through UTF-16 units,
/// so a surrogate pair is escaped as two `%uXXXX` sequences).
pub fn escape(input: &str) -> String {
    escape_units(&input.encode_utf16().collect::<Vec<_>>())
}

fn hex_value(unit: u16) -> Option<u32> {
    char::from_u32(unit as u32).and_then(|c| c.to_digit(16))
}

/// Flash `unescape` on UTF-16 code units. `%uXXXX` (lowercase `u`)
/// and `%XX` sequences decode to a single code unit; anything that
/// does not parse exactly (wrong length, non-hex digits, uppercase
/// `U`) is left literal, with only the `%` consumed. Unpaired
/// surrogates are allowed.
pub fn unescape_units(input: &[u16]) -> Vec<u16> {
    let mut out = Vec::with_capacity(input.len());
    let mut index = 0;
    while let Some(&unit) = input.get(index) {
        index += 1;
        if unit != b'%' as u16 {
            out.push(unit);
            continue;
        }
        let after_percent = index;
        let (len, consumed) = match input.get(index) {
            Some(&0x75) => (4, 1), // 'u'
            _ => (2, 0),
        };
        let digits = input.get(index + consumed..index + consumed + len);
        let parsed = digits.and_then(|digits| {
            digits
                .iter()
                .fold(Some(0u32), |acc, &digit| acc.and_then(|acc| hex_value(digit).map(|d| (acc << 4) | d)))
        });
        if let Some(value) = parsed {
            out.push(value as u16);
            index = after_percent + consumed + len;
        } else {
            out.push(b'%' as u16);
            index = after_percent;
        }
    }
    out
}

// ---------------------------------------------------------------------------
// flash.utils.escapeMultiByte / unescapeMultiByte
// ---------------------------------------------------------------------------

/// Flash `flash.utils.escapeMultiByte`: UTF-8 encode the string (lone
/// surrogates become U+FFFD via lossy conversion), stop at the first NUL
/// byte, keep ASCII alphanumerics and percent-encode every other byte.
pub fn escape_multi_byte(input: &str) -> String {
    let mut out = String::new();
    for ch in input.chars() {
        let cp = ch as u32;
        if (0xE000..=0xE7FF).contains(&cp) {
            // Lone surrogate marker -> UTF-8 replacement character.
            for b in [0xEFu8, 0xBF, 0xBD] {
                push_multi_byte_escaped(&mut out, b);
            }
            continue;
        }
        let mut buf = [0u8; 4];
        let encoded = ch.encode_utf8(&mut buf);
        let mut stop = false;
        for &b in encoded.as_bytes() {
            if b == 0 {
                stop = true;
                break;
            }
            push_multi_byte_escaped(&mut out, b);
        }
        if stop {
            break;
        }
    }
    out
}

fn push_multi_byte_escaped(out: &mut String, byte: u8) {
    if byte == 0 {
        return;
    }
    if byte.is_ascii_alphanumeric() {
        out.push(byte as char);
    } else {
        out.push_str(&format!("%{byte:02X}"));
    }
}

/// Flash's permissive AVM UTF-8 decoder (`DecodeAvmUtf8`): invalid or
/// truncated sequences are kept as their raw Latin-1 code unit, while
/// surrogate code points (CESU-8 style) are preserved as private-use
/// markers U+E000..U+E7FF so lone surrogates survive in a Rust String.
pub fn decode_avm_utf8(bytes: &[u8]) -> String {
    let mut units: Vec<u16> = Vec::with_capacity(bytes.len());
    let mut index = 0usize;
    while index < bytes.len() {
        let first = bytes[index];
        let ones = first.leading_ones();
        index += 1;
        if ones <= 1 {
            units.push(first as u16);
            continue;
        }
        let mb_count = (ones.saturating_sub(1)).min(3) as usize;
        let bm = u8::MAX.checked_shr(ones).unwrap_or(0);
        let mut ch = (bm & first) as u32;
        if index + mb_count <= bytes.len() {
            let mb = &bytes[index..index + mb_count];
            let mut ok = true;
            for &b in mb {
                if b.leading_ones() != 1 {
                    ok = false;
                    break;
                }
                ch = (ch << 6) | ((b & 0x3f) as u32);
            }
            if ok && ch >= 0x80 {
                index += mb_count;
                if ch < 0x10000 {
                    units.push(ch as u16);
                } else {
                    let c = ch - 0x10000;
                    units.push(0xD800 + ((c >> 10) as u16));
                    units.push(0xDC00 + ((c & 0x3FF) as u16));
                }
                continue;
            }
        }
        units.push(first as u16);
    }
    let mut out = String::with_capacity(units.len());
    for r in char::decode_utf16(units.into_iter()) {
        match r {
            Ok(c) => out.push(c),
            Err(e) => {
                let u = e.unpaired_surrogate();
                out.push(
                    char::from_u32(0xE000 + (u as u32 - 0xD800)).unwrap_or('\u{FFFD}'),
                );
            }
        }
    }
    out
}

fn multi_byte_hex(ch: char) -> Option<u8> {
    ch.to_digit(16).map(|d| d as u8)
}

/// Flash `flash.utils.unescapeMultiByte`: decode consecutive `%XX`
/// escapes as one AVM UTF-8 byte run; literal NUL terminates output.
/// Unpaired surrogate code units in the input become U+FFFD.
pub fn unescape_multi_byte(input: &str) -> String {
    let chars: Vec<char> = input
        .chars()
        .map(|c| {
            let cp = c as u32;
            if (0xE000..=0xE7FF).contains(&cp) {
                '\u{FFFD}'
            } else {
                c
            }
        })
        .collect();
    let mut out = String::new();
    let mut index = 0usize;
    let mut bytes: Vec<u8> = Vec::new();
    while index < chars.len() {
        let c = chars[index];
        index += 1;
        if c == '\0' {
            break;
        }
        if c == '%' {
            loop {
                let Some(&high_ch) = chars.get(index) else {
                    break;
                };
                index += 1;
                let Some(high) = multi_byte_hex(high_ch) else {
                    break;
                };
                let Some(&low_ch) = chars.get(index) else {
                    break;
                };
                index += 1;
                let Some(low) = multi_byte_hex(low_ch) else {
                    break;
                };
                bytes.push((high << 4) | low);
                if chars.get(index) != Some(&'%') {
                    break;
                }
                index += 1;
            }
            out.push_str(&decode_avm_utf8(&bytes));
            bytes.clear();
            continue;
        }
        out.push(c);
    }
    out
}

/// Flash `unescape` on a Rust string. The result is returned as
/// UTF-16 code units because malformed input can legitimately
/// produce unpaired surrogates.
pub fn unescape(input: &str) -> Vec<u16> {
    unescape_units(&input.encode_utf16().collect::<Vec<_>>())
}

// ---------------------------------------------------------------------------
// encodeURI / encodeURIComponent
// ---------------------------------------------------------------------------

const ENCODE_URI_UNRESERVED: &str =
    "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ@;/?:@&=+$,#-_.!~*'()";
const ENCODE_URI_COMPONENT_UNRESERVED: &str =
    "0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-_.!~*'()";

/// Percent-encode one UTF-8 byte slice as `%XX` (uppercase).
fn push_percent_encoded(out: &mut String, bytes: &[u8]) {
    for &byte in bytes {
        out.push_str(&format!("%{byte:02X}"));
    }
}

fn encode_units(input: &[u16], unreserved: &str, swf_version: u8, function: &'static str) -> Result<String, UriError> {
    let mut out = String::new();
    let _ = swf_version;
    let mut index = 0;
    while index < input.len() {
        let unit = input[index];
        if (0xE000..=0xE7FF).contains(&unit) {
            // Lone surrogate carried as a private-use marker.
            return Err(UriError::invalid_uri(function));
        }
        let scalar = if (0xD800..0xDC00).contains(&unit) {
            match input.get(index + 1) {
                Some(&low) if (0xDC00..0xE000).contains(&low) => {
                    index += 1;
                    0x10000 + (((unit - 0xD800) as u32) << 10) + ((low - 0xDC00) as u32)
                }
                _ => return Err(UriError::invalid_uri(function)),
            }
        } else if (0xDC00..0xE000).contains(&unit) {
            return Err(UriError::invalid_uri(function));
        } else {
            unit as u32
        };
        index += 1;
        let ch = char::from_u32(scalar).ok_or_else(|| UriError::invalid_uri(function))?;
        // Our String representation stores UTF-8, so an unpaired
        // surrogate produced by `String.fromCharCode` has already been
        // replaced with U+FFFD (`from_utf16_lossy`). Treat that marker
        // as the unpaired surrogate it came from: Flash throws #1052.
        if ch == '\u{FFFD}' {
            return Err(UriError::invalid_uri(function));
        }
        if ch.is_ascii() && unreserved.contains(ch) {
            out.push(ch);
        } else {
            let mut buf = [0u8; 4];
            push_percent_encoded(&mut out, ch.encode_utf8(&mut buf).as_bytes());
        }
    }
    Ok(out)
}

/// Flash `encodeURI` for the given SWF version.
pub fn encode_uri(input: &str, swf_version: u8) -> Result<String, UriError> {
    encode_uri_units(&input.encode_utf16().collect::<Vec<_>>(), swf_version, "encodeURI")
}

/// Flash `encodeURI` on raw UTF-16 code units for the given SWF
/// version. Unpaired surrogates are an error; on SWF >= 11 pairs
/// combine into one UTF-8 scalar, on SWF < 11 each unit is encoded
/// combined regardless of version (Ruffle-compatible).
pub fn encode_uri_units(
    input: &[u16],
    swf_version: u8,
    function: &'static str,
) -> Result<String, UriError> {
    encode_units(input, ENCODE_URI_UNRESERVED, swf_version, function)
}

/// Flash `encodeURIComponent` for the given SWF version.
pub fn encode_uri_component(input: &str, swf_version: u8) -> Result<String, UriError> {
    encode_uri_component_units(
        &input.encode_utf16().collect::<Vec<_>>(),
        swf_version,
        "encodeURIComponent",
    )
}

/// Flash `encodeURIComponent` on raw UTF-16 code units for the given
/// SWF version. See [`encode_uri_units`] for the version behaviour.
pub fn encode_uri_component_units(
    input: &[u16],
    swf_version: u8,
    function: &'static str,
) -> Result<String, UriError> {
    encode_units(input, ENCODE_URI_COMPONENT_UNRESERVED, swf_version, function)
}

// ---------------------------------------------------------------------------
// decodeURI / decodeURIComponent
// ---------------------------------------------------------------------------

/// Read one `%XX` byte from the remaining character iterator.
fn read_percent_byte<I: Iterator<Item = char>>(chars: &mut I, function: &'static str) -> Result<u8, UriError> {
    let high = chars
        .next()
        .and_then(|c| c.to_digit(16))
        .ok_or_else(|| UriError::invalid_uri(function))?;
    let low = chars
        .next()
        .and_then(|c| c.to_digit(16))
        .ok_or_else(|| UriError::invalid_uri(function))?;
    Ok(((high << 4) | low) as u8)
}

fn decode_inner(input: &str, reserved: &str, function: &'static str) -> Result<String, UriError> {
    let mut out = String::new();
    let mut chars = input.chars();
    while let Some(c) = chars.next() {
        if c != '%' {
            out.push(c);
            continue;
        }
        let mut bytes: Vec<u8> = Vec::with_capacity(4);
        let first = read_percent_byte(&mut chars, function)?;
        bytes.push(first);
        if first & 0x80 != 0 {
            let n = first.leading_ones();
            if n == 1 || n > 4 {
                return Err(UriError::invalid_uri(function));
            }
            for _ in 1..n {
                if chars.next() != Some('%') {
                    return Err(UriError::invalid_uri(function));
                }
                let byte = read_percent_byte(&mut chars, function)?;
                if byte & 0xC0 != 0x80 {
                    return Err(UriError::invalid_uri(function));
                }
                bytes.push(byte);
            }
        }
        if bytes.len() == 1 && reserved.contains(bytes[0] as char) {
            out.push_str(&format!("%{:02X}", bytes[0]));
        } else {
            match String::from_utf8(bytes) {
                Ok(decoded) => out.push_str(&decoded),
                Err(_) => return Err(UriError::invalid_uri(function)),
            }
        }
    }
    Ok(out)
}

/// Flash `decodeURI`: reserved characters (`#$&+,/:;=?@`) stay
/// percent-encoded; malformed sequences throw a 1052 `URIError`.
pub fn decode_uri(input: &str) -> Result<String, UriError> {
    decode_inner(input, "#$&+,/:;=?@", "decodeURI")
}

/// Flash `decodeURIComponent`: every percent sequence decodes;
/// malformed sequences throw a 1052 `URIError`.
pub fn decode_uri_component(input: &str) -> Result<String, UriError> {
    decode_inner(input, "", "decodeURIComponent")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn units(s: &str) -> Vec<u16> {
        s.encode_utf16().collect()
    }

    // The AS source writes `\z` here, which Flash string parsing
    // reduces to a plain `z` (no backslash in the input).
    const PUNCT: &str = "!\"£$%^&*()1234567890qwertyuiop[]asdfghjkl;'#zxcvbnm,./QWERTYUIOP{}ASDFGHJKL:@~|ZXCVBNM<>?\u{10}";

    #[test]
    fn escape_basic_and_surrogate_pair() {
        assert_eq!(escape("test"), "test");
        assert_eq!(escape(""), "");
        assert_eq!(escape("\u{5}"), "%05");
        assert_eq!(escape("😭"), "%uD83D%uDE2D");
        assert_eq!(escape_units(&[0xDC00]), "%uDC00");
        assert_eq!(escape_units(&[0xFF]), "%FF");
        assert_eq!(escape_units(&[0x100]), "%u0100");
    }

    #[test]
    fn escape_punctuation_corpus() {
        assert_eq!(
            escape(PUNCT),
            "%21%22%A3%24%25%5E%26*%28%291234567890qwertyuiop%5B%5Dasdfghjkl%3B%27%23zxcvbnm%2C./QWERTYUIOP%7B%7DASDFGHJKL%3A@%7E%7CZXCVBNM%3C%3E%3F%10"
        );
    }

    #[test]
    fn unescape_valid_and_roundtrip() {
        assert_eq!(unescape("%32%33"), units("23"));
        assert_eq!(unescape("aa %32%33"), units("aa 23"));
        assert_eq!(unescape("%32 aa %33"), units("2 aa 3"));
        assert_eq!(unescape("%32%33 aa"), units("23 aa"));
        assert_eq!(unescape("%uD83D%uDE2D"), units("😭"));
        assert_eq!(unescape("%uDC00"), vec![0xDC00]); // unpaired allowed
        assert_eq!(unescape(&escape("😊")), units("😊"));
        assert_eq!(
            unescape(&escape("&& 😊 😊 😊 😊 😊bb")),
            units("&& 😊 😊 😊 😊 😊bb")
        );
    }

    #[test]
    fn unescape_malformed_left_literal() {
        assert_eq!(unescape("%32%3"), units("2%3"));
        assert_eq!(unescape("%%3"), units("%%3"));
        assert_eq!(unescape("%G3"), units("%G3"));
        assert_eq!(unescape("%u"), units("%u"));
        assert_eq!(unescape("%u33"), units("%u33"));
        assert_eq!(unescape("%U3333"), units("%U3333"));
        assert_eq!(unescape("%u333G"), units("%u333G"));
        assert_eq!(unescape("%"), units("%"));
        assert_eq!(unescape(""), Vec::<u16>::new());
    }

    #[test]
    fn encode_uri_corpus() {
        assert_eq!(encode_uri("test", 11).unwrap(), "test");
        assert_eq!(encode_uri("\u{5}", 11).unwrap(), "%05");
        assert_eq!(encode_uri("😭", 11).unwrap(), "%F0%9F%98%AD");
        assert_eq!(
            encode_uri(PUNCT, 11).unwrap(),
            "!%22%C2%A3$%25%5E&*()1234567890qwertyuiop%5B%5Dasdfghjkl;'#zxcvbnm,./QWERTYUIOP%7B%7DASDFGHJKL:@~%7CZXCVBNM%3C%3E?%10"
        );
    }

    #[test]
    fn encode_uri_component_corpus() {
        assert_eq!(encode_uri_component("test", 11).unwrap(), "test");
        assert_eq!(encode_uri_component("😭", 11).unwrap(), "%F0%9F%98%AD");
        assert_eq!(
            encode_uri_component(PUNCT, 11).unwrap(),
            "!%22%C2%A3%24%25%5E%26*()1234567890qwertyuiop%5B%5Dasdfghjkl%3B'%23zxcvbnm%2C.%2FQWERTYUIOP%7B%7DASDFGHJKL%3A%40~%7CZXCVBNM%3C%3E%3F%10"
        );
    }

    #[test]
    fn encode_swf11_surrogate_pairs() {
        assert_eq!(
            encode_uri_units(&[0xD842, 0xDF9F], 11, "encodeURI").unwrap(),
            "%F0%A0%AE%9F"
        );
        assert_eq!(
            encode_uri_units(&[0xDBFF, 0xDFFF], 11, "encodeURI").unwrap(),
            "%F4%8F%BF%BF"
        );
        assert_eq!(
            encode_uri_units(&[0xD800, 0xDC00], 11, "encodeURIComponent").unwrap(),
            "%F0%90%80%80"
        );
    }

    #[test]
    fn encode_unpaired_surrogates_error() {
        for input in [&[0xDC00u16][..], &[0xDC00, 0xDFFF], &[0xDC00, 0xABAB], &[0xDE00, 0xABAB]] {
            let err = encode_uri_units(input, 11, "encodeURI").unwrap_err();
            assert_eq!(err.code, 1052);
            assert_eq!(err.function, "encodeURI");
            assert_eq!(
                err.message,
                "URIError: Error #1052: Invalid URI passed to encodeURI function."
            );
            assert!(encode_uri_component_units(input, 11, "encodeURIComponent").is_err());
        }
    }

    #[test]
    fn encode_surrogate_pair_swf10_modern() {
        // Surrogate pairs combine into one scalar even for SWF 10 (as Ruffle).
        assert_eq!(
            encode_uri_units(&[0xD800, 0xDC00], 10, "encodeURI").unwrap(),
            "%F0%90%80%80"
        );
        assert_eq!(encode_uri("test", 10).unwrap(), "test");
        assert!(encode_uri_units(&[0xDC00], 10, "encodeURI").is_err());
    }

    #[test]
    fn decode_reserved_handling() {
        assert_eq!(decode_uri("%3A").unwrap(), "%3A");
        assert_eq!(decode_uri_component("%3A").unwrap(), ":");
        let input = "~!%40%23%24%25%5E%26*()_%2B%5B%5D%5C%7B%7D%7C%3B'%2C.%2F%3C%3E%3F";
        assert_eq!(
            decode_uri(input).unwrap(),
            "~!%40%23%24%^%26*()_%2B[]\\{}|%3B'%2C.%2F<>%3F"
        );
        assert_eq!(
            decode_uri_component(input).unwrap(),
            "~!@#$%^&*()_+[]\\{}|;',./<>?"
        );
    }

    #[test]
    fn decode_multibyte_and_plain() {
        assert_eq!(decode_uri("%F0%A0%AE%9F").unwrap(), "𠮟");
        assert_eq!(decode_uri("test").unwrap(), "test");
        assert_eq!(decode_uri("😭").unwrap(), "😭");
        assert_eq!(decode_uri_component("%C2%A3").unwrap(), "£");
        assert_eq!(decode_uri_component("%25").unwrap(), "%");
    }

    #[test]
    fn decode_malformed_errors() {
        for bad in ["%E0%A4%A", "%FFabcd", "%", "%A", "%G1", "%C3", "%C3%28"] {
            let err = decode_uri(bad).unwrap_err();
            assert_eq!(err.code, 1052);
            assert_eq!(err.function, "decodeURI");
            assert!(decode_uri_component(bad).is_err());
        }
    }

    #[test]
    fn encode_decode_roundtrip() {
        for input in ["hello world", "a/b?c=d&e", "😭£", "100%"] {
            assert_eq!(decode_uri(&encode_uri(input, 11).unwrap()).unwrap(), input);
            assert_eq!(
                decode_uri_component(&encode_uri_component(input, 11).unwrap()).unwrap(),
                input
            );
        }
    }
}
