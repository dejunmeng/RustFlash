//! mx.validators.*：Flex 校验器族。
//!
//! 约定与 Flex `Validator` 对齐：
//! - `required`（默认 true）：空值时若为 required 则报错（除个别校验器）。
//! - `min_length`/`max_length`（默认 0 / 0 表示不限制）。
//! - `validate(value)` 返回 `bool`，并在 `error`（`Option<String>`）与
//!   `error_message` 中记录错误消息；成功时 `error` 为 None。
//! - 各校验器使用 Flex 默认的 `wrongLengthError`/`invalidFormatError`/
//!   `invalidCharError`/`requiredError` 等默认消息文本。

/// 校验结果（对应 `ValidationResult` 的简化）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ValidationResult {
    pub is_error: bool,
    pub error_message: Option<String>,
}

impl ValidationResult {
    pub fn ok() -> Self {
        Self { is_error: false, error_message: None }
    }
    pub fn err(msg: impl Into<String>) -> Self {
        Self { is_error: true, error_message: Some(msg.into()) }
    }
}

/// 公共校验基元。
#[derive(Clone, Debug, Default)]
pub struct ValidatorBase {
    pub required: bool,
    pub min_length: usize,
    pub max_length: usize,
    /// 空值时的错误文案。
    pub required_error: String,
    pub wrong_length_error: String,
}

impl ValidatorBase {
    pub fn new() -> Self {
        Self {
            required: true,
            min_length: 0,
            max_length: 0,
            required_error: "Required field".to_string(),
            wrong_length_error: "Invalid length".to_string(),
        }
    }
    /// 空值 / 长度检查；返回 `Err(ValidationResult)` 表示失败。
    pub fn check_empty_len(&self, value: &str) -> Result<(), ValidationResult> {
        let len = value.chars().count();
        if len == 0 {
            if self.required {
                return Err(ValidationResult::err(self.required_error.clone()));
            }
            return Ok(());
        }
        if self.min_length > 0 && len < self.min_length {
            return Err(ValidationResult::err(format!(
                "{}: {}",
                self.wrong_length_error, self.min_length
            )));
        }
        if self.max_length > 0 && len > self.max_length {
            return Err(ValidationResult::err(format!(
                "{}: {}",
                self.wrong_length_error, self.max_length
            )));
        }
        Ok(())
    }
}

macro_rules! validator_boilerplate {
    ($name:ident, $default_required_error:expr) => {
        impl $name {
            pub fn new() -> Self {
                Self::default()
            }
            /// 最近一次校验的错误消息；成功后为 None。
            pub fn error(&self) -> Option<&str> {
                self.last_error.as_deref()
            }
            /// 执行校验并把结果写入 `last_error`。
            pub fn validate(&mut self, value: &str) -> ValidationResult {
                let r = self.do_validate(value);
                self.last_error = r.error_message.clone();
                r
            }
            /// 最近一次校验是否通过。
            pub fn is_valid(&self) -> bool {
                self.last_error.is_none()
            }
        }
    };
}

/// 检查 ASCII 输入字符是否在允许集合里。
fn all_in(value: &str, allowed: &str) -> bool {
    value.chars().all(|c| allowed.contains(c))
}

/// 提取字符类型串（Flex `StringUtil.extractDigits` 等辅助）。
fn strip_except(value: &str, keep: &str) -> String {
    value.chars().filter(|c| keep.contains(*c)).collect()
}

// ---------------------------------------------------------------------------
// NumberValidator / CurrencyValidator
// ---------------------------------------------------------------------------

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NumberDomain {
    Real,
    Int,
}

#[derive(Clone, Debug)]
pub struct NumberValidator {
    pub base: ValidatorBase,
    pub domain: NumberDomain,
    pub allow_negative: bool,
    pub decimal_separator: String,
    pub thousands_separator: String,
    pub invalid_format_error: String,
    pub invalid_char_error: String,
    pub negative_error: String,
    pub last_error: Option<String>,
}

