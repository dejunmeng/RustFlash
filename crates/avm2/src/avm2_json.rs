//! Neutral JSON value model, parser and serializer for the RustFlash AVM2
//! `JSON.parse` / `JSON.stringify` implementation.
//!
//! This module is deliberately *neutral*: it models plain JSON documents only
//! and knows nothing about AVM2 values, activations or error objects. The
//! AVM2 layer (`avm2.rs`) owns everything that needs the VM:
//!
//! * Argument coercion (`JSON.parse` requires a string argument; anything
//!   else is `TypeError` / `SyntaxError #1132`).
//! * `toJSON` method invocation (Ruffle calls `toJSON(key)` before
//!   serializing each value).
//! * Replacer functions and property-list arrays (including the `#1131`
//!   validation and the slot/getter/dynamic property walk order).
//! * Reviver invocation binding (the AVM layer can either drive
//!   [`apply_reviver`] directly or apply revivers itself; see below).
//! * Circular-reference detection (`TypeError #1129`) — impossible here
//!   because [`JsonValue`] trees are acyclic by construction.
//! * Error construction: any `Err(String)` from [`parse_json`] becomes
//!   `SyntaxError: Error #1132: Invalid JSON parse input.` in the VM.
//! * Top-level `undefined`: `JSON.stringify(undefined)` returns
//!   `undefined` (not a string) and object/array slots holding `undefined`
//!   are skipped (objects) or nulled (arrays) *before* values reach this
//!   module — the neutral enum has no `Undefined` variant.
//!
//! # Compatibility targets
//!
//! * **Parser**: behaves like `serde_json::from_str` (which is what Ruffle
//!   uses), which in turn matches the Flash player for every case covered by
//!   the `json_parse*` corpus tests: strict grammar (no leading `+`, no
//!   leading zeros, digits required around `.` and in exponents), no
//!   trailing commas, no trailing characters, no comments, no BOM, whitespace
//!   limited to space/tab/LF/CR, lone surrogate escapes rejected, raw control
//!   characters in strings rejected, duplicate object keys collapse to one
//!   entry (last value wins, first position kept — `preserve_order`), and a
//!   nesting limit of 128 containers. Numbers parse to `f64` with
//!   underflow → ±0 and overflow rejected as invalid JSON (matching the
//!   `json_parse_numbers` Ruffle output: `1e-400` → `0`,
//!   `1.7976931348623159e308` → SyntaxError #1132).
//! * **Serializer**: matches `serde_json`'s compact and `PrettyFormatter`
//!   layouts (`": "` after keys in pretty mode, newline + indent repeated
//!   `depth` times before each element, closing `\n` + `indent×(depth−1)`,
//!   empty containers inline, indent bytes used verbatim), plus the Ruffle
//!   gap rules: string gaps truncated to their first 10 characters (empty →
//!   compact), numeric gaps via [`indent_spaces`] (clamped to 0..=10,
//!   truncated, 0 → compact).
//! * **Number formatting**: ECMA-262 / Flash `Number::toString` style
//!   (verified against `json_parse_numbers` output): finite check first
//!   (NaN/±Infinity → `null`), `-0` → `0`, positional notation for decimal
//!   exponents in `[-6, 21)`, otherwise exponential with explicit sign
//!   (`1e+21`, `1e-7`). Digits come from Rust's shortest round-trip `f64`
//!   `Display`, reformatted to the Flash layout.
//!
//! # Known deviations (documented on purpose)
//!
//! * Subnormal formatting: Flash prints ~17 exact digits (`5e-324` →
//!   `4.9406564584124654e-324`); this module prints the shortest
//!   round-trip form (`5e-324`). Only affects subnormals.
//! * Gap truncation counts Rust `char`s; Ruffle truncates AVM string *units*
//!   (UTF-16 or UTF-8 bytes depending on representation). Identical for
//!   ASCII (what the corpus tests).
//! * [`apply_reviver`] maps a reviver returning "undefined" on an array
//!   element to `JsonValue::Null` because the neutral enum cannot express
//!   `undefined` in an array (the AVM array keeps a real `Undefined`). For
//!   exact AVM reviver semantics the VM should apply revivers itself; the
//!   helper exists for object-shaped documents and tests.
//! * No recursion guard on the serializer (same as `serde_json`): a
//!   manually built pathologically deep tree could overflow the stack.
//!   The parser *is* depth-limited (128).

// ---------------------------------------------------------------------------
// Value model
// ---------------------------------------------------------------------------

/// A neutral JSON document node.
///
/// Objects keep insertion order as a `Vec` (duplicate keys are collapsed at
/// parse time; a hand-built `Object` may in principle contain duplicates and
/// [`stringify_json`] would emit all of them — the AVM layer never produces
/// those). There is deliberately no `Undefined` variant: `undefined` is an
/// AVM-layer concern (skip/null/return-undefined semantics).
#[derive(Debug, Clone, PartialEq)]
pub enum JsonValue {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<JsonValue>),
    /// Insertion-ordered members.
    Object(Vec<(String, JsonValue)>),
}

