//! `uiwidgets/EditableLabel.as` 的 Rust 移植：带圆角边框的可编辑文本标签。
//!
//! 原版用 `TextField` + `Shape` 绘制；无渲染层时保留文本内容、输入/可选择状态、
//! 边框几何与焦点/回车行为。`textChanged:Function` 改为动作标识字符串，
//! FOCUS_OUT 时记录到 [`EditableLabel::callbacks`]。文字度量用
//! `watchers::approx_text_height` 近似 `TextField.textHeight`（默认 13 号 → 16）。

use crate::css::{self, TextFormatSpec};
use crate::watchers::{approx_text_height, approx_text_width};

pub const BG_COLOR: i32 = 16_777_215;
pub const FRAME_COLOR: i32 = 10_922_155;

/// `flash.text.TextField` 的最小数据模型（EditableLabel 内嵌）。
#[derive(Clone, Debug, PartialEq)]
pub struct EditableTextField {
    pub text: String,
    pub default_format: TextFormatSpec,
    /// `TextFieldType.INPUT` 时为 true，否则 DYNAMIC。
    pub is_input: bool,
    pub selectable: bool,
    pub background: bool,
    pub background_color: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

/// `BevelFilter` 参数记录。
#[derive(Clone, Debug, PartialEq)]
pub struct BevelFilterSpec {
    pub angle: f64,
    pub shadow_alpha: f64,
    pub distance: f64,
    pub strength: f64,
    pub blur_x: f64,
    pub blur_y: f64,
}

#[derive(Clone, Debug)]
pub struct EditableLabel {
    pub default_format: TextFormatSpec,
    pub bg_color: i32,
    pub frame_color: i32,
    pub tf: EditableTextField,
    pub bezel_visible: bool,
    pub dynamic_bezel: bool,
    pub text_changed: Option<String>,
    pub callbacks: Vec<String>,
    pub bezel_width: f64,
    pub bezel_height: f64,
    pub bezel_corner_radius: f64,
    pub bezel_line_width: f64,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub filter: BevelFilterSpec,
    pub focus_cleared: bool,
    /// 显示对象 `visible`（原版 TextField.parent Sprite 可见性）。
    pub visible: bool,
}

impl EditableLabel {
    /// 对应 `new EditableLabel(textChanged, format=null)`。
    pub fn new(text_changed: Option<&str>, format: Option<TextFormatSpec>) -> Self {
        let default_format = TextFormatSpec::new(css::FONT, 13.0, 9_606_295, false);
        let fmt = format.unwrap_or(default_format.clone());
        let mut label = Self {
            default_format: default_format.clone(),
            bg_color: BG_COLOR,
            frame_color: FRAME_COLOR,
            tf: EditableTextField {
                text: String::new(),
                default_format: fmt,
                is_input: true,
                selectable: true,
                background: false,
                background_color: 10_526_975,
                x: 2.0,
                y: 1.0,
                width: 0.0,
                height: 0.0,
            },
            bezel_visible: true,
            dynamic_bezel: false,
            text_changed: text_changed.map(|s| s.to_string()),
            callbacks: Vec::new(),
            bezel_width: 0.0,
            bezel_height: 0.0,
            bezel_corner_radius: 7.0,
            bezel_line_width: 0.5,
            width: 0.0,
            height: 0.0,
            x: 0.0,
            y: 0.0,
            filter: BevelFilterSpec {
                angle: 225.0,
                shadow_alpha: 0.5,
                distance: 2.0,
                strength: 0.5,
                blur_x: 2.0,
                blur_y: 2.0,
            },
            focus_cleared: false,
            visible: true,
        };
        // 构造顺序：addField -> setWidth(100)
        label.set_width(100.0);
        label
    }

    pub fn text_height(&self) -> f64 {
        approx_text_height(self.tf.default_format.size as i32) as f64
    }

    pub fn text_width(&self) -> f64 {
        approx_text_width(
            &self.tf.text,
            self.tf.default_format.size as i32,
            self.tf.default_format.bold,
        ) as f64
    }