impl Default for NumberValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            domain: NumberDomain::Real,
            allow_negative: true,
            decimal_separator: ".".to_string(),
            thousands_separator: ",".to_string(),
            invalid_format_error: "Invalid number".to_string(),
            invalid_char_error: "Invalid character".to_string(),
            negative_error: "Negative not allowed".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(NumberValidator, "Required field");

impl NumberValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        if value.trim().is_empty() {
            return ValidationResult::ok();
        }
        let mut s = value.trim().to_string();
        let neg = s.starts_with('-');
        if neg {
            if !self.allow_negative {
                return ValidationResult::err(self.negative_error.clone());
            }
            s = s[1..].to_string();
        } else if s.starts_with('+') {
            s = s[1..].to_string();
        }
        // 去掉千分位，统一小数点。
        let mut digits = String::new();
        let mut seen_decimal = false;
        let chars: Vec<char> = s.chars().collect();
        let mut i = 0;
        while i < chars.len() {
            let c = chars[i];
            if c.is_ascii_digit() {
                digits.push(c);
            } else if !self.thousands_separator.is_empty()
                && chars[i..].starts_with(
                    self.thousands_separator
                        .chars()
                        .collect::<Vec<_>>()
                        .as_slice(),
                )
            {
                i += self.thousands_separator.chars().count();
                continue;
            } else if !self.decimal_separator.is_empty()
                && chars[i..].starts_with(
                    self.decimal_separator
                        .chars()
                        .collect::<Vec<_>>()
                        .as_slice(),
                )
            {
                if seen_decimal || self.domain == NumberDomain::Int {
                    return ValidationResult::err(self.invalid_format_error.clone());
                }
                seen_decimal = true;
                digits.push('.');
            } else {
                return ValidationResult::err(self.invalid_char_error.clone());
            }
            i += 1;
        }
        if digits.is_empty() || digits == "." {
            return ValidationResult::err(self.invalid_format_error.clone());
        }
        if self.domain == NumberDomain::Int && seen_decimal {
            return ValidationResult::err(self.invalid_format_error.clone());
        }
        ValidationResult::ok()
    }
}

#[derive(Clone, Debug)]
pub struct CurrencyValidator {
    pub base: ValidatorBase,
    pub allow_negative: bool,
    pub currency_symbol: String,
    pub decimal_separator: String,
    pub thousands_separator: String,
    pub align_symbol: String,
    pub last_error: Option<String>,
}

impl Default for CurrencyValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            allow_negative: true,
            currency_symbol: "$".to_string(),
            decimal_separator: ".".to_string(),
            thousands_separator: ",".to_string(),
            align_symbol: "left".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(CurrencyValidator, "Required field");

impl CurrencyValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        let trimmed = value.trim();
        if trimmed.is_empty() {
            return ValidationResult::ok();
        }
        let mut s = trimmed.to_string();
        if !self.currency_symbol.is_empty() {
            if let Some(pos) = s.find(&self.currency_symbol) {
                s.replace_range(pos..pos + self.currency_symbol.len(), "");
            }
        }
        let s = s.trim().to_string();
        let mut nv = NumberValidator {
            base: ValidatorBase {
                required: false,
                ..self.base.clone()
            },
            allow_negative: self.allow_negative,
            decimal_separator: self.decimal_separator.clone(),
            thousands_separator: self.thousands_separator.clone(),
            ..NumberValidator::default()
        };
        nv.do_validate(&s)
    }
}

// ---------------------------------------------------------------------------
// StringValidator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct StringValidator {
    pub base: ValidatorBase,
    pub invalid_char_error: String,
    pub last_error: Option<String>,
}

impl Default for StringValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            invalid_char_error: "Invalid character".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(StringValidator, "Required field");

impl StringValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        match self.base.check_empty_len(value) {
            Ok(()) => ValidationResult::ok(),
            Err(e) => e,
        }
    }
}

// ---------------------------------------------------------------------------
// EmailValidator
// ---------------------------------------------------------------------------