impl JsonValue {
    /// Object member lookup by key (first match). Non-objects → `None`.
    pub fn get(&self, key: &str) -> Option<&JsonValue> {
        match self {
            JsonValue::Object(entries) => entries.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
}

// ---------------------------------------------------------------------------
// Parser (serde_json / Flash compatible)
// ---------------------------------------------------------------------------

/// Maximum nesting depth for containers, matching `serde_json`'s default
/// recursion limit (Ruffle deserializes with `serde_json::from_str`).
const MAX_DEPTH: usize = 128;

/// Parse a JSON document text.
///
/// Acceptance rules mirror `serde_json::from_str` (see module docs). On
/// failure the `Err` message is descriptive; the AVM layer maps *any* error
/// to `SyntaxError #1132`.
pub fn parse_json(text: &str) -> Result<JsonValue, String> {
    let mut p = Parser {
        text,
        bytes: text.as_bytes(),
        pos: 0,
        depth: 0,
    };
    let v = p.parse_value()?;
    p.skip_ws();
    if p.pos != p.bytes.len() {
        return Err("trailing characters".to_string());
    }
    Ok(v)
}

/// Parse and immediately apply a reviver (bottom-up walk, ECMA order).
///
/// The reviver receives `(key, value)`; `None` means "undefined" (object
/// entries are removed, the top-level result becomes `None`). See
/// [`apply_reviver`] for array-element caveats.
pub fn parse_json_with_reviver(
    text: &str,
    reviver: &mut dyn FnMut(&str, JsonValue) -> Option<JsonValue>,
) -> Result<Option<JsonValue>, String> {
    let v = parse_json(text)?;
    Ok(apply_reviver(v, reviver))
}

struct Parser<'a> {
    text: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> Parser<'a> {
    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    /// JSON whitespace only: space, tab, LF, CR (no Unicode whitespace, no
    /// BOM — matching serde_json).
    fn skip_ws(&mut self) {
        while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
            self.pos += 1;
        }
    }

    fn enter(&mut self) -> Result<(), String> {
        self.depth += 1;
        if self.depth > MAX_DEPTH {
            return Err("maximum nesting depth exceeded".to_string());
        }
        Ok(())
    }

    fn leave(&mut self) {
        self.depth -= 1;
    }

    fn parse_value(&mut self) -> Result<JsonValue, String> {
        self.skip_ws();
        let c = match self.peek() {
            Some(c) => c,
            None => return Err("unexpected end of input".to_string()),
        };
        match c {
            b'{' => self.parse_object(),
            b'[' => self.parse_array(),
            b'"' => Ok(JsonValue::String(self.parse_string()?)),
            b't' => self.parse_literal("true", JsonValue::Bool(true)),
            b'f' => self.parse_literal("false", JsonValue::Bool(false)),
            b'n' => self.parse_literal("null", JsonValue::Null),
            b'-' | b'0'..=b'9' => self.parse_number(),
            _ => Err("expected value".to_string()),
        }
    }

    fn parse_literal(&mut self, word: &str, val: JsonValue) -> Result<JsonValue, String> {
        let w = word.as_bytes();
        if self.pos + w.len() <= self.bytes.len() && &self.bytes[self.pos..self.pos + w.len()] == w
        {
            self.pos += w.len();
            Ok(val)
        } else {
            Err("expected value".to_string())
        }
    }

