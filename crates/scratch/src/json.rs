//! `util/JSON.as` 与 `util/ReadStream.as` 的 JSON 解析/序列化移植。
//!
//! 支持原版宽松格式：注释、`0x` 十六进制、`Infinity`、`-Infinity`、`NaN`；
//! 序列化使用紧凑格式并保留对象键顺序（`Object(Vec<(String, Json)>)`）。

use crate::value::number_to_string;
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
    Null,
    Bool(bool),
    Number(f64),
    String(String),
    Array(Vec<Json>),
    Object(Vec<(String, Json)>),
}

impl Default for Json {
    fn default() -> Self {
        Json::Null
    }
}

impl Json {
    pub fn object() -> Self {
        Json::Object(Vec::new())
    }
    pub fn array() -> Self {
        Json::Array(Vec::new())
    }

    pub fn as_object(&self) -> Option<&[(String, Json)]> {
        match self {
            Json::Object(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_array(&self) -> Option<&[Json]> {
        match self {
            Json::Array(v) => Some(v),
            _ => None,
        }
    }
    pub fn as_str(&self) -> Option<&str> {
        match self {
            Json::String(s) => Some(s),
            _ => None,
        }
    }
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Json::Number(n) => Some(*n),
            Json::String(s) => s.trim().parse::<f64>().ok(),
            Json::Bool(b) => Some(if *b { 1.0 } else { 0.0 }),
            _ => None,
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Json::Bool(b) => Some(*b),
            _ => None,
        }
    }
    pub fn get(&self, key: &str) -> Option<&Json> {
        match self {
            Json::Object(v) => v.iter().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn get_mut(&mut self, key: &str) -> Option<&mut Json> {
        match self {
            Json::Object(v) => v.iter_mut().find(|(k, _)| k == key).map(|(_, v)| v),
            _ => None,
        }
    }
    pub fn set(&mut self, key: impl Into<String>, value: Json) {
        let key = key.into();
        if let Json::Object(v) = self {
            if let Some((_, slot)) = v.iter_mut().find(|(k, _)| *k == key) {
                *slot = value;
                return;
            }
            v.push((key, value));
        }
    }
    pub fn push(&mut self, value: Json) {
        if let Json::Array(v) = self {
            v.push(value);
        }
    }
    pub fn is_null(&self) -> bool {
        matches!(self, Json::Null)
    }

    pub fn get_str(&self, key: &str) -> Option<String> {
        self.get(key).and_then(|v| v.as_str()).map(|s| s.to_string())
    }
    pub fn get_f64(&self, key: &str) -> Option<f64> {
        self.get(key).and_then(|v| v.as_f64())
    }
    pub fn get_bool(&self, key: &str) -> Option<bool> {
        self.get(key).and_then(|v| v.as_bool())
    }
    pub fn get_array(&self, key: &str) -> Option<&[Json]> {
        self.get(key).and_then(|v| v.as_array())
    }

    pub fn parse(input: &str) -> Result<Json, String> {
        let mut parser = Parser {
            chars: input.chars().collect(),
            pos: 0,
        };
        let value = parser.read_value()?;
        parser.skip_ws_and_comments();
        if parser.pos < parser.chars.len() {
            return Err(format!(
                "JSON parse error: trailing characters at {}",
                parser.pos
            ));
        }
        Ok(value)
    }

    /// 对应 `JSON.stringify`（紧凑、无多余空格）。
    pub fn stringify(&self) -> String {
        let mut out = String::new();
        self.write_to(&mut out);
        out
    }

    fn write_to(&self, out: &mut String) {
        match self {
            Json::Null => out.push_str("null"),
            Json::Bool(true) => out.push_str("true"),
            Json::Bool(false) => out.push_str("false"),
            Json::Number(n) => {
                if n.is_nan() || n.is_infinite() {
                    out.push_str("null");
                } else {
                    out.push_str(&number_to_string(*n));
                }
            }
            Json::String(s) => write_string(s, out),
            Json::Array(items) => {
                out.push('[');
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    item.write_to(out);
                }
                out.push(']');
            }
            Json::Object(fields) => {
                out.push('{');
                for (i, (k, v)) in fields.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    write_string(k, out);
                    out.push(':');
                    v.write_to(out);
                }
                out.push('}');
            }
        }
    }
}

fn write_string(s: &str, out: &mut String) {
    out.push('"');
    for c in s.chars() {
        match c {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            '\u{08}' => out.push_str("\\b"),
            '\u{0c}' => out.push_str("\\f"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{:04x}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

struct Parser {
    chars: Vec<char>,
    pos: usize,
}

impl Parser {
    fn peek(&self) -> Option<char> {
        self.chars.get(self.pos).copied()
    }
    fn peek2(&self) -> Option<char> {
        self.chars.get(self.pos + 1).copied()
    }
    fn next(&mut self) -> Option<char> {
        let c = self.peek();
        if c.is_some() {
            self.pos += 1;
        }
        c
    }
    fn at_end(&self) -> bool {
        self.pos >= self.chars.len()
    }
    fn next_string(&mut self, n: usize) -> String {
        let end = (self.pos + n).min(self.chars.len());
        let s: String = self.chars[self.pos..end].iter().collect();
        self.pos = end;
        s
    }
    fn peek_string(&self, n: usize) -> String {
        let end = (self.pos + n).min(self.chars.len());
        self.chars[self.pos..end].iter().collect()
    }
    fn skip_ws(&mut self) {
        while let Some(c) = self.peek() {
            if c.is_whitespace() {
                self.pos += 1;
            } else {
                break;
            }
        }
    }
    fn skip_comment(&mut self) {
        if self.peek() == Some('/') && self.peek2() == Some('/') {
            self.pos += 2;
            while let Some(c) = self.next() {
                if c == '\n' {
                    break;
                }
            }
        }
        if self.peek() == Some('/') && self.peek2() == Some('*') {
            self.pos += 2;
            while !self.at_end() {
                if self.peek() == Some('*') && self.peek2() == Some('/') {
                    self.pos += 2;
                    break;
                }
                self.pos += 1;
            }
        }
    }
    fn skip_ws_and_comments(&mut self) {
        loop {
            let start = self.pos;
            self.skip_ws();
            self.skip_comment();
            if self.pos == start {
                break;
            }
        }
    }
    fn error<T>(&self, msg: &str) -> Result<T, String> {
        Err(format!("JSON parse error at {}: {}", self.pos, msg))
    }

    fn read_value(&mut self) -> Result<Json, String> {
        self.skip_ws_and_comments();
        let c = match self.peek() {
            Some(c) => c,
            None => return self.error("unexpected end of input"),
        };
        if c.is_ascii_digit() {
            return self.read_number();
        }
        match c {
            '"' => self.read_string().map(Json::String),
            '[' => self.read_array(),
            '{' => self.read_object(),
            't' => {
                if self.next_string(4) == "true" {
                    Ok(Json::Bool(true))
                } else {
                    self.error("Expected 'true'")
                }
            }
            'f' => {
                if self.next_string(5) == "false" {
                    Ok(Json::Bool(false))
                } else {
                    self.error("Expected 'false'")
                }
            }
            'n' => {
                if self.next_string(4) == "null" {
                    Ok(Json::Null)
                } else {
                    self.error("Expected 'null'")
                }
            }
            '-' => {
                if self.peek_string(9) == "-Infinity" {
                    self.pos += 9;
                    Ok(Json::Number(f64::NEG_INFINITY))
                } else {
                    self.read_number()
                }
            }
            'I' => {
                if self.next_string(8) == "Infinity" {
                    Ok(Json::Number(f64::INFINITY))
                } else {
                    self.error("Expected 'Infinity'")
                }
            }
            'N' => {
                if self.next_string(3) == "NaN" {
                    Ok(Json::Number(f64::NAN))
                } else {
                    self.error("Expected 'NaN'")
                }
            }
            _ => self.error(&format!("Bad character: {c}")),
        }
    }

    fn read_array(&mut self) -> Result<Json, String> {
        let mut items = Vec::new();
        self.pos += 1; // [
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some(']') {
                break;
            }
            items.push(self.read_value()?);
            self.skip_ws_and_comments();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some(']') => break,
                _ => return self.error("Bad array syntax"),
            }
        }
        self.pos += 1; // ]
        Ok(Json::Array(items))
    }

    fn read_object(&mut self) -> Result<Json, String> {
        let mut fields: Vec<(String, Json)> = Vec::new();
        self.pos += 1; // {
        loop {
            self.skip_ws_and_comments();
            if self.peek() == Some('}') {
                break;
            }
            if self.peek() != Some('"') {
                return self.error("Bad object syntax");
            }
            let key = self.read_string()?;
            self.skip_ws_and_comments();
            if self.next() != Some(':') {
                return self.error("Bad object syntax");
            }
            self.skip_ws_and_comments();
            let value = self.read_value()?;
            if let Some((_, slot)) = fields.iter_mut().find(|(k, _)| *k == key) {
                *slot = value;
            } else {
                fields.push((key, value));
            }
            self.skip_ws_and_comments();
            match self.peek() {
                Some(',') => {
                    self.pos += 1;
                }
                Some('}') => break,
                _ => return self.error("Bad object syntax"),
            }
        }
        self.pos += 1; // }
        Ok(Json::Object(fields))
    }

    fn read_number(&mut self) -> Result<Json, String> {
        let mut s = String::new();
        if self.peek() == Some('0') && self.peek2() == Some('x') {
            s.push_str(&self.next_string(2));
            s.push_str(&self.read_hex_digits());
            let v = u64::from_str_radix(s.trim_start_matches("0x"), 16)
                .map(|v| v as f64)
                .unwrap_or(f64::NAN);
            return Ok(Json::Number(v));
        }
        if self.peek() == Some('-') {
            s.push('-');
            self.pos += 1;
        }
        s.push_str(&self.read_digits());
        if s.is_empty() || s == "-" {
            return self.error("At least one digit expected");
        }
        if self.peek() == Some('.') {
            s.push('.');
            self.pos += 1;
            s.push_str(&self.read_digits());
        }
        if matches!(self.peek(), Some('e') | Some('E')) {
            s.push(self.next().unwrap());
            if matches!(self.peek(), Some('+') | Some('-')) {
                s.push(self.next().unwrap());
            }
            s.push_str(&self.read_digits());
        }
        let v: f64 = s.parse().unwrap_or(f64::NAN);
        Ok(Json::Number(v))
    }

    fn read_digits(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.next() {
            if c.is_ascii_digit() {
                s.push(c);
            } else {
                self.pos -= 1;
                break;
            }
        }
        s
    }

    fn read_hex_digits(&mut self) -> String {
        let mut s = String::new();
        while let Some(c) = self.peek() {
            if c.is_ascii_hexdigit() {
                s.push(c);
                self.pos += 1;
            } else {
                break;
            }
        }
        s
    }

    fn read_string(&mut self) -> Result<String, String> {
        self.pos += 1; // opening quote
        let mut out = String::new();
        loop {
            let c = match self.next() {
                Some(c) => c,
                None => return self.error("unterminated string"),
            };
            if c == '"' {
                break;
            }
            if c == '\\' {
                let esc = match self.next() {
                    Some(c) => c,
                    None => return self.error("unterminated escape"),
                };
                match esc {
                    'b' => out.push('\u{08}'),
                    'f' => out.push('\u{0c}'),
                    'n' => out.push('\n'),
                    'r' => out.push('\r'),
                    't' => out.push('\t'),
                    'u' => {
                        let hex = self.next_string(4);
                        let code = u32::from_str_radix(&hex, 16).unwrap_or(0xFFFD);
                        if let Some(ch) = char::from_u32(code) {
                            out.push(ch);
                        }
                    }
                    other => out.push(other),
                }
            } else {
                out.push(c);
            }
        }
        Ok(out)
    }
}

impl From<&Json> for crate::value::Value {
    fn from(j: &Json) -> Self {
        match j {
            Json::Null => crate::value::Value::Null,
            Json::Bool(b) => crate::value::Value::Bool(*b),
            Json::Number(n) => crate::value::Value::Number(*n),
            Json::String(s) => crate::value::Value::String(s.clone()),
            Json::Array(a) => {
                crate::value::Value::Array(a.iter().map(crate::value::Value::from).collect())
            }
            Json::Object(_) => crate::value::Value::Null,
        }
    }
}

impl From<&crate::value::Value> for Json {
    fn from(v: &crate::value::Value) -> Self {
        use crate::value::Value;
        match v {
            Value::Null => Json::Null,
            Value::Bool(b) => Json::Bool(*b),
            Value::Number(n) => Json::Number(*n),
            Value::String(s) => Json::String(s.clone()),
            Value::Array(a) => Json::Array(a.iter().map(Json::from).collect()),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_scratch_json_with_comments_and_special_numbers() {
        let j = Json::parse("// c\n{\"a\": 0x10, /*x*/ \"b\": [true, false, null, Infinity, -Infinity, NaN], \"s\": \"x\\u4e2d\\n\"}").unwrap();
        assert_eq!(j.get("a").unwrap().as_f64(), Some(16.0));
        let arr = j.get("b").unwrap().as_array().unwrap();
        assert_eq!(arr.len(), 6);
        assert!(arr[3].as_f64().unwrap().is_infinite());
        assert!(arr[5].as_f64().unwrap().is_nan());
        assert_eq!(j.get("s").unwrap().as_str(), Some("x中\n".to_string()).as_deref());
    }

    #[test]
    fn stringify_roundtrip() {
        let j = Json::parse(r#"{"a":[1,"x",true,null],"b":{"c":2.5}}"#).unwrap();
        let s = j.stringify();
        let j2 = Json::parse(&s).unwrap();
        assert_eq!(j, j2);
    }
}
