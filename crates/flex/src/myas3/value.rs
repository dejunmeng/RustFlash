//! AS3 动态值模型：`myas3` 的 `linqas` / `data` / `rpc` 层以 `Object` / `Array` /
//! 原始类型为载体，Rust 侧统一用 [`Value`] 表示（对应 AS3 的 `*` / `Object`）。
//! `Record` 对应 AS3 动态对象（`{key: value}`），`Array` 对应 AS3 `Array`。

use std::collections::BTreeMap;
use std::fmt::Write as _;

#[derive(Clone, Debug, PartialEq)]
pub enum Value {
    Null,
    Bool(bool),
    Number(f64),
    Str(String),
    Array(Vec<Value>),
    Record(BTreeMap<String, Value>),
}

impl Value {
    pub fn null() -> Self {
        Value::Null
    }
    pub fn boolean(b: bool) -> Self {
        Value::Bool(b)
    }
    pub fn number(n: f64) -> Self {
        Value::Number(n)
    }
    pub fn int(n: i64) -> Self {
        Value::Number(n as f64)
    }
    pub fn string(s: impl Into<String>) -> Self {
        Value::Str(s.into())
    }
    pub fn array(items: Vec<Value>) -> Self {
        Value::Array(items)
    }
    pub fn record(entries: impl IntoIterator<Item = (&'static str, Value)>) -> Self {
        Value::Record(
            entries
                .into_iter()
                .map(|(k, v)| (k.to_string(), v))
                .collect(),
        )
    }

    /// AS3 `obj[prop]` 语义：记录查字段、数组按数字键查下标，缺失返回 `Null`
    /// （AS3 为 `undefined`，本移植统一用 `Null` 表示）。
    pub fn get_property(&self, prop: &str) -> Value {
        match self {
            Value::Record(map) => map.get(prop).cloned().unwrap_or(Value::Null),
            Value::Array(items) => prop
                .parse::<usize>()
                .ok()
                .and_then(|i| items.get(i))
                .cloned()
                .unwrap_or(Value::Null),
            _ => Value::Null,
        }
    }

    /// AS3 `obj[prop] = v` 语义：仅对 `Record` 生效。
    pub fn set_property(&mut self, prop: &str, value: Value) {
        if let Value::Record(map) = self {
            map.insert(prop.to_string(), value);
        }
    }

    pub fn is_null(&self) -> bool {
        matches!(self, Value::Null)
    }
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Null | Value::Bool(false) | Value::Number(0.0) => false,
            Value::Str(s) => !s.is_empty(),
            _ => true,
        }
    }
    /// AS3 `Number(x)` 转换：`Bool`→1/0、`Null`→0、字符串按十进制前缀解析。
    pub fn to_number(&self) -> f64 {
        match self {
            Value::Number(n) => *n,
            Value::Bool(b) => if *b { 1.0 } else { 0.0 },
            Value::Null => 0.0,
            Value::Str(s) => parse_number_prefix(s).unwrap_or(f64::NAN),
            _ => f64::NAN,
        }
    }
    pub fn as_number(&self) -> Option<f64> {
        if let Value::Number(n) = self {
            Some(*n)
        } else {
            None
        }
    }
    pub fn as_int(&self) -> Option<i64> {
        self.as_number().map(|n| n as i64)
    }
    pub fn as_str(&self) -> Option<&str> {
        if let Value::Str(s) = self {
            Some(s)
        } else {
            None
        }
    }
    pub fn as_bool(&self) -> Option<bool> {
        if let Value::Bool(b) = self {
            Some(*b)
        } else {
            None
        }
    }
    pub fn as_array(&self) -> Option<&[Value]> {
        if let Value::Array(items) = self {
            Some(items)
        } else {
            None
        }
    }
    pub fn as_array_mut(&mut self) -> Option<&mut Vec<Value>> {
        if let Value::Array(items) = self {
            Some(items)
        } else {
            None
        }
    }
    pub fn as_record(&self) -> Option<&BTreeMap<String, Value>> {
        if let Value::Record(map) = self {
            Some(map)
        } else {
            None
        }
    }
    pub fn as_record_mut(&mut self) -> Option<&mut BTreeMap<String, Value>> {
        if let Value::Record(map) = self {
            Some(map)
        } else {
            None
        }
    }
    /// 对应 AS3 `toString()`：数组 `[a,b,c]`、记录 `[object Object]`。
    pub fn display_string(&self) -> String {
        match self {
            Value::Null => "null".to_string(),
            Value::Bool(b) => b.to_string(),
            Value::Number(n) => {
                if n.fract() == 0.0 && n.is_finite() && n.abs() < 1e15 {
                    format!("{}", *n as i64)
                } else {
                    format!("{n}")
                }
            }
            Value::Str(s) => s.clone(),
            Value::Array(items) => {
                let mut out = String::from("[");
                for (i, item) in items.iter().enumerate() {
                    if i > 0 {
                        out.push(',');
                    }
                    let _ = write!(out, "{}", item.display_string());
                }
                out.push(']');
                out
            }
            Value::Record(_) => "[object Object]".to_string(),
        }
    }
}

/// 仿 AS3 `parseInt`：跳过空白、符号后取数字前缀，无数字返回 `None`。
pub fn parse_number_prefix(s: &str) -> Option<f64> {
    let bytes = s.as_bytes();
    let mut i = 0;
    while i < bytes.len() && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    let start = i;
    if i < bytes.len() && (bytes[i] == b'+' || bytes[i] == b'-') {
        i += 1;
    }
    let mut digits = 0;
    while i < bytes.len() && bytes[i].is_ascii_digit() {
        i += 1;
        digits += 1;
    }
    if digits == 0 {
        return None;
    }
    s[start..i].parse::<i64>().ok().map(|v| v as f64)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn property_access_and_conversions() {
        let mut v = Value::record([("name", Value::string("x")), ("n", Value::int(42))]);
        assert_eq!(v.get_property("name"), Value::string("x"));
        assert_eq!(v.get_property("missing"), Value::Null);
        v.set_property("extra", Value::boolean(true));
        assert_eq!(v.get_property("extra"), Value::boolean(true));
        assert_eq!(Value::Str("  -12abc".into()).to_number(), -12.0);
        assert!(Value::Str("abc".into()).to_number().is_nan());
        assert_eq!(Value::Bool(true).to_number(), 1.0);
        assert_eq!(Value::array(vec![Value::int(1), Value::int(2)]).display_string(), "[1,2]");
    }
}