    fn parse_number(&mut self) -> Result<JsonValue, String> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        // Integer part: '0' | [1-9][0-9]*  (no leading zeros, no '+')
        match self.peek() {
            Some(b'0') => self.pos += 1,
            Some(c) if c.is_ascii_digit() => {
                while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                    self.pos += 1;
                }
            }
            _ => return Err("expected value".to_string()),
        }
        // Fraction: '.' digits (at least one)
        if self.peek() == Some(b'.') {
            self.pos += 1;
            let mut digits = 0;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.pos += 1;
                digits += 1;
            }
            if digits == 0 {
                return Err("invalid number".to_string());
            }
        }
        // Exponent: [eE] [+-]? digits (at least one)
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            let mut digits = 0;
            while matches!(self.peek(), Some(c) if c.is_ascii_digit()) {
                self.pos += 1;
                digits += 1;
            }
            if digits == 0 {
                return Err("invalid number".to_string());
            }
        }
        // The token is now strictly validated; Rust's f64 parse agrees with
        // serde_json on rounding and underflow (→ ±0). A literal that
        // overflows f64 is rejected as invalid JSON (Ruffle's `json` crate
        // returns an out-of-range error, surfaced as SyntaxError #1132).
        let token = &self.text[start..self.pos];
        let n: f64 = token
            .parse()
            .map_err(|_| "invalid number".to_string())?;
        if !n.is_finite() {
            return Err("number out of range".to_string());
        }
        Ok(JsonValue::Number(n))
    }

    fn parse_string(&mut self) -> Result<String, String> {
        debug_assert_eq!(self.peek(), Some(b'"'));
        self.pos += 1; // opening quote
        let mut bytes: Vec<u8> = Vec::new();
        loop {
            let b = match self.peek() {
                Some(b) => b,
                None => return Err("unexpected end of input in string".to_string()),
            };
            self.pos += 1;
            match b {
                b'"' => break,
                c if c < 0x20 => {
                    return Err(format!(
                        "control character (0x{:02x}) found while parsing a string",
                        c
                    ));
                }
                b'\\' => {
                    let e = match self.peek() {
                        Some(e) => e,
                        None => return Err("unexpected end of input in string".to_string()),
                    };
                    self.pos += 1;
                    match e {
                        b'"' => bytes.push(b'"'),
                        b'\\' => bytes.push(b'\\'),
                        b'/' => bytes.push(b'/'),
                        b'b' => bytes.push(0x08),
                        b'f' => bytes.push(0x0C),
                        b'n' => bytes.push(b'\n'),
                        b'r' => bytes.push(b'\r'),
                        b't' => bytes.push(b'\t'),
                        b'u' => {
                            let hi = self.read_hex4()?;
                            if (0xD800..=0xDBFF).contains(&hi) {
                                // Leading surrogate: a trailing one must follow.
                                if self.peek() == Some(b'\\')
                                    && self.pos + 1 < self.bytes.len()
                                    && self.bytes[self.pos + 1] == b'u'
                                {
                                    self.pos += 2;
                                    let lo = self.read_hex4()?;
                                    if (0xDC00..=0xDFFF).contains(&lo) {
                                        let cp = 0x10000
                                            + (((hi - 0xD800) as u32) << 10)
                                            + ((lo - 0xDC00) as u32);
                                        match char::from_u32(cp) {
                                            Some(c) => push_char(&mut bytes, c),
                                            None => {
                                                return Err(
                                                    "invalid unicode escape".to_string()
                                                );
                                            }
                                        }
                                    } else {
                                        return Err(
                                            "lone trailing surrogate in hex escape".to_string()
                                        );
                                    }
                                } else {
                                    return Err(
                                        "lone leading surrogate in hex escape".to_string()
                                    );
                                }
                            } else if (0xDC00..=0xDFFF).contains(&hi) {
                                return Err(
                                    "lone trailing surrogate in hex escape".to_string()
                                );
                            } else {
                                match char::from_u32(hi as u32) {
                                    Some(c) => push_char(&mut bytes, c),
                                    None => {
                                        return Err(
                                            "invalid unicode escape".to_string()
                                        );
                                    }
                                }
                            }
                        }
                        other => {
                            return Err(format!(
                                "invalid escape \\{}",
                                char::from(other)
                            ));
                        }
                    }
                }
                c => bytes.push(c), // raw byte (multi-byte UTF-8 passes through)
            }
        }
        String::from_utf8(bytes).map_err(|_| "invalid string encoding".to_string())
    }

    fn read_hex4(&mut self) -> Result<u16, String> {
        if self.pos + 4 > self.bytes.len() {
            return Err("invalid unicode escape".to_string());
        }
        let mut n: u16 = 0;
        for _ in 0..4 {
            let c = self.bytes[self.pos];
            self.pos += 1;
            let d = match c {
                b'0'..=b'9' => (c - b'0') as u16,
                b'a'..=b'f' => (c - b'a' + 10) as u16,
                b'A'..=b'F' => (c - b'A' + 10) as u16,
                _ => return Err("invalid unicode escape".to_string()),
            };
            n = n * 16 + d;
        }
        Ok(n)
    }

    fn parse_array(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '['
        self.enter()?;
        let mut items: Vec<JsonValue> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.leave();
            return Ok(JsonValue::Array(items));
        }
        loop {
            self.skip_ws();
            let val = self.parse_value()?;
            items.push(val);
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b']') {
                        return Err("trailing comma".to_string());
                    }
                }
                Some(b']') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err("expected ',' or ']'".to_string()),
            }
        }
        self.leave();
        Ok(JsonValue::Array(items))
    }

    fn parse_object(&mut self) -> Result<JsonValue, String> {
        self.pos += 1; // '{'
        self.enter()?;
        let mut entries: Vec<(String, JsonValue)> = Vec::new();
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.leave();
            return Ok(JsonValue::Object(entries));
        }
        loop {
            self.skip_ws();
            if self.peek() != Some(b'"') {
                return Err("expected string key".to_string());
            }
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek() != Some(b':') {
                return Err("expected ':'".to_string());
            }
            self.pos += 1;
            self.skip_ws();
            let val = self.parse_value()?;
            // Duplicate keys collapse in place (serde_json preserve_order
            // IndexMap semantics: last value wins, first position kept).
            match entries.iter_mut().find(|(k, _)| *k == key) {
                Some(slot) => slot.1 = val,
                None => entries.push((key, val)),
            }
            self.skip_ws();
            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                    self.skip_ws();
                    if self.peek() == Some(b'}') {
                        return Err("trailing comma".to_string());
                    }
                }
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err("expected ',' or '}'".to_string()),
            }
        }
        self.leave();
        Ok(JsonValue::Object(entries))
    }
}

