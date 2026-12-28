//! `uiwidgets/Button.as` 的 Rust 移植：带渐变/纯色背景的文字或图标按钮。
//!
//! 原版通过 `action:Function` 回调执行点击动作；无闭包存储时用
//! [`Button::action`] 保存动作标识字符串，鼠标松开时由 [`Button::mouse_up`] /
//! [`Button::click`] 返回该标识，由宿主派发。文字尺寸使用
//! `watchers::approx_text_width/height` 近似 Flash `TextField` 度量。
//!
//! 怪癖保留：
//! - `setColor` 每次都会调用 `setMinWidthHeight(5, 5)` 重算尺寸；
//! - 文字按钮高度固定 25；最小宽度 50；
//! - 鼠标悬停换成 `CSS.overColor` 并把文字颜色改为白色。

use crate::css;
use crate::watchers::{approx_text_height, approx_text_width};

/// `Button.labelOrIcon`：文字或图标占位。
#[derive(Clone, Debug, PartialEq)]
pub enum ButtonContent {
    Label(String),
    /// 图标资源名与尺寸（无位图资源，尺寸由调用方给出）。
    Icon { name: String, width: f64, height: f64 },
}

/// `Button.color:Object`：`CSS.titleBarColors` 渐变或纯色。
#[derive(Clone, Debug, PartialEq)]
pub enum ButtonColor {
    Gradient,
    Flat(i32),
}

#[derive(Clone, Debug)]
pub struct Button {
    pub content: ButtonContent,
    /// 内容在按钮内的偏移（对应 labelOrIcon.x/y）。
    pub content_x: f64,
    pub content_y: f64,
    /// 文字颜色（仅文字按钮有效）。
    pub text_color: i32,
    pub color: ButtonColor,
    pub min_width: f64,
    /// 动作标识（替代原版 `action:Function`）。
    pub action: Option<String>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub mouse_enabled: bool,
    pub mouse_is_over: bool,
    pub pressed: bool,
    /// ProcedureSpecEditor 的图标按钮记录 (BlockShape 类型, 颜色 u32, 宽, 高)。
    pub icon_shape: Option<(i32, u32, i32, i32)>,
}

impl Button {
    /// 对应 `new Button(label, action)`；`action` 为可选的命名动作标识。
    pub fn new(label: impl Into<String>, action: Option<&str>) -> Self {
        let mut b = Self {
            content: ButtonContent::Label(label.into()),
            content_x: 0.0,
            content_y: 0.0,
            text_color: css::BUTTON_LABEL_COLOR,
            color: ButtonColor::Gradient,
            min_width: 50.0,
            action: action.map(|s| s.to_string()),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            mouse_enabled: true,
            mouse_is_over: false,
            pressed: false,
            icon_shape: None,
        };
        b.set_min_width_height(0.0, 0.0);
        b.set_color(ButtonColor::Gradient);
        b.x = 0.0;
        b.y = 0.0;
        b
    }

    pub fn label(&self) -> Option<&str> {
        match &self.content {
            ButtonContent::Label(s) => Some(s),
            ButtonContent::Icon { .. } => None,
        }
    }

    /// 对应 `addLabel`：无字体度量，使用近似宽度。
    fn make_label(text: String) -> (ButtonContent, f64, f64) {
        let w = approx_text_width(&text, 12, false) as f64;
        let h = approx_text_height(12) as f64;
        (ButtonContent::Label(text), w, h)
    }

    /// 对应 `setLabel`：文字按钮更新文本；图标按钮换回文字标签。
    pub fn set_label(&mut self, label: impl Into<String>) {
        match &self.content {
            ButtonContent::Label(_) => {
                self.content = ButtonContent::Label(label.into());
                self.set_min_width_height(0.0, 0.0);
            }
            ButtonContent::Icon { .. } => {
                let (content, _, _) = Self::make_label(label.into());
                self.content = content;
                self.set_min_width_height(0.0, 0.0);
            }
        }
    }

    /// 对应 `setIcon`：设置图标占位（无位图资源）。
    pub fn set_icon(&mut self, name: impl Into<String>, width: f64, height: f64) {
        self.content = ButtonContent::Icon {
            name: name.into(),
            width,
            height,
        };
        self.set_min_width_height(0.0, 0.0);
    }