    /// 对应 `setWidth(width)`：高度 = `tf.textHeight + 5`，圆角 7。
    pub fn set_width(&mut self, width: f64) {
        let h = self.text_height() + 5.0;
        self.bezel_width = width;
        self.bezel_height = h;
        self.tf.width = width - 3.0;
        self.tf.height = h - 1.0;
        self.width = width;
        self.height = h;
    }

    /// 对应 `contents()`。
    pub fn contents(&self) -> &str {
        &self.tf.text
    }

    /// 对应 `setContents(param1)`。
    pub fn set_contents(&mut self, value: &str) {
        self.tf.text = value.to_string();
    }

    /// 对应 `setEditable(param1)`。
    pub fn set_editable(&mut self, editable: bool) {
        self.tf.is_input = editable;
        self.tf.selectable = editable;
        self.bezel_visible = editable;
    }

    /// 对应 `useDynamicBezel(param1)`。
    pub fn use_dynamic_bezel(&mut self, value: bool) {
        self.dynamic_bezel = value;
        self.bezel_visible = !self.dynamic_bezel;
    }

    /// 对应 `focusChange(event)`：`focus_in` 为 FOCUS_IN；`stage_focus_is_tf`
    /// 表示 `root.stage.focus == this.tf`。
    pub fn focus_change(&mut self, focus_in: bool, stage_focus_is_tf: bool) {
        if self.dynamic_bezel {
            self.bezel_visible = stage_focus_is_tf && self.tf.is_input;
        }
        if !focus_in {
            if let Some(cb) = self.text_changed.clone() {
                self.callbacks.push(cb);
            }
        }
    }

    /// 对应 `keystroke(event)`：charCode 10/13 清除焦点并停止传播。
    pub fn keystroke(&mut self, char_code: u32) -> bool {
        if char_code == 10 || char_code == 13 {
            self.focus_cleared = true;
            true
        } else {
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn width_contents_editable_focus_and_keystroke() {
        let mut l = EditableLabel::new(Some("changed"), None);
        assert_eq!(l.default_format.size, 13.0);
        assert_eq!(l.default_format.color, 9_606_295);
        // setWidth(100)：h = approx_text_height(13) + 5 = 16+5 = 21
        assert_eq!(l.text_height(), 16.0);
        assert_eq!(l.width, 100.0);
        assert_eq!(l.height, 21.0);
        assert_eq!(l.bezel_width, 100.0);
        assert_eq!(l.bezel_height, 21.0);
        assert_eq!(l.bezel_corner_radius, 7.0);
        assert_eq!(l.tf.width, 97.0);
        assert_eq!(l.tf.height, 20.0);
        assert_eq!(l.tf.x, 2.0);
        assert_eq!(l.tf.y, 1.0);
        assert_eq!(l.filter.angle, 225.0);
        assert_eq!(l.contents(), "");
        l.set_contents("Hello World");
        assert_eq!(l.contents(), "Hello World");
        assert_eq!(
            l.text_width(),
            approx_text_width("Hello World", 13, false) as f64
        );
        // 可编辑切换
        l.set_editable(false);
        assert!(!l.tf.is_input);
        assert!(!l.tf.selectable);
        assert!(!l.bezel_visible);
        l.set_editable(true);
        assert!(l.bezel_visible);
        // 动态边框
        l.use_dynamic_bezel(true);
        assert!(!l.bezel_visible);
        l.focus_change(true, false);
        assert!(!l.bezel_visible);
        l.focus_change(true, true);
        assert!(l.bezel_visible);
        // DYNAMIC 时即使焦点在 tf 上也 false
        l.tf.is_input = false;
        l.focus_change(true, true);
        assert!(!l.bezel_visible);
        l.focus_change(false, false);
        assert_eq!(l.callbacks, vec!["changed".to_string()]);
        // 回车
        assert!(!l.keystroke(65));
        assert!(!l.focus_cleared);
        assert!(l.keystroke(13));
        assert!(l.focus_cleared);
        assert!(l.keystroke(10));
    }
}