pub const DEFAULT_EMAIL_EXPRESSION: &str =
    "^[A-Za-z0-9._%-]+@(?:[A-Za-z0-9-]+\\.)+[A-Za-z]{2,4}$";

#[derive(Clone, Debug)]
pub struct EmailValidator {
    pub base: ValidatorBase,
    pub invalid_format_error: String,
    pub last_error: Option<String>,
}

impl Default for EmailValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            invalid_format_error: "Invalid email address".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(EmailValidator, "Required field");

impl EmailValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        if value.trim().is_empty() {
            return ValidationResult::ok();
        }
        if is_valid_email(value.trim()) {
            ValidationResult::ok()
        } else {
            ValidationResult::err(self.invalid_format_error.clone())
        }
    }
}

/// 简化版 Flex 默认邮箱表达式校验：本地部分 + "@" + 域名（含至少一个 "."）。
pub fn is_valid_email(s: &str) -> bool {
    let Some((local, domain)) = s.split_once('@') else {
        return false;
    };
    if local.is_empty() || domain.is_empty() || domain.contains('@') {
        return false;
    }
    if !local
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || "._%-+".contains(c))
    {
        return false;
    }
    if local.starts_with('.') || local.ends_with('.') || local.contains("..") {
        return false;
    }
    let tld = domain.rsplit('.').next().unwrap_or("");
    if !domain.contains('.') || tld.len() < 2 || !tld.chars().all(|c| c.is_ascii_alphabetic()) {
        return false;
    }
    domain
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '.')
}

// ---------------------------------------------------------------------------
// DateValidator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct DateValidator {
    pub base: ValidatorBase,
    /// Flex `DateValidator.allowedFormat` 简化为 `"YYYY-MM-DD"`/`"MM/DD/YYYY"` 两种。
    pub allowed_format: String,
    pub invalid_format_error: String,
    pub last_error: Option<String>,
}

impl Default for DateValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            allowed_format: "MM/DD/YYYY".to_string(),
            invalid_format_error: "Invalid date".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(DateValidator, "Required field");

impl DateValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        let s = value.trim();
        if s.is_empty() {
            return ValidationResult::ok();
        }
        let parse = |sep: char| -> Option<(i32, u32, u32)> {
            let parts: Vec<&str> = s.split(sep).collect();
            if parts.len() != 3 {
                return None;
            }
            let a = parts[0].parse::<i32>().ok()?;
            let b = parts[1].parse::<u32>().ok()?;
            let c = parts[2].parse::<i32>().ok()?;
            Some((a, b, c as u32))
        };
        // 统一解析为 (year, day, month)。
        let parsed = if self.allowed_format.starts_with("YYYY") {
            parse('-').map(|(y, m, d)| (y, d, m))
        } else {
            parse('/').map(|(m, d, y)| (y as i32, d, m as u32))
        };
        match parsed {
            Some((y, d, m)) => {
                if (1..=12).contains(&m) {
                    let dim = crate::mx::controls::date_controls::days_in_month(y, (m - 1) as usize) as u32;
                    if d >= 1 && d <= dim {
                        return ValidationResult::ok();
                    }
                }
                ValidationResult::err(self.invalid_format_error.clone())
            }
            None => ValidationResult::err(self.invalid_format_error.clone()),
        }
    }
}

// ---------------------------------------------------------------------------
// PhoneNumberValidator / ZipCodeValidator / SocialSecurityValidator / CreditCardValidator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct PhoneNumberValidator {
    pub base: ValidatorBase,
    pub allowed_format: String,
    pub invalid_format_error: String,
    pub last_error: Option<String>,
}

impl Default for PhoneNumberValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            allowed_format: "###-###-####".to_string(),
            invalid_format_error: "Invalid phone number".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(PhoneNumberValidator, "Required field");

impl PhoneNumberValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
        let pattern_len = self.allowed_format.chars().filter(|c| *c == '#').count();
        let extra_ok = self.base.max_length == 0 || value.chars().count() <= self.base.max_length;
        if digits.len() == pattern_len && extra_ok {
            ValidationResult::ok()
        } else {
            ValidationResult::err(self.invalid_format_error.clone())
        }
    }
}

