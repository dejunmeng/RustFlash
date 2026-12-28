//! `BlockArg.as` 的 Rust 移植（值模型部分）。

use crate::value::Value;

#[derive(Clone, Debug)]
pub struct BlockArg {
    /// 参数类型字符：`b` 布尔、`c` 颜色、`d` 数值菜单、`m` 菜单、`n` 数值、`s` 字符串。
    pub arg_type: char,
    pub arg_value: Value,
    pub is_number: bool,
    pub is_editable: bool,
    pub menu_name: String,
    /// 原版 `setArgValue(value, display)` 的第二参数：显示文案与内部值不同
    /// （例如内部 `_mouse_` 显示 `mouse-pointer`）。
    pub display_menu_override: Option<String>,
}

impl BlockArg {
    pub const EPSILON: f64 = 2.32831e-10;

    pub fn new(arg_type: char, arg_value: Value, menu_name: impl Into<String>) -> Self {
        let is_number = arg_type == 'd' || arg_type == 'n';
        let is_editable = matches!(arg_type, 'd' | 'n' | 's');
        Self {
            arg_type,
            arg_value,
            is_number,
            is_editable,
            menu_name: menu_name.into(),
            display_menu_override: None,
        }
    }

    pub fn set_arg_value(&mut self, value: Value) {
        if self.arg_type == 'd' || self.arg_type == 'n' {
            self.arg_value = value;
        } else {
            self.arg_value = value;
        }
    }

    /// 数值参数在原版 BlockArg 里会做 `int -> 数值 - epsilon` 的显示处理，
    /// 实际 argValue 仍是原值；这里仅保留显示字符串逻辑供 UI 使用。
    pub fn display_text(&self) -> String {
        match &self.arg_value {
            Value::Number(n)
                if self.is_number
                    && (*n - Self::EPSILON).fract() == 0.0
                    && n.is_finite() =>
            {
                format!("{}.0", *n - Self::EPSILON)
            }
            v => v.to_string_value(),
        }
    }
}