fn push_char(bytes: &mut Vec<u8>, c: char) {
    let mut buf = [0u8; 4];
    bytes.extend_from_slice(c.encode_utf8(&mut buf).as_bytes());
}

// ---------------------------------------------------------------------------
// Serializer (serde_json layout + Flash number formatting)
// ---------------------------------------------------------------------------

/// Serialize a JSON value.
///
/// `gap: None` (or an empty string) produces compact output. A non-empty
/// `gap` is truncated to its first 10 characters (Ruffle/ECMA rule) and used
/// verbatim as the pretty-print indent: newline + `gap×depth` before every
/// element, `": "` after keys, closing `\n` + `gap×(depth−1)`, empty
/// containers stay inline. Numeric gaps should be converted with
/// [`indent_spaces`] by the caller (the AVM layer).
pub fn stringify_json(value: &JsonValue, gap: Option<&str>) -> String {
    let gap = normalize_gap(gap);
    let mut out = String::new();
    write_value(&mut out, value, gap.as_deref(), 0);
    out
}

/// Compact serialization (`JSON.stringify(value)`).
pub fn stringify_json_compact(value: &JsonValue) -> String {
    stringify_json(value, None)
}

/// Ruffle gap rule: empty → compact; otherwise first 10 characters.
fn normalize_gap(gap: Option<&str>) -> Option<String> {
    let g = gap?;
    if g.is_empty() {
        return None;
    }
    Some(g.chars().take(10).collect())
}

/// Convert a numeric `gap` argument (`JSON.stringify(v, null, n)`) the way
/// Ruffle does: clamp to `[0, 10]`, truncate toward zero, `0` → `None`
/// (compact). NaN → `None`.
pub fn indent_spaces(count: f64) -> Option<String> {
    if count.is_nan() {
        return None;
    }
    let n = count.clamp(0.0, 10.0) as usize;
    if n == 0 {
        None
    } else {
        Some(" ".repeat(n))
    }
}

fn write_value(out: &mut String, v: &JsonValue, gap: Option<&str>, depth: usize) {
    match v {
        JsonValue::Null => out.push_str("null"),
        JsonValue::Bool(true) => out.push_str("true"),
        JsonValue::Bool(false) => out.push_str("false"),
        JsonValue::Number(n) => out.push_str(&format_json_number(*n)),
        JsonValue::String(s) => write_json_string(out, s),
        JsonValue::Array(items) => {
            if items.is_empty() {
                out.push_str("[]");
                return;
            }
            out.push('[');
            let d = depth + 1;
            for (i, it) in items.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Some(g) = gap {
                    out.push('\n');
                    push_indent(out, g, d);
                }
                write_value(out, it, gap, d);
            }
            if let Some(g) = gap {
                out.push('\n');
                push_indent(out, g, depth);
            }
            out.push(']');
        }
        JsonValue::Object(entries) => {
            if entries.is_empty() {
                out.push_str("{}");
                return;
            }
            out.push('{');
            let d = depth + 1;
            for (i, (k, val)) in entries.iter().enumerate() {
                if i > 0 {
                    out.push(',');
                }
                if let Some(g) = gap {
                    out.push('\n');
                    push_indent(out, g, d);
                }
                write_json_string(out, k);
                out.push(':');
                if gap.is_some() {
                    out.push(' ');
                }
                write_value(out, val, gap, d);
            }
            if let Some(g) = gap {
                out.push('\n');
                push_indent(out, g, depth);
            }
            out.push('}');
        }
    }
}

fn push_indent(out: &mut String, gap: &str, n: usize) {
    for _ in 0..n {
        out.push_str(gap);
    }
}

/// Serialize a JSON string with serde_json/ECMA escaping: `"` and `\`
/// escaped, short escapes for `\b \f \n \r \t`, other control characters
/// (< 0x20) as lowercase `\u00xx`. `/`, DEL (0x7f) and non-ASCII pass
/// through verbatim. Lone surrogates cannot occur in Rust `String`s.
fn write_json_string(out: &mut String, s: &str) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0C}' => out.push_str("\\f"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

