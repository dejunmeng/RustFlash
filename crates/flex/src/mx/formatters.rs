//! mx.formatters.*：Flex 格式化器族。
//!
//! 对齐 Flex SDK `NumberFormatter` / `CurrencyFormatter` / `DateFormatter` /
//! `PhoneFormatter` / `ZipCodeFormatter` / `StringFormatter` 与 `NumberBase`：
//! - `Formatter` 统一约定：`format(value)` 成功返回格式化串并把 `error` 置空；
//!   失败返回空串并在 `error` 中给出错误消息（同 Flex `Formatter.error`）。
//! - `NumberFormatter`：`precision` 默认 -1（不改精度）、`rounding` 默认 `"none"`、
//!   `useThousandsSeparator` 默认 true、`useNegativeSign` 默认 true、
//!   `thousandsSeparatorTo` 默认 ","、`decimalSeparatorTo` 默认 "."、
//!   `decimalSeparatorFrom`/`thousandsSeparatorFrom` 默认 "." / ","。
//! - `CurrencyFormatter`：同上并带 `currencySymbol`（默认 "$"）与 `alignSymbol`
//!   （默认 `"left"`；可选 `"right"`）。
//! - `DateFormatter`：`formatString` 默认 `"MM/DD/YYYY"`（见 `date_controls::format_date`）。
//! - `PhoneFormatter`：`format_string` 默认 `"(###) ###-####"`。
//! - `ZipCodeFormatter`：`format_string` 默认 `"#####"`。
//! - `StringFormatter`：模式串 `#`/`A`/`X` 分别代表数字/字母/任意字符。

use crate::mx::controls::date_controls::{format_date, CalendarDate};

/// 数字舍入方式（对应 `NumberBaseRoundType`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Rounding {
    None,
    Up,
    Down,
    Nearest,
}

impl Rounding {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "up" => Rounding::Up,
            "down" => Rounding::Down,
            "nearest" => Rounding::Nearest,
            _ => Rounding::None,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            Rounding::None => "none",
            Rounding::Up => "up",
            Rounding::Down => "down",
            Rounding::Nearest => "nearest",
        }
    }
}

/// 数字格式化公共算法（对应 `NumberBase`）。
#[derive(Clone, Debug)]
pub struct NumberBase {
    pub decimal_separator_from: String,
    pub thousands_separator_from: String,
    pub decimal_separator_to: String,
    pub thousands_separator_to: String,
    pub is_valid: bool,
}

impl Default for NumberBase {
    fn default() -> Self {
        Self::new(".", ",", ".", ",")
    }
}

impl NumberBase {
    pub fn new(df: &str, tf: &str, dt: &str, tt: &str) -> Self {
        Self {
            decimal_separator_from: df.to_string(),
            thousands_separator_from: tf.to_string(),
            decimal_separator_to: dt.to_string(),
            thousands_separator_to: tt.to_string(),
            is_valid: true,
        }
    }

    /// 解析外部串为 f64（去掉千分位、替换小数点）。
    pub fn parse_number_string(&self, s: &str) -> Option<f64> {
        let mut s = s.trim().to_string();
        if self.thousands_separator_from != self.decimal_separator_from {
            s = s.replace(&self.thousands_separator_from, "");
        }
        if self.decimal_separator_from != "." {
            s = s.replace(&self.decimal_separator_from, ".");
        }
        // 去掉货币符号等非数字字符。
        let cleaned: String = s
            .chars()
            .filter(|c| c.is_ascii_digit() || *c == '.' || *c == '-' || *c == '+' || *c == 'e' || *c == 'E')
            .collect();
        cleaned.parse::<f64>().ok()
    }

