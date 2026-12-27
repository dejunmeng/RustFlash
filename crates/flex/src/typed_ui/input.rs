//! iced 层的文本输入编辑模型：可编辑控件类型、原始文本/光标/选区与按键编辑操作。
//!
//! 光标与选区索引均以 Unicode 标量（`char`）计数；渲染与 ABI 边界再转换为 UTF-8 字节
//! 或 UTF-16 偏移。这里不依赖窗口系统，浏览器与原生宿主共用。

/// 可编辑输入控件的类别。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InputKind {
    /// `mx.controls.TextInput` / `mx.controls.TextArea`
    Mx { multiline: bool },
    /// `flexlib.controls.PromptingTextInput` / `PromptingTextArea`
    Prompting { multiline: bool },
}

impl InputKind {
    pub fn multiline(self) -> bool {
        match self {
            InputKind::Mx { multiline } | InputKind::Prompting { multiline } => multiline,
        }
    }
}

/// 根据 Flex 类名识别可编辑输入控件。
pub fn input_kind_of(class_name: &str) -> Option<InputKind> {
    match class_name {
        "mx.controls.TextInput" => Some(InputKind::Mx { multiline: false }),
        "mx.controls.TextArea" => Some(InputKind::Mx { multiline: true }),
        "flexlib.controls.PromptingTextInput" => Some(InputKind::Prompting { multiline: false }),
        "flexlib.controls.PromptingTextArea" => Some(InputKind::Prompting { multiline: true }),
        _ => None,
    }
}

/// 单个输入框的编辑状态（文本、光标、选区锚点）。
#[derive(Clone, Debug)]
pub struct InputSlot {
    pub kind: InputKind,
    pub prompt: String,
    /// 上一次 `view` 提供的初始文本，用于检测页面/结构切换。
    pub baseline: String,
    pub password: bool,
    /// 当前编辑后的真实文本（密码模式也是原文，显示时再替换）。
    pub text: String,
    /// 光标位置（char 索引，0..=char_len）。
    pub caret: usize,
    /// 选区另一端（与 `caret` 相等时无选区）。
    pub anchor: usize,
}

impl InputSlot {
    pub fn new(kind: InputKind, prompt: String, baseline: String, password: bool) -> Self {
        let caret = char_len(&baseline);
        Self {
            kind,
            prompt,
            text: baseline.clone(),
            baseline,
            password,
            caret,
            anchor: caret,
        }
    }

    pub fn selection(&self) -> (usize, usize) {
        let len = char_len(&self.text);
        let a = self.anchor.min(self.caret).min(len);
        let b = self.anchor.max(self.caret).min(len);
        (a, b)
    }

    pub fn has_selection(&self) -> bool {
        let (a, b) = self.selection();
        a != b
    }

    pub fn clamp(&mut self) {
        let len = char_len(&self.text);
        self.caret = self.caret.min(len);
        self.anchor = self.anchor.min(len);
    }

    pub fn set_caret(&mut self, caret: usize, extend: bool) {
        self.caret = caret;
        if !extend {
            self.anchor = caret;
        }
        self.clamp();
    }

    pub fn selected_text(&self) -> Option<String> {
        let (a, b) = self.selection();
        if a == b {
            return None;
        }
        Some(char_slice(&self.text, a, b))
    }

    /// 删除选区文本，返回删除起始 char 索引。
    pub fn delete_selection(&mut self) -> Option<usize> {
        let (a, b) = self.selection();
        if a == b {
            return None;
        }
        let start = byte_of(&self.text, a);
        let end = byte_of(&self.text, b);
        self.text.replace_range(start..end, "");
        self.caret = a;
        self.anchor = a;
        Some(a)
    }

    /// 在光标（或选区）处插入文本，返回是否发生修改。
    pub fn insert(&mut self, s: &str) -> bool {
        let s: String = if self.kind.multiline() {
            s.replace("\r\n", "\n").replace('\r', "\n")
        } else {
            s.chars().filter(|c| *c != '\r' && *c != '\n').collect()
        };
        let start_char = self.delete_selection().unwrap_or_else(|| self.caret.min(char_len(&self.text)));
        if s.is_empty() {
            return start_char != self.caret;
        }
        let at = byte_of(&self.text, start_char);
        self.text.insert_str(at, &s);
        let caret = start_char + char_len(&s);
        self.caret = caret;
        self.anchor = caret;
        true
    }

