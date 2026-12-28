//! `IconButton.as` 的 Rust 移植（状态模型部分）。
//!
//! 原版按钮位图来自 `assets/Resources`；资源缺失时无法确定真实宽高，
//! 这里保存位置/尺寸与开关状态。点击回调改为由调用方读取 [`IconButton::last_shift_key`]
//! 并在 [`IconButton::click`] 返回 `true` 时执行对应动作。
//!
//! `setLabel` 生成的文字按钮（TopBar/ImagesPart/SoundsPart）按 `CSS.topBarButtonFormat`
//! （12 号粗体）用 `approx_text_*` 估算图像尺寸，箭头占额外 14 像素宽。

use crate::watchers::{approx_text_height, approx_text_width};

/// `setLabel` 的标题/颜色记录（原版生成 on/off 两个 Label Sprite）。
#[derive(Clone, Debug, PartialEq)]
pub struct IconButtonLabel {
    pub text: String,
    pub color: i32,
    pub over_color: i32,
    pub has_arrow: bool,
    pub bold: bool,
}

#[derive(Clone, Debug)]
pub struct IconButton {
    /// 原版 `onImage`/`offImage` 资源名或标签（如 `"playSnd"`）。
    pub action: String,
    pub is_radio_button: bool,
    pub is_momentary: bool,
    pub last_shift_key: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub button_is_on: bool,
    pub mouse_is_over: bool,
    pub alpha: f64,
    pub visible: bool,
    pub mouse_enabled: bool,
    pub act_on_mouse_up: bool,
    pub mouseover_disabled: bool,
    /// 原版 `setImage` 传入的资源名/标签；`setLabel` 会同时设置文本记录。
    pub image_name: Option<String>,
    pub label: Option<IconButtonLabel>,
}

impl IconButton {
    /// 对应 `new IconButton(null, image, offImage, isRadioButton)`。
    /// 位图缺失，`width/height` 使用默认占位尺寸（调用方可直接改字段）。
    pub fn new(action: impl Into<String>, width: f64, height: f64, is_radio: bool) -> Self {
        Self {
            action: action.into(),
            is_radio_button: is_radio,
            is_momentary: false,
            last_shift_key: false,
            x: 0.0,
            y: 0.0,
            width,
            height,
            button_is_on: false,
            mouse_is_over: false,
            alpha: 1.0,
            visible: true,
            mouse_enabled: true,
            act_on_mouse_up: false,
            mouseover_disabled: false,
            image_name: None,
            label: None,
        }
    }

    /// 对应 `setImage(name)`：仅记录资源名并按占位/已知尺寸设定大小。
    pub fn set_image(&mut self, name: impl Into<String>, width: f64, height: f64) {
        self.image_name = Some(name.into());
        self.width = width;
        self.height = height;
    }

    /// 对应 `setLabel(text, color, overColor, bold=false)`：
    /// 以 12 号粗体估算文字尺寸（箭头额外 +14 宽），并置 `isMomentary=true`。
    pub fn set_label(
        &mut self,
        text: &str,
        color: i32,
        over_color: i32,
        bold: bool,
    ) {
        let tw = approx_text_width(text, 12, true) as f64;
        let th = (approx_text_height(12) as f64).max(12.0);
        let w = tw + if bold { 14.0 } else { 0.0 };
        self.image_name = Some(text.to_string());
        self.label = Some(IconButtonLabel {
            text: text.to_string(),
            color,
            over_color,
            has_arrow: bold,
            bold: true,
        });
        self.width = w.max(10.0);
        self.height = th.max(10.0);
        self.is_momentary = true;
    }

    pub fn act_on_mouse_up(&mut self) {
        self.act_on_mouse_up = true;
    }

    pub fn disable_mouseover(&mut self) {
        self.mouseover_disabled = true;
    }

    pub fn turn_off(&mut self) {
        if !self.button_is_on {
            return;
        }
        self.button_is_on = false;
        self.redraw();
    }

    pub fn turn_on(&mut self) {
        if self.button_is_on {
            return;
        }
        self.button_is_on = true;
        self.redraw();
    }

    pub fn set_on(&mut self, on: bool) {
        if on {
            self.turn_on();
        } else {
            self.turn_off();
        }
    }

    pub fn is_on(&self) -> bool {
        self.button_is_on
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }

    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }

    pub fn is_disabled(&self) -> bool {
        self.alpha < 1.0
    }

    pub fn set_disabled(&mut self, disabled: bool, disabled_alpha: f64) {
        self.alpha = if disabled { disabled_alpha } else { 1.0 };
        self.mouse_enabled = !disabled;
    }

    /// 对应鼠标按下（`mouseDown`）：切换状态并在瞬时按钮时复位。
    /// 返回是否应触发 `clickFunction`。
    pub fn click(&mut self, shift_key: bool) -> bool {
        if self.is_disabled() {
            return false;
        }
        if self.is_radio_button {
            if self.button_is_on {
                return false;
            }
            // 原版会把同级其它 radio 按钮关掉；由容器（如 SoundEditor）负责。
        }
        self.button_is_on = !self.button_is_on;
        self.redraw();
        self.last_shift_key = shift_key;
        let clicked = true;
        if self.is_momentary {
            self.button_is_on = false;
        } else {
            self.mouse_is_over = false;
        }
        self.redraw();
        clicked
    }

    pub fn mouse_over(&mut self) {
        if !self.is_disabled() && !self.mouseover_disabled {
            self.mouse_is_over = true;
            self.redraw();
        }
    }

    pub fn mouse_out(&mut self) {
        if !self.is_disabled() && !self.mouseover_disabled {
            self.mouse_is_over = false;
            self.redraw();
        }
    }

    fn redraw(&mut self) {
        // 视觉层由未来渲染器读取 button_is_on / mouse_is_over；原版还会
        // 按图像宽高重设命中区域为 max(10,width) x max(10,height)。
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn icon_button_state_machine() {
        let mut b = IconButton::new("playSnd", 24.0, 24.0, true);
        b.x = 10.0;
        b.y = 20.0;
        assert_eq!((b.right(), b.bottom()), (34.0, 44.0));
        b.is_momentary = true;
        assert!(b.click(true));
        assert!(b.last_shift_key);
        assert!(!b.is_on()); // momentary 复位
        b.is_momentary = false;
        assert!(b.click(false));
        assert!(b.is_on());
        // radio 已开启时再次点击不触发
        assert!(!b.click(false));
        b.set_on(false);
        assert!(!b.is_on());
        b.set_disabled(true, 0.5);
        assert!(b.is_disabled());
        assert!(!b.click(false));
    }
}