    /// `formatThousands`：给整数部分加千分位。
    pub fn format_thousands(&self, value: &str) -> String {
        let v: f64 = value.parse().unwrap_or(0.0);
        let neg = v < 0.0;
        let num = format!("{}", v.abs());
        let int_part = num.split('.').next().unwrap_or("0");
        let bytes = int_part.as_bytes();
        let mut out = String::new();
        for (i, ch) in bytes.iter().enumerate() {
            if i > 0 && (bytes.len() - i) % 3 == 0 {
                out.push_str(&self.thousands_separator_to);
            }
            out.push(*ch as char);
        }
        if let Some((_, frac)) = num.split_once('.') {
            out.push_str(&self.decimal_separator_to);
            out.push_str(frac);
        }
        if neg {
            format!("-{out}")
        } else {
            out
        }
    }

    /// `formatPrecision`：按 precision 补齐/截断小数位（-1 不改）。
    pub fn format_precision(&self, value: &str, precision: i32) -> String {
        if precision == -1 {
            return value.to_string();
        }
        let mut parts = value.splitn(2, &self.decimal_separator_to);
        let mut int_part = parts.next().unwrap_or("").to_string();
        if int_part.is_empty() {
            int_part = "0".to_string();
        }
        if precision > 0 {
            let dec = parts.next().unwrap_or("");
            let mut frac = dec.to_string();
            while frac.len() < precision as usize {
                frac.push('0');
            }
            frac.truncate(precision as usize);
            format!("{int_part}{}{frac}", self.decimal_separator_to)
        } else {
            int_part
        }
    }

    /// `formatNegative`：负号或括号。
    pub fn format_negative(&self, value: &str, use_sign: bool) -> String {
        if use_sign {
            if value.starts_with('-') {
                value.to_string()
            } else {
                format!("-{value}")
            }
        } else {
            let v = value.strip_prefix('-').unwrap_or(value);
            format!("({v})")
        }
    }

    /// 按舍入方式与精度处理（对应 `formatRoundingWithPrecision`）。
    pub fn format_rounding_with_precision(&self, value: &str, rounding: Rounding, precision: i32) -> String {
        let v: f64 = value.parse().unwrap_or(0.0);
        if rounding == Rounding::None && precision == -1 {
            return value.to_string();
        }
        let p = if precision < 0 { 0 } else { precision };
        if rounding == Rounding::None {
            return value.to_string();
        }
        let scale = 10f64.powi(p);
        let shifted = v * scale;
        // 规避浮点误差（同 Flex 的 Number(v.toString())）。
        let shifted: f64 = format!("{shifted}").parse().unwrap_or(shifted);
        let rounded = match rounding {
            Rounding::Up => shifted.ceil(),
            Rounding::Down => shifted.floor(),
            Rounding::Nearest => shifted.round(),
            Rounding::None => shifted,
        };
        format!("{}", rounded / scale)
    }
}

/// `mx.formatters.NumberFormatter`。
#[derive(Clone, Debug)]
pub struct NumberFormatter {
    pub precision: i32,
    pub rounding: Rounding,
    pub decimal_separator_from: String,
    pub thousands_separator_from: String,
    pub decimal_separator_to: String,
    pub thousands_separator_to: String,
    pub use_negative_sign: bool,
    pub use_thousands_separator: bool,
    /// 最近一次 `format` 的错误消息（None 表示成功）。
    pub error: Option<String>,
}

impl Default for NumberFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl NumberFormatter {
    pub fn new() -> Self {
        Self {
            precision: -1,
            rounding: Rounding::None,
            decimal_separator_from: ".".to_string(),
            thousands_separator_from: ",".to_string(),
            decimal_separator_to: ".".to_string(),
            thousands_separator_to: ",".to_string(),
            use_negative_sign: true,
            use_thousands_separator: true,
            error: None,
        }
    }
    pub fn with_precision(mut self, p: i32) -> Self {
        self.precision = p;
        self
    }
    pub fn with_rounding(mut self, r: Rounding) -> Self {
        self.rounding = r;
        self
    }