/// Format a JSON number the ECMA-262 / Flash way (see module docs):
/// NaN/±Infinity → `"null"`, `-0`/`0` → `"0"`, positional notation for
/// decimal exponent `e` in `[-6, 21)`, else exponential `1e+21` / `1e-7`.
fn format_json_number(n: f64) -> String {
    if !n.is_finite() {
        return "null".to_string();
    }
    if n == 0.0 {
        return "0".to_string(); // also catches -0.0
    }
    let neg = n.is_sign_negative();
    let a = n.abs();
    // Rust's f64 Display: shortest round-trip, always positional.
    let d = a.to_string();
    let (int_part, frac_part) = match d.find('.') {
        Some(i) => (&d[..i], &d[i + 1..]),
        None => (d.as_str(), ""),
    };
    // Significant digits (leading zeros stripped).
    let all: Vec<u8> = int_part.bytes().chain(frac_part.bytes()).collect();
    let first_nz = all
        .iter()
        .position(|&b| b != b'0')
        .unwrap_or(all.len().saturating_sub(1));
    // Significant digits only: strip trailing zeros (1e21's Display is
    // "1" + 21 zeros; the exponential form must not print them).
    let digits: String = all[first_nz..]
        .iter()
        .map(|&b| b as char)
        .collect::<String>()
        .trim_end_matches('0')
        .to_string();
    // Decimal exponent e such that 10^e <= a < 10^(e+1).
    let e: i32 = if int_part.bytes().all(|b| b == b'0') {
        let j = frac_part.bytes().position(|b| b != b'0').unwrap_or(0);
        -((j as i32) + 1)
    } else {
        let i = int_part.bytes().position(|b| b != b'0').unwrap_or(0);
        int_part.len() as i32 - 1 - i as i32
    };
    let body = if (-6..21).contains(&e) {
        d // positional: Display output is already canonical
    } else {
        let mut s = String::new();
        s.push(digits.chars().next().unwrap_or('0'));
        if digits.len() > 1 {
            s.push('.');
            s.push_str(&digits[1..]);
        }
        s.push('e');
        if e > 0 {
            s.push('+');
        } else {
            s.push('-');
        }
        s.push_str(&e.abs().to_string());
        s
    };
    if neg {
        format!("-{}", body)
    } else {
        body
    }
}

// ---------------------------------------------------------------------------
// Reviver walk (ECMA / Ruffle order)
// ---------------------------------------------------------------------------

/// Apply a reviver bottom-up to a parsed document (ECMA `InternalizeJSONProperty`
/// order, matching the `json_parse` corpus: children first in document
/// order, the top-level node last with key `""`).
///
/// The callback receives `(key, value)` and returns `Some(v)` to keep/replace
/// or `None` for "undefined": object entries with `None` are removed;
/// array elements with `None` become [`JsonValue::Null`] (the neutral enum
/// cannot hold `undefined` — for exact AVM array semantics the VM should
/// apply revivers itself).
pub fn apply_reviver(
    root: JsonValue,
    reviver: &mut dyn FnMut(&str, JsonValue) -> Option<JsonValue>,
) -> Option<JsonValue> {
    let root2 = reviver_children(root, reviver);
    reviver("", root2)
}

