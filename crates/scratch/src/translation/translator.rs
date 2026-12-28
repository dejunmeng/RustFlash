//! `translation/Translator.as` 的 Rust 移植。
//!
//! 行为：
//! - `parse_po_data` 解析 PO（跳过 UTF-8 BOM、`#` 注释行，支持多行
//!   `msgid`/`msgstr` 续行与 `\n/\r/\t/\"` 转义）；
//! - `record_pair_in` 对旧版 Scratch 规格做兼容改写（`%a of %m`、`stop all`、
//!   `touching %m?`、`turn %n degrees`、`when %m clicked`）；
//! - `set_language` 切换内嵌语言，`ar` 置 `right_to_left = true`；
//! - `map` 对空翻译回退到原字符串。
//!
//! 说明：原版 `setLanguage` 还会调用 `Block.setFonts` 与
//! `runtime.translationChanged`；本 crate 无字体渲染层，保留
//! `right_to_left` 状态与 [`Self::set_language`] 返回的 RTL 变化标志。

use crate::translation::languages;
use std::cell::RefCell;
use std::collections::HashMap;
use std::thread_local;

#[derive(Default)]
struct TranslatorState {
    right_to_left: bool,
    dictionary: HashMap<String, String>,
}

thread_local! {
    static STATE: RefCell<TranslatorState> = RefCell::new(TranslatorState::default());
}

pub struct Translator;

impl Translator {
    /// 当前是否从右到左显示（原版 `Translator.rightToLeft`）。
    pub fn right_to_left() -> bool {
        STATE.with(|s| s.borrow().right_to_left)
    }

    pub fn set_right_to_left(value: bool) {
        STATE.with(|s| s.borrow_mut().right_to_left = value);
    }

    /// 清空字典（对应 `dictionary = new Object()`）。
    pub fn clear() {
        STATE.with(|s| s.borrow_mut().dictionary.clear());
    }

    /// 当前字典只读快照（测试/UI 调试用）。
    pub fn dictionary_snapshot() -> HashMap<String, String> {
        STATE.with(|s| s.borrow().dictionary.clone())
    }

    /// 解析 PO 数据（对应 `Translator.parsePOData`）。
    pub fn parse_po_data(data: &[u8]) -> HashMap<String, String> {
        let bytes = skip_bom(data);
        let text = String::from_utf8_lossy(bytes);
        let mut lines: Vec<String> = Vec::new();
        for raw in split_po_lines(&text) {
            let line = trim_po_whitespace(&raw);
            if !line.is_empty() && !line.starts_with('#') {
                lines.push(line);
            }
        }
        Self::make_dictionary(&lines)
    }

    /// 对应 `Translator.makeDictionary`。
    fn make_dictionary(lines: &[String]) -> HashMap<String, String> {
        #[derive(PartialEq)]
        enum State {
            None,
            Key,
            Val,
        }
        let mut dict = HashMap::new();
        let mut state = State::None;
        let mut key = String::new();
        let mut val = String::new();
        for line in lines {
            let lower = line.to_ascii_lowercase();
            if line.len() >= 5 && lower.starts_with("msgid") {
                if state == State::Val {
                    record_pair_in(&key, &val, &mut dict);
                }
                state = State::Key;
                key.clear();
            } else if line.len() >= 6 && lower.starts_with("msgstr") {
                state = State::Val;
                val.clear();
            }
            if state == State::Key {
                key.push_str(&extract_quoted_string(line));
            }
            if state == State::Val {
                val.push_str(&extract_quoted_string(line));
            }
        }
        if state == State::Val {
            record_pair_in(&key, &val, &mut dict);
        }
        dict
    }

    /// 对应 `Translator.setLanguage`。
    ///
    /// 返回 `rightToLeft != oldRightToLeft`（即原版传给
    /// `runtime.translationChanged` 的参数）。
    pub fn set_language(lang: &str) -> bool {
        let old_rtl = Self::right_to_left();
        Self::set_right_to_left(false);
        Self::clear();
        if let Some(data) = languages::language_data(lang) {
            let dict = Self::parse_po_data(data);
            STATE.with(|s| s.borrow_mut().dictionary = dict);
            if lang == "ar" {
                Self::set_right_to_left(true);
            }
        }
        Self::right_to_left() != old_rtl
    }

    /// 从任意 PO 数据设置语言（供外部加载未内嵌语言）。
    pub fn set_language_from_po(lang: &str, data: &[u8]) -> bool {
        let old_rtl = Self::right_to_left();
        Self::set_right_to_left(false);
        Self::clear();
        let dict = Self::parse_po_data(data);
        STATE.with(|s| s.borrow_mut().dictionary = dict);
        if lang == "ar" {
            Self::set_right_to_left(true);
        }
        Self::right_to_left() != old_rtl
    }

    /// 对应 `Translator.map`。
    pub fn map(spec: &str) -> String {
        STATE.with(|s| {
            let st = s.borrow();
            match st.dictionary.get(spec) {
                Some(v) if !v.is_empty() => v.clone(),
                _ => spec.to_string(),
            }
        })
    }
}