#[derive(Clone, Debug)]
pub struct ZipCodeValidator {
    pub base: ValidatorBase,
    pub allowed_format: String,
    pub invalid_format_error: String,
    pub last_error: Option<String>,
}

impl Default for ZipCodeValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            allowed_format: "#####".to_string(),
            invalid_format_error: "Invalid zip code".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(ZipCodeValidator, "Required field");

impl ZipCodeValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
        let pattern_len = self.allowed_format.chars().filter(|c| *c == '#').count();
        let has_five = digits.len() >= 5;
        if has_five && (digits.len() == pattern_len || self.allowed_format == "#####") {
            ValidationResult::ok()
        } else {
            ValidationResult::err(self.invalid_format_error.clone())
        }
    }
}

#[derive(Clone, Debug)]
pub struct SocialSecurityValidator {
    pub base: ValidatorBase,
    pub invalid_format_error: String,
    pub last_error: Option<String>,
}

impl Default for SocialSecurityValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            invalid_format_error: "Invalid social security number".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(SocialSecurityValidator, "Required field");

impl SocialSecurityValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        let digits: String = value.chars().filter(|c| c.is_ascii_digit()).collect();
        if digits.len() == 9 {
            ValidationResult::ok()
        } else {
            ValidationResult::err(self.invalid_format_error.clone())
        }
    }
}

/// 信用卡类型（对应 `CardType` / `CreditCardValidator.cardType`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CardType {
    Unknown,
    Visa,
    MasterCard,
    AmericanExpress,
    Discover,
    DinersClub,
    Jcb,
}

#[derive(Clone, Debug)]
pub struct CreditCardValidator {
    pub base: ValidatorBase,
    pub card_type: CardType,
    pub allowed_card_types: Vec<CardType>,
    pub invalid_format_error: String,
    pub invalid_char_error: String,
    pub last_error: Option<String>,
}

impl Default for CreditCardValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            card_type: CardType::Unknown,
            allowed_card_types: vec![
                CardType::Visa,
                CardType::MasterCard,
                CardType::AmericanExpress,
                CardType::Discover,
                CardType::DinersClub,
                CardType::Jcb,
            ],
            invalid_format_error: "Invalid credit card number".to_string(),
            invalid_char_error: "Invalid character".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(CreditCardValidator, "Required field");

impl CreditCardValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        let mut s = strip_except(value, "0123456789- ");
        s.retain(|c| c.is_ascii_digit());
        if !value
            .chars()
            .all(|c| c.is_ascii_digit() || c == '-' || c == ' ')
        {
            return ValidationResult::err(self.invalid_char_error.clone());
        }
        if s.len() < 13 || s.len() > 16 || !luhn_valid(&s) {
            return ValidationResult::err(self.invalid_format_error.clone());
        }
        ValidationResult::ok()
    }
}

/// Luhn 校验（信用卡号校验和）。
pub fn luhn_valid(digits: &str) -> bool {
    let mut sum = 0u32;
    let mut double = false;
    for c in digits.chars().rev() {
        let Some(d) = c.to_digit(10) else { return false };
        let mut v = d;
        if double {
            v *= 2;
            if v > 9 {
                v -= 9;
            }
        }
        sum += v;
        double = !double;
    }
    !digits.is_empty() && sum % 10 == 0
}

// ---------------------------------------------------------------------------
// RegExpValidator
// ---------------------------------------------------------------------------

#[derive(Clone, Debug)]
pub struct RegExpValidator {
    pub base: ValidatorBase,
    /// 正则表达式源码（使用 `regex` 风格的简化子集：支持 `. * + ? [] () | ^ $` 与 `\d\w\s`）。
    pub expression: String,
    pub flags: String,
    pub no_match_error: String,
    pub last_error: Option<String>,
}