    /// 对应 `setMinWidthHeight`：按内容自动计算宽高并重算渐变色框几何。
    pub fn set_min_width_height(&mut self, mut width: f64, mut height: f64) {
        match &self.content {
            ButtonContent::Label(s) => {
                let lw = approx_text_width(s, 12, false) as f64;
                let lh = approx_text_height(12) as f64;
                width = self.min_width.max(lw + 11.0);
                height = 25.0;
                self.content_x = (width - lw) / 2.0;
                self.content_y = (height - lh) / 2.0;
            }
            ButtonContent::Icon {
                width: iw,
                height: ih,
                ..
            } => {
                width = width.max(self.min_width.max(iw + 12.0));
                height = height.max(ih + 11.0);
                self.content_x = (width - iw) / 2.0;
                self.content_y = (height - ih) / 2.0;
            }
        }
        self.width = width;
        self.height = height;
    }

    /// 对应私有 `setColor(param1)`：切换渐变/纯色背景并重算尺寸与文字颜色。
    pub fn set_color(&mut self, color: ButtonColor) {
        let is_over = color == ButtonColor::Flat(css::OVER_COLOR);
        self.color = color;
        if matches!(self.content, ButtonContent::Label(_)) {
            self.text_color = if is_over {
                css::WHITE
            } else {
                css::BUTTON_LABEL_COLOR
            };
        }
        self.set_min_width_height(5.0, 5.0);
    }

    pub fn mouse_over(&mut self) {
        self.mouse_is_over = true;
        self.set_color(ButtonColor::Flat(css::OVER_COLOR));
    }

    pub fn mouse_out(&mut self) {
        self.mouse_is_over = false;
        self.set_color(ButtonColor::Gradient);
    }

    pub fn mouse_down(&mut self) {
        self.pressed = true;
        self.mouse_is_over = true;
    }

    /// 对应 `mouseUp`：触发动作标识并停止事件传播；返回动作标识。
    pub fn mouse_up(&mut self) -> Option<String> {
        self.pressed = false;
        if !self.mouse_enabled {
            return None;
        }
        self.action.clone()
    }

    /// 对应 `click()`：直接触发动作（不要求先前按下）。
    pub fn click(&mut self) -> Option<String> {
        if !self.mouse_enabled {
            return None;
        }
        self.action.clone()
    }

    pub fn right(&self) -> f64 {
        self.x + self.width
    }
    pub fn bottom(&self) -> f64 {
        self.y + self.height
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_size_colors_and_action() {
        let mut b = Button::new("Save", Some("save"));
        // "Save" 约 4*7=28 宽 -> max(50,28+11)=50；高度 25
        assert_eq!(b.width, 50.0);
        assert_eq!(b.height, 25.0);
        assert_eq!(b.text_color, css::BUTTON_LABEL_COLOR);
        assert_eq!(b.label(), Some("Save"));
        b.mouse_over();
        assert!(b.mouse_is_over);
        assert_eq!(b.text_color, css::WHITE);
        assert_eq!(b.color, ButtonColor::Flat(css::OVER_COLOR));
        // 悬停重算尺寸：setMinWidthHeight(5,5) 对文字按钮仍为 50x25
        assert_eq!(b.width, 50.0);
        b.mouse_out();
        assert_eq!(b.text_color, css::BUTTON_LABEL_COLOR);
        assert_eq!(b.color, ButtonColor::Gradient);
        assert_eq!(b.mouse_up(), Some("save".to_string()));
        assert_eq!(b.click(), Some("save".to_string()));
        b.mouse_enabled = false;
        assert_eq!(b.mouse_up(), None);
        // 长标签宽度 = labelWidth + 11
        b.set_label("A Very Long Button Label");
        let lw = approx_text_width("A Very Long Button Label", 12, false) as f64;
        assert_eq!(b.width, lw + 11.0);
        // 图标按钮：宽 max(50, iw+12)，高 max(param2, ih+11)
        b.set_icon("iconName", 10.0, 10.0);
        assert_eq!((b.width, b.height), (50.0, 21.0));
    }
}