    /// `format(value)`：失败返回空串并设置 `error`。
    pub fn format(&mut self, value: &str) -> String {
        self.error = None;
        if self.use_thousands_separator
            && (self.decimal_separator_from == self.thousands_separator_from
                || self.decimal_separator_to == self.thousands_separator_to)
        {
            self.error = Some("Invalid format".to_string());
            return String::new();
        }
        let nb = self.base();
        let num = match nb.parse_number_string(value) {
            Some(v) if v.is_finite() => v,
            _ => {
                self.error = Some("Invalid value".to_string());
                return String::new();
            }
        };
        let mut is_negative = num < 0.0;
        let mut num_str = format!("{}", num.abs());
        // 去掉可能的科学计数法尾数（按 f64 常规表示处理）。
        if num_str.contains('e') || num_str.contains('E') {
            num_str = format!("{:.10}", num.abs());
            while num_str.ends_with('0') {
                num_str.pop();
            }
            if num_str.ends_with('.') {
                num_str.pop();
            }
        }
        let frac_len = num_str
            .split_once('.')
            .map(|(_, f)| f.len())
            .unwrap_or(0) as i32;
        if self.precision < frac_len && self.rounding != Rounding::None {
            num_str = nb.format_rounding_with_precision(&num_str, self.rounding, self.precision);
        }
        let abs_val: f64 = num_str.parse().unwrap_or(num);
        if abs_val >= 1.0 || abs_val == 0.0 {
            let mut parts = num_str.splitn(2, '.');
            let front_raw = parts.next().unwrap_or("0");
            let frac = parts.next();
            let front = if self.use_thousands_separator {
                nb.format_thousands(front_raw)
            } else {
                front_raw.to_string()
            };
            num_str = match frac {
                Some(f) if !f.is_empty() => {
                    format!("{front}{}{f}", self.decimal_separator_to)
                }
                _ => front,
            };
        } else if abs_val > 0.0 {
            let (_, frac) = num_str.split_once('.').unwrap_or(("", ""));
            num_str = format!("{}{frac}", self.decimal_separator_to);
        }
        num_str = nb.format_precision(&num_str, self.precision);
        // 结果为 0 时不显示负号。
        if num_str.parse::<f64>().map(|v| v == 0.0).unwrap_or(false) {
            is_negative = false;
        }
        if is_negative {
            num_str = nb.format_negative(&num_str, self.use_negative_sign);
        }
        if !nb.is_valid {
            self.error = Some("Invalid format".to_string());
            return String::new();
        }
        num_str
    }

    fn base(&self) -> NumberBase {
        NumberBase::new(
            &self.decimal_separator_from,
            &self.thousands_separator_from,
            &self.decimal_separator_to,
            &self.thousands_separator_to,
        )
    }
}

/// `mx.formatters.CurrencyFormatter`。
#[derive(Clone, Debug)]
pub struct CurrencyFormatter {
    pub precision: i32,
    pub rounding: Rounding,
    pub decimal_separator_from: String,
    pub thousands_separator_from: String,
    pub decimal_separator_to: String,
    pub thousands_separator_to: String,
    pub use_negative_sign: bool,
    pub use_thousands_separator: bool,
    /// 货币符号（默认 "$"）。
    pub currency_symbol: String,
    /// 符号对齐："left"（默认）或 "right"。
    pub align_symbol: String,
    pub error: Option<String>,
}

impl Default for CurrencyFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl CurrencyFormatter {
    pub fn new() -> Self {
        Self {
            precision: -1,
            rounding: Rounding::None,
            decimal_separator_from: ".".to_string(),
            thousands_separator_from: ",".to_string(),
            decimal_separator_to: ".".to_string(),
            thousands_separator_to: ",".to_string(),
            use_negative_sign: true,
            use_thousands_separator: true,
            currency_symbol: "$".to_string(),
            align_symbol: "left".to_string(),
            error: None,
        }
    }
    pub fn with_symbol(mut self, symbol: impl Into<String>) -> Self {
        self.currency_symbol = symbol.into();
        self
    }