impl Default for RegExpValidator {
    fn default() -> Self {
        Self {
            base: ValidatorBase::new(),
            expression: String::new(),
            flags: String::new(),
            no_match_error: "Invalid format".to_string(),
            last_error: None,
        }
    }
}
validator_boilerplate!(RegExpValidator, "Required field");

impl RegExpValidator {
    fn do_validate(&self, value: &str) -> ValidationResult {
        if let Err(e) = self.base.check_empty_len(value) {
            return e;
        }
        if self.expression.is_empty() {
            return ValidationResult::ok();
        }
        let ignore_case = self.flags.contains('i');
        if regex_match(&self.expression, value, ignore_case) {
            ValidationResult::ok()
        } else {
            ValidationResult::err(self.no_match_error.clone())
        }
    }
}

/// 轻量正则匹配器（支持 `^ $ . * + ? [] () | \d \w \s`，供 RegExpValidator 使用）。
pub fn regex_match(pattern: &str, text: &str, ignore_case: bool) -> bool {
    let mut p: Vec<char> = if ignore_case {
        pattern.to_lowercase().chars().collect()
    } else {
        pattern.chars().collect()
    };
    let t: Vec<char> = if ignore_case {
        text.to_lowercase().chars().collect()
    } else {
        text.chars().collect()
    };
    let anchored = p.first() == Some(&'^');
    if anchored {
        p.remove(0);
    }
    let must_end = p.last() == Some(&'$');
    if must_end {
        p.pop();
    }
    let starts: Vec<usize> = if anchored {
        vec![0]
    } else {
        (0..=t.len()).collect()
    };
    for start in starts {
        if let Some(e) = re_match_here(&p, &t, start, ignore_case) {
            if must_end {
                if e == t.len() {
                    return true;
                }
            } else {
                return true;
            }
        }
    }
    false
}

fn char_matches(c: char, t: char, ignore_case: bool) -> bool {
    if ignore_case {
        c.eq_ignore_ascii_case(&t)
    } else {
        c == t
    }
}

fn class_matches(class: &str, t: char) -> bool {
    let mut negate = false;
    let mut chars = class.chars().peekable();
    if chars.peek() == Some(&'^') {
        negate = true;
        chars.next();
    }
    let mut m = false;
    let mut prev: Option<char> = None;
    while let Some(c) = chars.next() {
        if c == '\\' {
            if let Some(e) = chars.next() {
                m |= match e {
                    'd' => t.is_ascii_digit(),
                    'w' => t.is_ascii_alphanumeric() || t == '_',
                    's' => t.is_whitespace(),
                    other => t == other,
                };
                prev = None;
                continue;
            }
        }
        if c == '-' {
            if let (Some(p0), Some(p1)) = (prev, chars.peek().copied()) {
                if t >= p0 && t <= p1 {
                    m = true;
                    prev = None;
                    chars.next();
                    continue;
                }
            }
        }
        if t == c {
            m = true;
        }
        prev = Some(c);
    }
    m ^ negate
}

