//! `translation/TranslatableStrings.as` 的 Rust 移植（开发期字符串收集工具）。
//!
//! 原版把积木/UI 文案收集后通过 `FileReference.save` 导出 TXT；本 crate 无
//! 文件对话框，对应方法保留收集逻辑并返回字符串列表。原版反编译的
//! `removeParentheticals` 循环有明显反编译伪影，这里按意图删除成对括号片段。

use crate::specs;
use std::cell::RefCell;
use std::thread_local;

const EXCLUDE: &[&str] = &[
    "1",
    "%n * %n",
    "%n + %n",
    "%n - %n",
    "%n / %n",
    "%s < %s",
    "%s = %s",
    "%s > %s",
];
const UI_EXTRAS: &[&str] = &["Backpack"];
const COMMAND_EXTRAS: &[&str] = &["define", "else"];

thread_local! {
    static STRINGS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
}

pub struct TranslatableStrings;

impl TranslatableStrings {
    /// 对应 `exportCommands`：收集所有非分隔符积木 spec，返回排序后的列表。
    pub fn collect_commands() -> Vec<String> {
        STRINGS.with(|s| *s.borrow_mut() = COMMAND_EXTRAS.iter().map(|s| s.to_string()).collect());
        for cmd in specs::commands() {
            if cmd.category < 90 || cmd.category > 100 {
                let spec = &cmd.spec;
                if !spec.is_empty() && !spec.starts_with('-') {
                    Self::add(spec);
                }
            }
        }
        Self::sorted_strings()
    }

    /// 对应 `exportUIStrings`：UI 模块尚未移植，仅保留 UI extras。
    pub fn collect_ui_strings() -> Vec<String> {
        STRINGS.with(|s| *s.borrow_mut() = UI_EXTRAS.iter().map(|s| s.to_string()).collect());
        Self::sorted_strings()
    }

    /// 对应 `TranslatableStrings.add`。
    pub fn add(raw: &str) {
        let cleaned = remove_whitespace(&remove_parentheticals(raw));
        if cleaned.is_empty() || EXCLUDE.contains(&cleaned.as_str()) {
            return;
        }
        STRINGS.with(|s| {
            let mut v = s.borrow_mut();
            if !v.contains(&cleaned) {
                v.push(cleaned);
            }
        });
    }

    /// 对应 `TranslatableStrings.addAll`。
    pub fn add_all(items: &[String]) {
        for s in items {
            Self::add(s);
        }
    }

    /// 当前收集结果（未排序副本）。
    pub fn snapshot() -> Vec<String> {
        STRINGS.with(|s| s.borrow().clone())
    }

    fn sorted_strings() -> Vec<String> {
        let mut out = Self::snapshot();
        out.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
        out
    }
}

/// 删除字符串中的括号片段（成对 `(...)`；未配对则删除到末尾）。
fn remove_parentheticals(input: &str) -> String {
    let mut out = String::with_capacity(input.len());
    let mut depth = 0i32;
    for ch in input.chars() {
        if ch == '(' {
            depth += 1;
            continue;
        }
        if ch == ')' && depth > 0 {
            depth -= 1;
            continue;
        }
        if depth == 0 {
            out.push(ch);
        }
    }
    out
}

/// 对应 `TranslatableStrings.removeWhitespace`（两端 charCode <= 32）。
fn remove_whitespace(input: &str) -> String {
    let chars: Vec<char> = input.chars().collect();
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_trims_parentheticals_and_excludes_operator_specs() {
        STRINGS.with(|s| s.borrow_mut().clear());
        TranslatableStrings::add("  move %n steps  ");
        TranslatableStrings::add("turn %n degrees (slowly)");
        TranslatableStrings::add("move %n steps");
        TranslatableStrings::add("1");
        let snap = TranslatableStrings::snapshot();
        assert_eq!(snap, vec!["move %n steps", "turn %n degrees"]);
    }

    #[test]
    fn collect_commands_includes_extras_and_sorted() {
        let list = TranslatableStrings::collect_commands();
        assert!(list.contains(&"define".to_string()));
        assert!(list.contains(&"move %n steps".to_string()));
        assert!(!list.iter().any(|s| s.starts_with('-')));
        let mut sorted = list.clone();
        sorted.sort_by(|a, b| a.to_ascii_lowercase().cmp(&b.to_ascii_lowercase()));
        assert_eq!(list, sorted);
    }
}