    pub fn format(&mut self, value: &str) -> String {
        let mut nf = NumberFormatter {
            precision: self.precision,
            rounding: self.rounding,
            decimal_separator_from: self.decimal_separator_from.clone(),
            thousands_separator_from: self.thousands_separator_from.clone(),
            decimal_separator_to: self.decimal_separator_to.clone(),
            thousands_separator_to: self.thousands_separator_to.clone(),
            use_negative_sign: self.use_negative_sign,
            use_thousands_separator: self.use_thousands_separator,
            error: None,
        };
        let out = nf.format(value);
        self.error = nf.error.clone();
        if out.is_empty() {
            return out;
        }
        let (neg, core) = if let Some(rest) = out.strip_prefix('-') {
            (true, rest.to_string())
        } else if out.starts_with('(') && out.ends_with(')') {
            (true, out[1..out.len() - 1].to_string())
        } else {
            (false, out)
        };
        let signed = if neg {
            if self.use_negative_sign {
                format!("-{}", core)
            } else {
                format!("({core})")
            }
        } else {
            core
        };
        // 对齐 Flex CurrencyFormatter：
        // align=left 时负数格式为 "-$1,234.50"（符号在货币符号前）；
        // align=right 时括号负数格式为 "1,234.50$)"? 实际为 "(1,234.50$)"。
        match self.align_symbol.as_str() {
            "left" => {
                if neg && self.use_negative_sign {
                    let base = signed.trim_start_matches('-');
                    format!("-{}{}", self.currency_symbol, base)
                } else if neg {
                    let base = signed.trim_start_matches('(').trim_end_matches(')');
                    format!("({}{})", self.currency_symbol, base)
                } else {
                    format!("{}{}", self.currency_symbol, signed)
                }
            }
            "right" => {
                if neg && !self.use_negative_sign {
                    let base = signed.trim_start_matches('(').trim_end_matches(')');
                    format!("({}{})", base, self.currency_symbol)
                } else {
                    format!("{}{}", signed, self.currency_symbol)
                }
            }
            _ => {
                self.error = Some("Invalid format".to_string());
                String::new()
            }
        }
    }
}

/// `mx.formatters.DateFormatter`。
#[derive(Clone, Debug)]
pub struct DateFormatter {
    pub format_string: String,
    pub error: Option<String>,
}

impl Default for DateFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl DateFormatter {
    pub fn new() -> Self {
        Self {
            format_string: "MM/DD/YYYY".to_string(),
            error: None,
        }
    }
    pub fn with_format(mut self, fmt: impl Into<String>) -> Self {
        self.format_string = fmt.into();
        self
    }
    /// 格式化；无效输入返回空串并设置 `error`。
    pub fn format(&mut self, date: Option<CalendarDate>) -> String {
        self.error = None;
        match date {
            Some(d) => format_date(d, &self.format_string),
            None => {
                self.error = Some("Invalid value".to_string());
                String::new()
            }
        }
    }
}

/// `mx.formatters.PhoneFormatter`。
#[derive(Clone, Debug)]
pub struct PhoneFormatter {
    /// 默认 "(###) ###-####"。
    pub format_string: String,
    /// 区号（若设置则使用 `area_code_format`）。
    pub area_code: String,
    pub area_code_format: String,
    pub valid_pattern_chars: String,
    pub error: Option<String>,
}

