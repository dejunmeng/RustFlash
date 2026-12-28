//! Scratch/AS3 动态值模型及原版类型转换/比较规则。

use std::cmp::Ordering;

#[derive(Clone, Debug)]
pub enum Value {
    Number(f64),
    String(String),
    Bool(bool),
    /// 仅用于内部把列表快照当值传递（列表本身由 ListData 持有）。
    Array(Vec<Value>),
    Null,
}

impl Default for Value {
    fn default() -> Self {
        Value::Number(0.0)
    }
}

impl PartialEq for Value {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            (Value::Null, Value::Null) => true,
            (Value::Array(a), Value::Array(b)) => a == b,
            _ => false,
        }
    }
}

impl Value {
    pub fn from_i32(n: i32) -> Self {
        Value::Number(n as f64)
    }
    pub fn from_f64(n: f64) -> Self {
        Value::Number(n)
    }
    pub fn from_str(s: impl Into<String>) -> Self {
        Value::String(s.into())
    }

    pub fn is_number(&self) -> bool {
        matches!(self, Value::Number(_))
    }
    pub fn is_string(&self) -> bool {
        matches!(self, Value::String(_))
    }
    pub fn is_bool(&self) -> bool {
        matches!(self, Value::Bool(_))
    }

    /// AS3 `String(value)`（数值格式与 AVM2 一致：整数不带 `.0`，-0 为 "0"）。
    pub fn to_string_value(&self) -> String {
        match self {
            Value::String(s) => s.clone(),
            Value::Bool(true) => "true".to_string(),
            Value::Bool(false) => "false".to_string(),
            Value::Null => "null".to_string(),
            Value::Number(n) => number_to_string(*n),
            Value::Array(items) => items
                .iter()
                .map(|v| v.to_string_value())
                .collect::<Vec<_>>()
                .join(","),
        }
    }

    /// AS3 `Number(value)`。
    pub fn to_number(&self) -> f64 {
        match self {
            Value::Number(n) => *n,
            Value::Bool(true) => 1.0,
            Value::Bool(false) => 0.0,
            Value::Null => 0.0,
            Value::String(s) => string_to_number(s),
            Value::Array(items) => {
                if items.is_empty() {
                    0.0
                } else if items.len() == 1 {
                    items[0].to_number()
                } else {
                    f64::NAN
                }
            }
        }
    }

    /// 用于 `numarg`：NaN 归零。
    pub fn to_number_or_zero(&self) -> f64 {
        let n = self.to_number();
        if n.is_nan() {
            0.0
        } else {
            n
        }
    }

    /// AS3 `Boolean(value)`，但字符串按 Interpreter.boolarg 的特殊规则：
    /// `""`、`"0"`、大小写不敏感的 `"false"` 为假，其它非空字符串为真。
    pub fn to_bool(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::String(s) => {
                if s.is_empty() || s == "0" || s.eq_ignore_ascii_case("false") {
                    false
                } else {
                    true
                }
            }
            Value::Number(n) => *n != 0.0 && !n.is_nan(),
            Value::Null => false,
            Value::Array(a) => !a.is_empty(),
        }
    }

    /// AS3 `Boolean(value)` 的原生真值规则（区别于 `Interpreter.boolarg`
    /// 对字符串 `"0"`/`"false"` 的特殊处理）：非空字符串恒为真。
    pub fn is_truthy(&self) -> bool {
        match self {
            Value::Bool(b) => *b,
            Value::String(s) => !s.is_empty(),
            Value::Number(n) => *n != 0.0 && !n.is_nan(),
            Value::Null => false,
            Value::Array(_) => true,
        }
    }

    /// 原版 `arg` 中 `argValue` 可能为数字字符串/布尔等；`compare` 使用
    /// `asNumber`：字符串里只要没有数字字符就是 NaN（除非含有 0-9，之后
    /// 交给 `Number(...)` 解析，因此 "1a" -> Number("1a") = NaN）。
    pub fn compare(a: &Value, b: &Value) -> i32 {
        let na = as_number_for_compare(a);
        let nb = as_number_for_compare(b);
        if na.is_nan() || nb.is_nan() {
            let sa = a.to_string_value().to_lowercase();
            let sb = b.to_string_value().to_lowercase();
            return match sa.cmp(&sb) {
                Ordering::Less => -1,
                Ordering::Equal => 0,
                Ordering::Greater => 1,
            };
        }
        if na < nb {
            -1
        } else if na > nb {
            1
        } else {
            0
        }
    }

    pub fn equals(&self, other: &Value) -> bool {
        // AS3 `==` 语义用于列表 contains 的初筛：原始类型直接比较。
        match (self, other) {
            (Value::Number(a), Value::Number(b)) => a == b,
            (Value::String(a), Value::String(b)) => a == b,
            (Value::Bool(a), Value::Bool(b)) => a == b,
            _ => {
                if self.is_number() && other.is_string() {
                    self.to_number() == other.to_number()
                } else if self.is_string() && other.is_number() {
                    self.to_number() == other.to_number()
                } else {
                    self.to_string_value() == other.to_string_value()
                }
            }
        }
    }
}

fn as_number_for_compare(v: &Value) -> f64 {
    match v {
        Value::String(s) => {
            if !s.chars().any(|c| c.is_ascii_digit()) {
                f64::NAN
            } else {
                string_to_number(s)
            }
        }
        _ => v.to_number(),
    }
}

/// AS3/ECMAScript `Number(string)` 近似：修剪空白，空字符串为 0，
/// 支持十进制浮点、Infinity、0x 十六进制；解析失败返回 NaN。
pub fn string_to_number(s: &str) -> f64 {
    let t = s.trim();
    if t.is_empty() {
        return 0.0;
    }
    if t == "Infinity" || t == "+Infinity" {
        return f64::INFINITY;
    }
    if t == "-Infinity" {
        return f64::NEG_INFINITY;
    }
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        return u64::from_str_radix(hex, 16)
            .map(|v| v as f64)
            .unwrap_or(f64::NAN);
    }
    t.parse::<f64>().unwrap_or(f64::NAN)
}

/// 数值转字符串（对齐 AS3：整数值不带小数，NaN/Infinity 文字，-0 输出 "0"）。
pub fn number_to_string(n: f64) -> String {
    if n.is_nan() {
        return "NaN".to_string();
    }
    if n == f64::INFINITY {
        return "Infinity".to_string();
    }
    if n == f64::NEG_INFINITY {
        return "-Infinity".to_string();
    }
    if n == 0.0 {
        return "0".to_string();
    }
    if n.fract() == 0.0 && n.abs() < 1e15 {
        return format!("{}", n as i64);
    }
    // AS3 使用 15 位有效数字左右的算法；Rust 默认最短表示与 JS 接近。
    let s = format!("{}", n);
    if s.ends_with(".0") {
        s[..s.len() - 2].to_string()
    } else {
        s
    }
}

impl From<&str> for Value {
    fn from(s: &str) -> Self {
        Value::String(s.to_string())
    }
}
impl From<String> for Value {
    fn from(s: String) -> Self {
        Value::String(s)
    }
}
impl From<f64> for Value {
    fn from(n: f64) -> Self {
        Value::Number(n)
    }
}
impl From<i32> for Value {
    fn from(n: i32) -> Self {
        Value::Number(n as f64)
    }
}
impl From<bool> for Value {
    fn from(b: bool) -> Self {
        Value::Bool(b)
    }
}