    pub fn backspace(&mut self) -> bool {
        if self.delete_selection().is_some() {
            return true;
        }
        if self.caret == 0 {
            return false;
        }
        let end = byte_of(&self.text, self.caret);
        let start = byte_of(&self.text, self.caret - 1);
        self.text.replace_range(start..end, "");
        self.caret -= 1;
        self.anchor = self.caret;
        true
    }

    pub fn delete(&mut self) -> bool {
        if self.delete_selection().is_some() {
            return true;
        }
        let len = char_len(&self.text);
        if self.caret >= len {
            return false;
        }
        let start = byte_of(&self.text, self.caret);
        let end = byte_of(&self.text, self.caret + 1);
        self.text.replace_range(start..end, "");
        true
    }

    fn word_boundary(&self, from: usize, dir: i32) -> usize {
        let chars: Vec<char> = self.text.chars().collect();
        let mut i = from.min(chars.len());
        if dir < 0 {
            while i > 0 && chars[i - 1].is_whitespace() {
                i -= 1;
            }
            while i > 0 && !chars[i - 1].is_whitespace() {
                i -= 1;
            }
        } else {
            while i < chars.len() && chars[i].is_whitespace() {
                i += 1;
            }
            while i < chars.len() && !chars[i].is_whitespace() {
                i += 1;
            }
        }
        i
    }

    fn line_bounds(&self, pos: usize) -> (usize, usize) {
        let chars: Vec<char> = self.text.chars().collect();
        let pos = pos.min(chars.len());
        let mut start = pos;
        while start > 0 && chars[start - 1] != '\n' {
            start -= 1;
        }
        let mut end = pos;
        while end < chars.len() && chars[end] != '\n' {
            end += 1;
        }
        (start, end)
    }

    pub fn move_caret(&mut self, key: TextKey, extend: bool, ctrl: bool) -> bool {
        let len = char_len(&self.text);
        let (sel_a, sel_b) = self.selection();
        let target = match key {
            TextKey::Left => {
                if !extend && sel_a != sel_b {
                    sel_a
                } else if ctrl {
                    self.word_boundary(self.caret, -1)
                } else {
                    self.caret.saturating_sub(1)
                }
            }
            TextKey::Right => {
                if !extend && sel_a != sel_b {
                    sel_b
                } else if ctrl {
                    self.word_boundary(self.caret, 1)
                } else {
                    (self.caret + 1).min(len)
                }
            }
            TextKey::Home => {
                if ctrl || !self.kind.multiline() {
                    0
                } else {
                    self.line_bounds(self.caret).0
                }
            }
            TextKey::End => {
                if ctrl || !self.kind.multiline() {
                    len
                } else {
                    self.line_bounds(self.caret).1
                }
            }
            TextKey::Up | TextKey::Down => {
                if !self.kind.multiline() {
                    return false;
                }
                let chars: Vec<char> = self.text.chars().collect();
                let (line_start, _) = self.line_bounds(self.caret);
                let col = self.caret - line_start;
                if key == TextKey::Up {
                    if line_start == 0 {
                        return false;
                    }
                    let prev_end = line_start - 1;
                    let (prev_start, _) = self.line_bounds(prev_end);
                    prev_start + col.min(prev_end - prev_start)
                } else {
                    let (_, line_end) = self.line_bounds(self.caret);
                    if line_end >= len {
                        return false;
                    }
                    let next_start = line_end + 1;
                    let (_, next_end) = self.line_bounds(next_start);
                    next_start + col.min(next_end - next_start)
                }
            }
            _ => return false,
        };
        self.set_caret(target, extend);
        true
    }

    pub fn select_all(&mut self) -> bool {
        let len = char_len(&self.text);
        let changed = self.anchor != 0 || self.caret != len;
        self.anchor = 0;
        self.caret = len;
        changed
    }
}

/// 可编辑控件支持的非文本按键。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TextKey {
    Backspace,
    Delete,
    Left,
    Right,
    Up,
    Down,
    Home,
    End,
    Enter,
    Tab,
    Escape,
    SelectAll,
}

/// 转换为 char 索引：char 索引 -> UTF-8 字节索引。
pub fn byte_of(s: &str, char_idx: usize) -> usize {
    s.char_indices().nth(char_idx).map(|(i, _)| i).unwrap_or(s.len())
}

/// char 索引 -> UTF-16 code unit 偏移（浏览器 textarea 选区使用）。
pub fn utf16_of(s: &str, char_idx: usize) -> usize {
    s.chars().take(char_idx).map(|c| c.len_utf16()).sum()
}

/// UTF-16 code unit 偏移 -> char 索引。
pub fn char_of_utf16(s: &str, utf16_idx: usize) -> usize {
    let mut units = 0usize;
    for (i, c) in s.chars().enumerate() {
        if units >= utf16_idx {
            return i;
        }
        units += c.len_utf16();
    }
    char_len(s)
}