impl Default for PhoneFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl PhoneFormatter {
    pub fn new() -> Self {
        Self {
            format_string: "(###) ###-####".to_string(),
            area_code: String::new(),
            area_code_format: "(###) ".to_string(),
            valid_pattern_chars: "0123456789 #()-.".to_string(),
            error: None,
        }
    }
    pub fn with_format(mut self, fmt: impl Into<String>) -> Self {
        self.format_string = fmt.into();
        self
    }
    /// 对齐 Flex `PhoneFormatter.format`：输入长度必须等于格式串中 `#` 的数量，
    /// 格式串字符必须是 `#` 或 `validPatternChars` 之一。
    pub fn format(&mut self, value: &str) -> String {
        self.error = None;
        if value.is_empty() || !value.chars().all(|c| c.is_ascii_digit()) {
            self.error = Some("Invalid value".to_string());
            return String::new();
        }
        let mut f_str_len = 0usize;
        for ch in self.format_string.chars() {
            if ch == '#' {
                f_str_len += 1;
            } else if !self.valid_pattern_chars.contains(ch) {
                self.error = Some("Invalid format".to_string());
                return String::new();
            }
        }
        if value.chars().count() != f_str_len {
            self.error = Some("Invalid value".to_string());
            return String::new();
        }
        let mut f_str = self.format_string.clone();
        let mut val = value.to_string();
        // 区号拼接（格式串含 7 个 # 且 areaCode 为 3 位）。
        let area_digits = self.area_code.chars().filter(|c| c.is_ascii_digit()).count();
        if f_str_len == 7 && area_digits == 3 {
            let ac_format_digits = self.area_code_format.chars().filter(|c| *c == '#').count();
            if ac_format_digits == 3 {
                f_str = format!("{}{}", self.area_code_format, f_str);
                val = format!("{}{}", self.area_code, val);
            }
        }
        self.apply_pattern(&val, &f_str)
    }
    fn apply_pattern(&self, digits: &str, pattern: &str) -> String {
        let mut out = String::new();
        let mut di = 0;
        let dl: Vec<char> = digits.chars().collect();
        for ch in pattern.chars() {
            if ch == '#' {
                if di < dl.len() {
                    out.push(dl[di]);
                    di += 1;
                } else {
                    break;
                }
            } else {
                out.push(ch);
            }
        }
        out
    }
}

/// `mx.formatters.ZipCodeFormatter`。
#[derive(Clone, Debug)]
pub struct ZipCodeFormatter {
    /// 默认 "#####"（也支持 "#####-####"、"##### ####"）。
    pub format_string: String,
    pub error: Option<String>,
}

impl Default for ZipCodeFormatter {
    fn default() -> Self {
        Self::new()
    }
}

impl ZipCodeFormatter {
    pub fn new() -> Self {
        Self {
            format_string: "#####".to_string(),
            error: None,
        }
    }
    /// 对齐 Flex `ZipCodeFormatter.format`：输入长度仅接受 5 或 9（`### ###` 为 6）。
    pub fn format(&mut self, value: &str) -> String {
        self.error = None;
        let chars_in: Vec<char> = value.chars().collect();
        let u_len = chars_in.len();
        let f_len = match self.format_string.as_str() {
            "#####-####" | "##### ####" => {
                if u_len != 5 && u_len != 9 {
                    self.error = Some("Invalid value".to_string());
                    return String::new();
                }
                9
            }
            "#####" => {
                if u_len != 5 && u_len != 9 {
                    self.error = Some("Invalid value".to_string());
                    return String::new();
                }
                5
            }
            "### ###" | "###-###" => {
                if u_len != 6 {
                    self.error = Some("Invalid value".to_string());
                    return String::new();
                }
                6
            }
            _ => {
                self.error = Some("Invalid format".to_string());
                return String::new();
            }
        };
        if f_len == 6 {
            if !chars_in
                .iter()
                .all(|c| c.is_ascii_uppercase() || c.is_ascii_digit())
            {
                self.error = Some("Invalid value".to_string());
                return String::new();
            }
        } else if !chars_in.iter().all(|c| c.is_ascii_digit()) {
            self.error = Some("Invalid value".to_string());
            return String::new();
        }
        let mut chars = chars_in;
        if f_len == 9 && u_len == 5 {
            chars.extend("0000".chars());
        }
        if f_len == 5 && u_len == 9 {
            chars.truncate(5);
        }
        let mut out = String::new();
        let mut i = 0;
        for p in self.format_string.chars() {
            if p == '#' {
                out.push(chars[i]);
                i += 1;
            } else {
                out.push(p);
            }
        }
        out
    }
}