fn skip_bom(data: &[u8]) -> &[u8] {
    if data.starts_with(&[0xEF, 0xBB, 0xBF]) {
        &data[3..]
    } else {
        data
    }
}

/// 对应 `Translator.nextLine`：按 CR、LF、CRLF 拆分。
fn split_po_lines(text: &str) -> Vec<String> {
    let mut out = Vec::new();
    let bytes = text.as_bytes();
    let mut start = 0usize;
    let mut i = 0usize;
    while i < bytes.len() {
        if bytes[i] == b'\r' || bytes[i] == b'\n' {
            out.push(text[start..i].to_string());
            if bytes[i] == b'\r' && i + 1 < bytes.len() && bytes[i + 1] == b'\n' {
                i += 1;
            }
            start = i + 1;
        }
        i += 1;
    }
    if start < bytes.len() {
        out.push(text[start..].to_string());
    }
    out
}

/// 对应 `Translator.trimWhitespace`：去掉两端 charCode <= 32 的字符。
fn trim_po_whitespace(s: &str) -> String {
    let chars: Vec<char> = s.chars().collect();
    let mut start = 0usize;
    while start < chars.len() && (chars[start] as u32) <= 32 {
        start += 1;
    }
    if start == chars.len() {
        return String::new();
    }
    let mut end = chars.len() - 1;
    while end > start && (chars[end] as u32) <= 32 {
        end -= 1;
    }
    chars[start..=end].iter().collect()
}

/// 对应 `Translator.extractQuotedString`：提取 PO 行中引号内的文本。
///
/// 原版反编译文本在循环里出现了额外的 `++` 叠加，这里按 PO 语义从开引号
/// 后一个字符读取到闭引号，并处理 `\n`、`\r`、`\t`。
fn extract_quoted_string(line: &str) -> String {
    let chars: Vec<char> = line.chars().collect();
    let mut begin = chars.iter().position(|&c| c == '"');
    if begin.is_none() {
        begin = chars.iter().position(|&c| c == ' ');
    }
    let Some(begin) = begin else {
        return String::new();
    };
    let mut out = String::new();
    let mut i = begin + 1;
    while i < chars.len() {
        let mut c = chars[i];
        if c == '\\' && i + 1 < chars.len() {
            i += 1;
            c = chars[i];
            c = match c {
                'n' => '\n',
                'r' => '\r',
                't' => '\t',
                other => other,
            };
        }
        if c == '"' {
            return out;
        }
        out.push(c);
        i += 1;
    }
    out
}

/// 对应 `Translator.recordPairIn` 的兼容键改写。
fn record_pair_in(key: &str, val: &str, dict: &mut HashMap<String, String>) {
    match key {
        "%a of %m" => {
            let mut v = val.replacen("%a", "%m.attribute", 1);
            v = v.replacen("%m", "%m.sprite", 1);
            dict.insert("%m.attribute of %m.sprite".to_string(), v);
        }
        "stop all" => {
            dict.insert("@stop stop all".to_string(), format!("@stop {}", val));
        }
        "touching %m?" => {
            dict.insert(
                "touching %m.touching?".to_string(),
                val.replacen("%m", "%m.touching", 1),
            );
        }
        "turn %n degrees" => {
            dict.insert(
                "turn @turnRight %n degrees".to_string(),
                val.replacen("%n", "@turnRight %n", 1),
            );
            dict.insert(
                "turn @turnLeft %n degrees".to_string(),
                val.replacen("%n", "@turnLeft %n", 1),
            );
        }
        "when %m clicked" => {
            dict.insert(
                "when @greenFlag clicked".to_string(),
                val.replacen("%m", "@greenFlag", 1),
            );
            dict.insert(
                "when I am clicked".to_string(),
                val.replacen("%m", "I am", 1),
            );
        }
        _ => {
            dict.insert(key.to_string(), val.to_string());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_po_data_and_special_keys() {
        let po = b"\xEF\xBB\xBF# comment\r\nmsgid \"\"\r\nmsgstr \"\"\r\n\"Language: de\\n\"\r\n\r\nmsgid \"turn %n degrees\"\r\nmsgstr \"drehe %n Grad\"\r\n\r\nmsgid \"touching %m?\"\r\nmsgstr \"ber\xC3\xBChrt %m?\"\r\n";
        let dict = Translator::parse_po_data(po);
        assert_eq!(
            dict.get("turn @turnRight %n degrees").map(String::as_str),
            Some("drehe @turnRight %n Grad")
        );
        assert_eq!(
            dict.get("touching %m.touching?").map(String::as_str),
            Some("berührt %m.touching?")
        );
    }

    #[test]
    fn set_language_zh_cn_and_arabic_rtl() {
        assert!(!Translator::set_language("zh_CN"));
        assert_eq!(Translator::map("move %n steps"), "移动 %n 步");
        assert!(!Translator::right_to_left());
        assert!(Translator::set_language("ar"));
        assert!(Translator::right_to_left());
        assert!(Translator::map("move %n steps").contains("%n"));
        // 还原为英文默认状态，避免影响其它测试
        assert!(Translator::set_language("en"));
        assert_eq!(Translator::map("move %n steps"), "move %n steps");
        assert!(!Translator::right_to_left());
    }
}