/// 从 `ti` 开始匹配 `pat`（简化回溯）。
fn re_match_here(pat: &[char], text: &[char], ti: usize, ic: bool) -> Option<usize> {
    if pat.is_empty() {
        return Some(ti);
    }
    // 处理分组 | 与 ()：先找到顶层 |。
    if let Some(alt) = split_top(pat, '|') {
        for branch in alt {
            if let Some(e) = re_match_here(branch, text, ti, ic) {
                return Some(e);
            }
        }
        return None;
    }
    if pat[0] == '(' {
        if let Some((inner, rest_len)) = group(pat) {
            let inner = inner.to_vec();
            let rest = &pat[rest_len..];
            // 组合：内部匹配消耗后，再匹配外层剩余。
            let mut positions = vec![ti];
            if rest.first() == Some(&'*') || rest.first() == Some(&'+') || rest.first() == Some(&'?') {
                // 暂不支持对分组的量词，按简单拼接处理。
            }
            while let Some(end) = re_match_here(&inner, text, *positions.last().unwrap(), ic) {
                if positions.contains(&end) {
                    break;
                }
                positions.push(end);
                if end == ti && inner.is_empty() {
                    break;
                }
                // 仅取最长继续尝试。
                break;
            }
            for start in positions.iter().rev() {
                if let Some(e) = re_match_here(rest, text, *start, ic) {
                    return Some(e);
                }
            }
            return None;
        }
    }
    let (atom, rest) = pat.split_at(1);
    let atom_char = atom[0];
    // 确定 atom 的实际内容（可能带 \ 转义）。
    let mut consumed = 1;
    let atom = if atom_char == '\\' && rest.len() >= 1 {
        consumed = 2;
        &pat[..2]
    } else {
        atom
    };
    let rest = &pat[consumed..];
    let quant = rest.first().copied();
    let min = match quant {
        Some('+') => 1,
        Some('*') => 0,
        Some('?') => 0,
        _ => 1,
    };
    let max = match quant {
        Some('+') | Some('*') => usize::MAX,
        Some('?') => 1,
        _ => 1,
    };
    let rest_after_quant = if matches!(quant, Some('+' | '*' | '?')) {
        &rest[1..]
    } else {
        rest
    };
    let one_matches = |t: char| -> bool {
        if atom.len() == 2 && atom[0] == '\\' {
            match atom[1] {
                'd' => t.is_ascii_digit(),
                'w' => t.is_ascii_alphanumeric() || t == '_',
                's' => t.is_whitespace(),
                other => char_matches(other, t, ic),
            }
        } else {
            match atom[0] {
                '.' => true,
                c => char_matches(c, t, ic),
            }
        }
    };
    // 字符类 [...]。
    if atom[0] == '[' {
        let mut end = 1;
        while end < pat.len() && pat[end] != ']' {
            if pat[end] == '\\' {
                end += 1;
            }
            end += 1;
        }
        let cls: String = pat[1..end.min(pat.len())].iter().collect();
        let rest2 = if end + 1 <= pat.len() { &pat[(end + 1).min(pat.len())..] } else { &[] };
        let q = rest2.first().copied();
        let (min2, max2, rest3) = match q {
            Some('+') => (1, usize::MAX, &rest2[1..]),
            Some('*') => (0, usize::MAX, &rest2[1..]),
            Some('?') => (0, 1, &rest2[1..]),
            _ => (1, 1, rest2),
        };
        return match_repeat(text, ti, min2, max2, |t| class_matches(&cls, t), rest3, ic);
    }
    match_repeat(text, ti, min, max, one_matches, rest_after_quant, ic)
}

fn match_repeat(
    text: &[char],
    ti: usize,
    min: usize,
    max: usize,
    pred: impl Fn(char) -> bool,
    rest: &[char],
    ic: bool,
) -> Option<usize> {
    // 贪心：先尽量多吃，失败则回溯。
    let mut count = 0;
    while count < max && ti + count < text.len() && pred(text[ti + count]) {
        count += 1;
    }
    let mut c = count;
    loop {
        if c < min {
            return None;
        }
        if let Some(e) = re_match_here(rest, text, ti + c, ic) {
            return Some(e);
        }
        if c == 0 {
            return None;
        }
        c -= 1;
    }
}

fn split_top<'a>(pat: &'a [char], sep: char) -> Option<Vec<&'a [char]>> {
    let mut depth = 0;
    let mut parts = Vec::new();
    let mut start = 0;
    let mut found = false;
    for (i, c) in pat.iter().enumerate() {
        match c {
            '(' => depth += 1,
            ')' => depth -= 1,
            c if *c == sep && depth == 0 => {
                parts.push(&pat[start..i]);
                start = i + 1;
                found = true;
            }
            _ => {}
        }
    }
    if !found {
        return None;
    }
    parts.push(&pat[start..]);
    Some(parts)
}

fn group(pat: &[char]) -> Option<(&[char], usize)> {
    let mut depth = 0;
    for (i, c) in pat.iter().enumerate() {
        match c {
            '(' => depth += 1,
            ')' => {
                depth -= 1;
                if depth == 0 {
                    return Some((&pat[1..i], i + 1));
                }
            }
            _ => {}
        }
    }
    None
}