/// Revive `v`'s subtree: every descendant is processed (and passed through
/// the reviver with its own key) but `v` itself is *not* — the caller
/// applies the reviver to `v` with the parent's key.
fn reviver_children(
    v: JsonValue,
    f: &mut dyn FnMut(&str, JsonValue) -> Option<JsonValue>,
) -> JsonValue {
    match v {
        JsonValue::Object(entries) => {
            let mut out = Vec::with_capacity(entries.len());
            for (k, val) in entries {
                let val2 = reviver_children(val, f);
                if let Some(v3) = f(&k, val2) {
                    out.push((k, v3));
                }
            }
            JsonValue::Object(out)
        }
        JsonValue::Array(items) => {
            let mut out = Vec::with_capacity(items.len());
            for (i, it) in items.into_iter().enumerate() {
                let it2 = reviver_children(it, f);
                let key = i.to_string();
                out.push(f(&key, it2).unwrap_or(JsonValue::Null));
            }
            JsonValue::Array(out)
        }
        other => other,
    }
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    fn num(n: f64) -> JsonValue {
        JsonValue::Number(n)
    }
    fn str_(s: &str) -> JsonValue {
        JsonValue::String(s.to_string())
    }
    fn obj(pairs: Vec<(&str, JsonValue)>) -> JsonValue {
        JsonValue::Object(pairs.into_iter().map(|(k, v)| (k.to_string(), v)).collect())
    }

    // -- parsing ----------------------------------------------------------

    #[test]
    fn parse_scalars() {
        assert_eq!(parse_json("null").unwrap(), JsonValue::Null);
        assert_eq!(parse_json("true").unwrap(), JsonValue::Bool(true));
        assert_eq!(parse_json("false").unwrap(), JsonValue::Bool(false));
        assert_eq!(parse_json("42").unwrap(), num(42.0));
        assert_eq!(parse_json("-3.5").unwrap(), num(-3.5));
        assert_eq!(parse_json("\"hi\"").unwrap(), str_("hi"));
        assert_eq!(parse_json("\"\"").unwrap(), str_(""));
    }

    #[test]
    fn parse_corpus_input_preserves_order() {
        // The exact INPUT from the json_parse corpus test.
        let v = parse_json(
            r#"{"test": "value", "another": [1, 2, 3], "example": {"recursive": "test"}}"#,
        )
        .unwrap();
        assert_eq!(
            v,
            obj(vec![
                ("test", str_("value")),
                (
                    "another",
                    JsonValue::Array(vec![num(1.0), num(2.0), num(3.0)])
                ),
                (
                    "example",
                    obj(vec![("recursive", str_("test"))])
                ),
            ])
        );
        // Key order is insertion order, not sorted.
        if let JsonValue::Object(entries) = &v {
            assert_eq!(entries[0].0, "test");
            assert_eq!(entries[1].0, "another");
            assert_eq!(entries[2].0, "example");
        } else {
            panic!("expected object");
        }
    }

    #[test]
    fn parse_duplicate_keys_last_value_first_position() {
        let v = parse_json(r#"{"b":1,"a":2,"b":3}"#).unwrap();
        assert_eq!(
            v,
            obj(vec![("b", num(3.0)), ("a", num(2.0))]) // b first (first position), value 3 (last)
        );
    }

    #[test]
    fn parse_empty_key_and_whitespace() {
        assert_eq!(parse_json(r#"{"":1}"#).unwrap(), obj(vec![("", num(1.0))]));
        let v = parse_json(" \t\n\r { \"a\" : [ 1 , 2 ] , \"b\" : null } \t\n ")
            .unwrap();
        assert_eq!(
            v,
            obj(vec![
                ("a", JsonValue::Array(vec![num(1.0), num(2.0)])),
                ("b", JsonValue::Null),
            ])
        );
    }

    #[test]
    fn parse_string_escapes() {
        assert_eq!(
            parse_json(r#""Aé\n\t\"\\\/\u0041""#).unwrap(),
            str_("Aé\n\t\"\\/A")
        );
    }

    #[test]
    fn parse_surrogate_pair() {
        // U+1F600 GRINNING FACE
        assert_eq!(parse_json(r#""\ud83d\ude00""#).unwrap(), str_("\u{1F600}"));
        // escaped pair inside larger string
        assert_eq!(
            parse_json(r#""a\ud83d\ude00b""#).unwrap(),
            str_("a\u{1F600}b")
        );
    }

    #[test]
    fn parse_rejects_bad_escapes_and_surrogates() {
        assert!(parse_json(r#""\ud800""#).is_err()); // lone leading
        assert!(parse_json(r#""\udc00""#).is_err()); // lone trailing
        assert!(parse_json(r#""\ud800A""#).is_err()); // leading + non-trailing
        assert!(parse_json(r#""\ud800\ud800""#).is_err()); // leading + leading
        assert!(parse_json(r#""\x""#).is_err()); // invalid escape
        assert!(parse_json(r#""\u00""#).is_err()); // truncated escape
        assert!(parse_json("\"a\u{1}b\"").is_err()); // raw control char
        assert!(parse_json("\"a\u{0}b\"").is_err()); // raw NUL
    }

    #[test]
    fn parse_rejects_trailing_commas() {
        assert!(parse_json("[1,]").is_err());
        assert!(parse_json(r#"{"a":1,}"#).is_err());
        assert!(parse_json("[,]").is_err());
        assert!(parse_json(r#"{"a":,}"#).is_err());
    }

    #[test]
    fn parse_rejects_trailing_characters_and_grammar() {
        assert!(parse_json("{}{}").is_err());
        assert!(parse_json("01").is_err()); // leading zero -> trailing '1'
        assert!(parse_json("nullx").is_err());
        assert!(parse_json("[1] [2]").is_err());
        assert!(parse_json("1.").is_err());
        assert!(parse_json(".5").is_err());
        assert!(parse_json("+1").is_err());
        assert!(parse_json("1e").is_err());
        assert!(parse_json("1e+").is_err());
        assert!(parse_json("--1").is_err());
        assert!(parse_json("0x10").is_err());
        assert!(parse_json("Null").is_err());
        assert!(parse_json("NULL").is_err());
        assert!(parse_json("undefined").is_err());
        assert!(parse_json("NaN").is_err());
        assert!(parse_json("Infinity").is_err());
        assert!(parse_json("{'a':1}").is_err()); // single quotes
        assert!(parse_json(r#"{"a" 1}"#).is_err()); // missing colon
        assert!(parse_json(r#"{"a":1"#).is_err()); // unterminated
        assert!(parse_json("[1").is_err());
        assert!(parse_json("\"abc").is_err());
        assert!(parse_json("").is_err());
        assert!(parse_json("   ").is_err());
        assert!(parse_json("\u{feff}{}").is_err()); // BOM rejected
    }

    #[test]
    fn parse_number_edges_match_corpus() {
        // json_parse_numbers Ruffle corpus expectations: overflow is a
        // SyntaxError #1132 (parse error), underflow becomes zero.
        assert!(parse_json("1.7976931348623159e308").is_err());
        assert!(parse_json("-1.7976931348623159e308").is_err());
        assert_eq!(parse_json("1.7976931348623157e308").unwrap(), num(f64::MAX));
        assert_eq!(parse_json("1e-400").unwrap(), num(0.0));
        let neg_zero = parse_json("-0").unwrap();
        assert_eq!(neg_zero, num(0.0));
        if let JsonValue::Number(n) = neg_zero {
            assert!(n.is_sign_negative(), "-0 must keep its sign");
        } else {
            panic!("expected number");
        }
        assert_eq!(
            parse_json("9007199254740993").unwrap(),
            num(9007199254740992.0)
        );
        assert_eq!(
            parse_json("18446744073709551615").unwrap(),
            num(18446744073709552000.0)
        );
        // subnormal stays positive
        if let JsonValue::Number(n) = parse_json("5e-324").unwrap() {
            assert!(n > 0.0 && n.is_subnormal());
        } else {
            panic!("expected number");
        }
        assert_eq!(parse_json("100.00").unwrap(), num(100.0));
        assert_eq!(parse_json("1.0").unwrap(), num(1.0));
    }

    #[test]
    fn parse_depth_limit_matches_serde_json() {
        let deep = format!("{}{}", "[".repeat(128), "]".repeat(128));
        assert!(parse_json(&deep).is_ok());
        let deeper = format!("{}{}", "[".repeat(129), "]".repeat(129));
        assert!(parse_json(&deeper).is_err());
        // objects count too
        let deep_obj = format!("{}{}{}", "{\"a\":".repeat(128), "1", "}".repeat(128));
        assert!(parse_json(&deep_obj).is_ok());
        let deeper_obj = format!("{}{}{}", "{\"a\":".repeat(129), "1", "}".repeat(129));
        assert!(parse_json(&deeper_obj).is_err());
    }

    // -- serialization ----------------------------------------------------

    #[test]
    fn stringify_compact() {
        let v = obj(vec![
            ("a", str_("b")),
            ("c", num(2.0)),
            (
                "d",
                JsonValue::Array(vec![num(1.0), num(2.0), num(3.0)]),
            ),
            ("e", obj(vec![("g", JsonValue::Null), ("h", str_("i"))])),
            ("k", num(5.3)),
        ]);
        assert_eq!(
            stringify_json_compact(&v),
            r#"{"a":"b","c":2,"d":[1,2,3],"e":{"g":null,"h":"i"},"k":5.3}"#
        );
        // top-level scalars
        assert_eq!(stringify_json_compact(&num(5.0)), "5");
        assert_eq!(stringify_json_compact(&str_("s")), "\"s\"");
        assert_eq!(stringify_json_compact(&JsonValue::Bool(true)), "true");
        assert_eq!(stringify_json_compact(&JsonValue::Null), "null");
        // empty containers inline even in pretty mode
        let empty = obj(vec![("e", JsonValue::Array(vec![])), ("o", obj(vec![]))]);
        assert_eq!(
            stringify_json(&empty, Some("  ")),
            "{\n  \"e\": [],\n  \"o\": {}\n}"
        );
    }

    #[test]
    fn stringify_roundtrip_corpus_input() {
        let text = r#"{"test": "value", "another": [1, 2, 3], "example": {"recursive": "test"}}"#;
        let v = parse_json(text).unwrap();
        assert_eq!(
            stringify_json_compact(&v),
            r#"{"test":"value","another":[1,2,3],"example":{"recursive":"test"}}"#
        );
        assert_eq!(parse_json(&stringify_json_compact(&v)).unwrap(), v);
    }

    #[test]
    fn stringify_number_formatting_flash_style() {
        // (input, expected JSON text) — Flash/ECMA NumberToString rules,
        // cross-checked against json_parse_numbers AS3 output style.
        let cases: &[(f64, &str)] = &[
            (5.3, "5.3"),
            (1.0, "1"),
            (0.0, "0"),
            (-0.0, "0"),
            (123.0, "123"),
            (-5.3, "-5.3"),
            (0.5, "0.5"),
            (1e-6, "0.000001"),      // e = -6 -> positional
            (1e-7, "1e-7"),          // e = -7 -> exponential
            (1e20, "100000000000000000000"), // e = 20 -> positional
            (1e21, "1e+21"),         // e = 21 -> exponential
            (1.5e21, "1.5e+21"),
            (9007199254740992.0, "9007199254740992"),
            (18446744073709552000.0, "18446744073709552000"),
            (f64::MAX, "1.7976931348623157e+308"),
            (0.1, "0.1"),
            (100.0, "100"),
        ];
        for &(n, expected) in cases {
            assert_eq!(
                stringify_json_compact(&num(n)),
                expected,
                "number {} formatted wrong",
                n
            );
        }
        // non-finite -> null (ECMA SerializeJSONNumber)
        assert_eq!(stringify_json_compact(&num(f64::NAN)), "null");
        assert_eq!(stringify_json_compact(&num(f64::INFINITY)), "null");
        assert_eq!(stringify_json_compact(&num(f64::NEG_INFINITY)), "null");
    }

    #[test]
    fn stringify_string_escaping() {
        // quote, backslash, short escapes, \u00xx lowercase, DEL + non-ASCII
        // pass through verbatim (serde_json ESCAPE table).
        let s = "a\"b\\c\u{0008}\u{000C}\n\r\t\u{001F}\u{007F}é\u{1F600}";
        let expected = "\"a\\\"b\\\\c\\b\\f\\n\\r\\t\\u001f\u{007F}é\u{1F600}\"";
        assert_eq!(stringify_json_compact(&str_(s)), expected);
        // round-trip
        assert_eq!(parse_json(&stringify_json_compact(&str_(s))).unwrap(), str_(s));
    }

    #[test]
    fn stringify_pretty_layout() {
        let v = obj(vec![
            ("a", num(1.0)),
            (
                "b",
                JsonValue::Array(vec![num(2.0), num(3.0)]),
            ),
        ]);
        // serde_json PrettyFormatter: ": " after keys, "\n"+indent*depth
        // before elements, closing "\n"+indent*(depth-1).
        assert_eq!(
            stringify_json(&v, Some("  ")),
            "{\n  \"a\": 1,\n  \"b\": [\n    2,\n    3\n  ]\n}"
        );
        // tab indent used verbatim (serde_json does not sanitize)
        assert_eq!(
            stringify_json(&v, Some("\t")),
            "{\n\t\"a\": 1,\n\t\"b\": [\n\t\t2,\n\t\t3\n\t]\n}"
        );
        // scalar with gap stays compact (no containers)
        assert_eq!(stringify_json(&num(1.0), Some("  ")), "1");
    }

    #[test]
    fn stringify_gap_truncation_and_empty() {
        let v = obj(vec![("a", num(1.0))]);
        // 13-char gap -> first 10 chars (Ruffle truncation rule)
        let truncated = stringify_json(&v, Some("0123456789ABC"));
        let ten = stringify_json(&v, Some("0123456789"));
        assert_eq!(truncated, ten);
        assert_eq!(truncated, "{\n0123456789\"a\": 1\n}");
        // empty gap -> compact
        assert_eq!(stringify_json(&v, Some("")), stringify_json_compact(&v));
        // None -> compact
        assert_eq!(stringify_json(&v, None), stringify_json_compact(&v));
    }

    #[test]
    fn indent_spaces_ruffle_rule() {
        assert_eq!(indent_spaces(2.0), Some("  ".to_string()));
        assert_eq!(indent_spaces(2.9), Some("  ".to_string())); // truncate
        assert_eq!(indent_spaces(10.0), Some(" ".repeat(10)));
        assert_eq!(indent_spaces(20.0), Some(" ".repeat(10))); // clamp
        assert_eq!(indent_spaces(0.0), None);
        assert_eq!(indent_spaces(-3.0), None); // clamp to 0 -> compact
        assert_eq!(indent_spaces(f64::NAN), None);
    }

    // -- reviver ----------------------------------------------------------

    #[test]
    fn reviver_follows_corpus_order() {
        // json_parse corpus reviver trace order:
        //   test value / 0 1 / 1 2 / 2 3 / another ... / recursive test /
        //   example ... / "" ...
        let v = parse_json(
            r#"{"test": "value", "another": [1, 2, 3], "example": {"recursive": "test"}}"#,
        )
        .unwrap();
        let mut keys: Vec<String> = Vec::new();
        let mut seen_another: Option<JsonValue> = None;
        let out = apply_reviver(v, &mut |k, val| {
            keys.push(k.to_string());
            if k == "another" {
                seen_another = Some(val.clone());
            }
            Some(val)
        });
        assert_eq!(
            keys,
            vec![
                "test", "0", "1", "2", "another", "recursive", "example", ""
            ]
        );
        assert_eq!(
            seen_another,
            Some(JsonValue::Array(vec![num(1.0), num(2.0), num(3.0)]))
        );
        assert!(out.is_some());
    }

    #[test]
    fn reviver_replaces_and_keeps_arrays() {
        // Corpus: `if (v is int) return "custom"` -> array becomes
        // ["custom","custom","custom"] (elements are kept, not dropped).
        let v = parse_json("[1,2,3]").unwrap();
        let out = apply_reviver(v, &mut |_k, val| match val {
            JsonValue::Number(n) if n.fract() == 0.0 => Some(str_("custom")),
            other => Some(other),
        });
        assert_eq!(
            out,
            Some(JsonValue::Array(vec![
                str_("custom"),
                str_("custom"),
                str_("custom"),
            ]))
        );
    }

    #[test]
    fn reviver_deletes_object_entries() {
        let v = obj(vec![("a", num(1.0)), ("b", num(2.0))]);
        let out = apply_reviver(v, &mut |k, val| {
            if k == "a" {
                None // "undefined" -> remove
            } else {
                Some(val)
            }
        });
        assert_eq!(out, Some(obj(vec![("b", num(2.0))])));
    }

    #[test]
    fn reviver_top_level_undefined() {
        let v = obj(vec![("a", num(1.0))]);
        let out = apply_reviver(v, &mut |_k, _val| None);
        assert_eq!(out, None); // top-level reviver returned undefined
    }

    #[test]
    fn parse_with_reviver_convenience() {
        let out = parse_json_with_reviver("[1,2]", &mut |k, val| {
            if k == "1" {
                None
            } else {
                Some(val)
            }
        })
        .unwrap();
        // array element "undefined" -> Null placeholder (documented deviation)
        assert_eq!(
            out,
            Some(JsonValue::Array(vec![num(1.0), JsonValue::Null]))
        );
    }

    // -- misc -------------------------------------------------------------

    #[test]
    fn value_get() {
        let v = obj(vec![("a", num(1.0)), ("b", str_("x"))]);
        assert_eq!(v.get("a"), Some(&num(1.0)));
        assert_eq!(v.get("b"), Some(&str_("x")));
        assert_eq!(v.get("c"), None);
        assert_eq!(JsonValue::Null.get("a"), None);
    }
}