pub fn char_len(s: &str) -> usize {
    s.chars().count()
}

/// 按 char 索引范围取子串。
pub fn char_slice(s: &str, start: usize, end: usize) -> String {
    let a = byte_of(s, start);
    let b = byte_of(s, end);
    s[a.min(b)..a.max(b)].to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn slot(text: &str) -> InputSlot {
        let mut s = InputSlot::new(InputKind::Mx { multiline: false }, "prompt".into(), text.into(), false);
        s.caret = char_len(text);
        s.anchor = s.caret;
        s
    }

    #[test]
    fn insert_backspace_and_unicode() {
        let mut s = slot("ab");
        assert!(s.insert("中文"));
        assert_eq!(s.text, "ab中文");
        assert_eq!(s.caret, 4);
        assert!(s.backspace());
        assert_eq!(s.text, "ab中");
        // 光标在末尾时 Delete 无效；左移一位后删除中文。
        assert!(!s.delete());
        s.set_caret(2, false);
        assert!(s.delete());
        assert_eq!(s.text, "ab");
        s.set_caret(0, false);
        assert!(s.insert("x"));
        assert_eq!(s.text, "xab");
        // 单行忽略换行
        assert!(!s.insert("\n"));
        assert_eq!(s.text, "xab");
    }

    #[test]
    fn selection_replace_and_navigation() {
        let mut s = slot("hello world");
        s.anchor = 0;
        s.caret = 5;
        assert_eq!(s.selected_text().as_deref(), Some("hello"));
        assert!(s.insert("hi"));
        assert_eq!(s.text, "hi world");
        assert_eq!(s.caret, 2);
        s.set_caret(0, false);
        assert!(s.move_caret(TextKey::Right, true, false));
        assert!(s.move_caret(TextKey::Right, true, false));
        assert_eq!(s.selected_text().as_deref(), Some("hi"));
        assert!(s.move_caret(TextKey::Left, false, true));
        assert_eq!(s.caret, 0);
        assert!(!s.has_selection());
        assert!(s.move_caret(TextKey::Right, false, true));
        assert_eq!(s.caret, 2); // 下一个词首（空格后）
        s.select_all();
        assert_eq!(s.selected_text().as_deref(), Some("hi world"));
        assert!(s.backspace());
        assert_eq!(s.text, "");
    }

    #[test]
    fn multiline_navigation() {
        let mut s = InputSlot::new(InputKind::Mx { multiline: true }, String::new(), "abc\nde\nfgh".into(), false);
        s.set_caret(2, false); // a|bc
        assert!(s.move_caret(TextKey::Down, false, false));
        assert_eq!(s.caret, 6); // ab? 列 2 -> "de" 行末
        assert!(s.move_caret(TextKey::Down, false, false));
        assert_eq!(s.caret, 9); // 第三行第 2 列
        assert!(s.move_caret(TextKey::Home, false, false));
        assert_eq!(s.caret, 7);
        assert!(s.move_caret(TextKey::End, false, false));
        assert_eq!(s.caret, 10);
        assert!(s.insert("\n!"));
        assert_eq!(s.text, "abc\nde\nfgh\n!");
    }

    #[test]
    fn utf16_conversions() {
        let s = "a中😀b";
        assert_eq!(char_len(s), 4);
        assert_eq!(utf16_of(s, 1), 1);
        assert_eq!(utf16_of(s, 2), 2);
        assert_eq!(utf16_of(s, 3), 4);
        assert_eq!(char_of_utf16(s, 4), 3);
        assert_eq!(char_of_utf16(s, 2), 2);
        assert_eq!(char_of_utf16(s, 99), 4);
    }
}

impl TextKey {
    /// wasm ABI 编码：0 Backspace 1 Delete 2 Left 3 Right 4 Up 5 Down 6 Home 7 End 8 Enter 9 Tab 10 Escape 11 SelectAll。
    pub fn from_code(code: i32) -> Option<Self> {
        Some(match code {
            0 => TextKey::Backspace,
            1 => TextKey::Delete,
            2 => TextKey::Left,
            3 => TextKey::Right,
            4 => TextKey::Up,
            5 => TextKey::Down,
            6 => TextKey::Home,
            7 => TextKey::End,
            8 => TextKey::Enter,
            9 => TextKey::Tab,
            10 => TextKey::Escape,
            11 => TextKey::SelectAll,
            _ => return None,
        })
    }
}