/// `mx.formatters.StringFormatter`：Flex 内部使用的令牌式格式化器。
///
/// 对齐 Flex `StringFormatter`：构造时传入 `format` 与 `tokens`（逗号分隔的
/// 令牌字符，如 `"A,#"`），`format_value(value, extract)` 按令牌在 `format`
/// 中的首尾位置切分，插入由 `extract` 提取的内容，其余部分保留字面量。
/// 例如 `format = "###-AA"`、`tokens = "#,A"` 时，令牌区间为 `#`(0..3) 与
/// `A`(4..6)，`format_value("123AB", ...)` 得到 `"123-AB"`。
#[derive(Clone, Debug)]
pub struct StringFormatter {
    pub format: String,
    pub tokens: Vec<char>,
}

/// 令牌区间（对应 Flex 的 `{ token, begin, end }`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TokenInfo {
    pub token: char,
    pub begin: usize,
    pub end: usize,
}

impl StringFormatter {
    pub fn new(format: impl Into<String>, tokens: impl Into<String>) -> Self {
        let tokens = tokens
            .into()
            .split(',')
            .filter_map(|s| s.trim().chars().next())
            .collect();
        Self {
            format: format.into(),
            tokens,
        }
    }

    /// `formatPattern`：计算各令牌在格式串中的首尾区间，按出现顺序排序。
    pub fn pattern_info(&self) -> Vec<TokenInfo> {
        let chars: Vec<char> = self.format.chars().collect();
        let mut infos: Vec<TokenInfo> = Vec::new();
        for t in &self.tokens {
            let begin = chars.iter().position(|c| c == t);
            if let Some(b) = begin {
                let last = chars.iter().rposition(|c| c == t).unwrap_or(b);
                infos.push(TokenInfo { token: *t, begin: b, end: last + 1 });
            }
        }
        infos.sort_by_key(|i| i.begin);
        infos
    }

    /// `formatValue`：按令牌区间调用 `extract` 生成结果串。
    pub fn format_value<F>(&self, value: &str, extract: F) -> String
    where
        F: Fn(&str, TokenInfo) -> String,
    {
        let chars: Vec<char> = self.format.chars().collect();
        let infos = self.pattern_info();
        if infos.is_empty() {
            return self.format.clone();
        }
        let slice = |a: usize, b: usize| -> String { chars[a.min(chars.len())..b.min(chars.len())].iter().collect() };
        let mut out = slice(0, infos[0].begin);
        out.push_str(&extract(value, infos[0]));
        let mut last = infos[0];
        for info in infos.iter().skip(1) {
            out.push_str(&slice(last.end, info.begin));
            out.push_str(&extract(value, *info));
            last = *info;
        }
        if last.end > 0 && last.end != chars.len() {
            out.push_str(&slice(last.end, chars.len()));
        }
        out
    }