/// 统一校验辅助：`all_in` 目前用于保留与 Flex `validCharError` 相关的语义。
#[allow(dead_code)]
fn _unused_all_in(value: &str, allowed: &str) -> bool {
    all_in(value, allowed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn number_validator_rules() {
        let mut v = NumberValidator::default();
        assert!(v.validate("1234.5").is_error == false);
        assert!(v.validate("-1234").is_error == false);
        assert!(v.validate("12a").is_error);
        v.allow_negative = false;
        assert!(v.validate("-12").is_error);
        v.domain = NumberDomain::Int;
        assert!(v.validate("12.5").is_error);
        assert!(!v.validate("12").is_error);
        assert!(v.validate("").is_error); // required
        v.base.required = false;
        assert!(!v.validate("").is_error);
        v.base.min_length = 2;
        assert!(v.validate("1").is_error);
    }

    #[test]
    fn currency_and_string_validators() {
        let mut c = CurrencyValidator::default();
        assert!(!c.validate("$1,234.50").is_error);
        assert!(c.validate("$abc").is_error);
        c.allow_negative = false;
        assert!(c.validate("-$5").is_error);

        let mut s = StringValidator::default();
        s.base.min_length = 2;
        s.base.max_length = 4;
        assert!(!s.validate("abc").is_error);
        assert!(s.validate("a").is_error);
        assert!(s.validate("abcde").is_error);
    }

    #[test]
    fn email_validator_cases() {
        let mut v = EmailValidator::default();
        assert!(!v.validate("user@example.com").is_error);
        assert!(!v.validate("a.b+c@sub.example.co").is_error);
        assert!(v.validate("bad@@example.com").is_error);
        assert!(v.validate("user@example").is_error);
        assert!(v.validate("user.name@example.c").is_error);
        assert!(v.validate("").is_error);
    }

    #[test]
    fn date_validator_cases() {
        let mut v = DateValidator::default();
        assert!(!v.validate("02/29/2024").is_error);
        assert!(v.validate("02/29/2023").is_error);
        assert!(v.validate("13/01/2024").is_error);
        assert!(v.validate("12/32/2024").is_error);
        v.allowed_format = "YYYY-MM-DD".to_string();
        assert!(!v.validate("2024-12-25").is_error);
    }

    #[test]
    fn phone_zip_ssn_creditcard() {
        let mut p = PhoneNumberValidator::default();
        assert!(!p.validate("555-123-4567").is_error);
        assert!(p.validate("555-123").is_error);

        let mut z = ZipCodeValidator::default();
        assert!(!z.validate("12345").is_error);
        assert!(z.validate("1234").is_error);

        let mut s = SocialSecurityValidator::default();
        assert!(!s.validate("123-45-6789").is_error);
        assert!(s.validate("123-45").is_error);

        let mut cc = CreditCardValidator::default();
        assert!(!cc.validate("4111 1111 1111 1111").is_error);
        assert!(cc.validate("4111 1111 1111 1112").is_error);
        assert!(cc.validate("4111-abcd").is_error);
        assert!(luhn_valid("4111111111111111"));
    }

    #[test]
    fn regexp_validator_subset() {
        let mut v = RegExpValidator::default();
        v.expression = "^[A-Z]{2}\\d{0}$".to_string();
        // 我们不支持 {n}，换成等价写法。
        v.expression = "^[A-Z][A-Z]\\d+$".to_string();
        assert!(!v.validate("AB123").is_error);
        assert!(v.validate("ab123").is_error);
        v.flags = "i".to_string();
        assert!(!v.validate("ab123").is_error);
        v.expression = "^\\d{3}-\\d{4}$".to_string();
        // 简化实现不含 {}：用 ^\\d\\d\\d-\\d\\d\\d\\d$。
        v.expression = "^\\d\\d\\d-\\d\\d\\d\\d$".to_string();
        assert!(!v.validate("555-1234").is_error);
        assert!(v.validate("55-1234").is_error);
    }
}
