//! `webcamui/CheckBox.as`：继承 `IconButton` 的 10×10 复选框。
//!
//! 无位图资源，保留两个状态图形（勾选/未勾选绘制记录）与 IconButton 行为。

use crate::uiwidgets::IconButton;

#[derive(Clone, Debug)]
pub struct CheckBox {
    pub button: IconButton,
    /// `true` 表示绘制勾选状态图形（AS3 构造只传给 IconButton，不保留引用）。
    pub checked_icon: bool,
}

impl CheckBox {
    pub fn new() -> Self {
        Self {
            button: IconButton::new("checkbox", 10.0, 10.0, false),
            checked_icon: true,
        }
    }

    pub fn click(&mut self, shift_key: bool) -> bool {
        self.button.click(shift_key)
    }

    /// 对应 `turnOff()`。
    pub fn turn_off(&mut self) {
        self.button.turn_off();
    }

    /// 对应 `turnOn()`。
    pub fn turn_on(&mut self) {
        self.button.turn_on();
    }

    pub fn is_on(&self) -> bool {
        self.button.is_on()
    }
    pub fn set_on(&mut self, v: bool) {
        self.button.set_on(v);
    }
    pub fn right(&self) -> f64 {
        self.button.right()
    }
    pub fn bottom(&self) -> f64 {
        self.button.bottom()
    }
}

impl Default for CheckBox {
    fn default() -> Self {
        Self::new()
    }
}