    /// 按 `#`（数字）、`A`（字母）、`X`（任意）提取对应区间字符的便捷实现。
    pub fn format(&self, value: &str) -> String {
        let chars: Vec<char> = value.chars().collect();
        self.format_value(value, |_, info| {
            let len = info.end - info.begin;
            let picked: String = match info.token {
                '#' => chars
                    .iter()
                    .filter(|c| c.is_ascii_digit())
                    .take(len)
                    .collect(),
                'A' => chars
                    .iter()
                    .filter(|c| c.is_ascii_alphabetic())
                    .take(len)
                    .collect(),
                _ => chars.iter().take(len).collect(),
            };
            picked
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_formatter_matches_flex() {
        let mut nf = NumberFormatter::new();
        assert_eq!(nf.format("1234567.891"), "1,234,567.891");
        nf.precision = 2;
        nf.rounding = Rounding::Nearest;
        assert_eq!(nf.format("1234567.891"), "1,234,567.89");
        nf.rounding = Rounding::Up;
        assert_eq!(nf.format("1234.561"), "1,234.57");
        nf.rounding = Rounding::Down;
        assert_eq!(nf.format("1234.569"), "1,234.56");
        // 负数：使用负号。
        nf.precision = 0;
        nf.rounding = Rounding::None;
        assert_eq!(nf.format("-1234.5"), "-1,234");
        nf.use_negative_sign = false;
        assert_eq!(nf.format("-1234"), "(1,234)");
        // 关闭千分位。
        let mut plain = NumberFormatter::new();
        plain.use_thousands_separator = false;
        assert_eq!(plain.format("1234567"), "1234567");
        // 非法值 → 空串 + error。
        let mut bad = NumberFormatter::new();
        assert_eq!(bad.format("abc"), "");
        assert!(bad.error.is_some());
    }

    #[test]
    fn number_formatter_zero_and_small_values() {
        let mut nf = NumberFormatter::new();
        assert_eq!(nf.format("-0.0"), "0");
        nf.precision = 2;
        assert_eq!(nf.format("0.5"), "0.50");
        nf.precision = -1;
        // Flex 在 precision = -1 时不做补零：0.5 → ".5"；precision >= 1 时补前导 0。
        assert_eq!(nf.format("0.5"), ".5");
        nf.precision = 2;
        assert_eq!(nf.format("0.5"), "0.50");
        nf.precision = 0;
        assert_eq!(nf.format("0.5"), "0");
    }

    #[test]
    fn currency_formatter_symbols() {
        let mut cf = CurrencyFormatter::new().with_symbol("$");
        cf.precision = 2;
        assert_eq!(cf.format("1234.5"), "$1,234.50");
        cf.align_symbol = "right".to_string();
        assert_eq!(cf.format("12"), "12.00$");
        cf.precision = -1;
        assert_eq!(cf.format("12"), "12$");
        cf.align_symbol = "left".to_string();
        assert_eq!(cf.format("-5"), "-$5");
        cf.precision = 0;
        assert_eq!(cf.format("-5.4"), "-$5");
        cf.use_negative_sign = false;
        assert_eq!(cf.format("-5"), "($5)");
        cf.use_negative_sign = true;
        cf.align_symbol = "right".to_string();
        cf.use_negative_sign = false;
        assert_eq!(cf.format("-5"), "(5$)");
    }

    #[test]
    fn date_phone_zip_string_formatters() {
        let d = CalendarDate::new(2024, 11, 25);
        let mut df = DateFormatter::new();
        assert_eq!(df.format(Some(d)), "12/25/2024");
        assert_eq!(df.format(None), "");
        assert!(df.error.is_some());

        let mut pf = PhoneFormatter::new();
        assert_eq!(pf.format("1234567890"), "(123) 456-7890");
        // 长度必须等于格式串中 # 的数量（10），否则报错。
        assert_eq!(pf.format("12345"), "");
        assert!(pf.error.is_some());
        pf.format_string = "(###-####)".to_string();
        assert_eq!(pf.format("1234567"), "(123-4567)");

        let mut zf = ZipCodeFormatter::new();
        assert_eq!(zf.format("123456789"), "12345");
        assert_eq!(zf.format("12345"), "12345");
        zf.format_string = "#####-####".to_string();
        assert_eq!(zf.format("12345"), "12345-0000");
        assert_eq!(zf.format("123456789"), "12345-6789");
        assert_eq!(zf.format("1234"), "");
        assert!(zf.error.is_some());

        // mx.formatters.StringFormatter 为令牌式内部类。
        let sf = StringFormatter::new("###-AA", "#,A");
        assert_eq!(
            sf.pattern_info(),
            vec![
                TokenInfo { token: '#', begin: 0, end: 3 },
                TokenInfo { token: 'A', begin: 4, end: 6 },
            ]
        );
        let out = sf.format_value("123-AB", |v, info| {
            let raw: String = v.chars().skip(info.begin).take(info.end - info.begin).collect();
            raw
        });
        assert_eq!(out, "123-AB");
        assert_eq!(sf.format("123AB"), "123-AB");
        // 同一令牌字符跨多个位置时只形成单个令牌区间（Flex formatPattern 行为）。
        let sf2 = StringFormatter::new("###-##", "#");
        assert_eq!(
            sf2.pattern_info(),
            vec![TokenInfo { token: '#', begin: 0, end: 6 }]
        );
        assert_eq!(sf2.format("123456"), "123456");
    }
}
