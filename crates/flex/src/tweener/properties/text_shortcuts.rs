//! `caurina.transitions.properties.TextShortcuts`：文本格式模型。
//!
//! `textFormat` 拆分为子属性（`size`、`color` 的 r/g/b、`indent`、
//! `leading`、`leftMargin`、`rightMargin`、`letterSpacing`）；
//! 数值子属性可直接补间。

use super::super::tween::TweenTarget;
use super::super::tweener::Tweener as Engine;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct TextFormat {
    pub font: String,
    pub size: f64,
    pub color: u32,
    pub bold: bool,
    pub italic: bool,
    pub underline: bool,
    pub align: String,
    pub left_margin: f64,
    pub right_margin: f64,
    pub leading: f64,
    pub indent: f64,
    pub letter_spacing: f64,
}

#[derive(Clone, Debug, Default)]
pub struct TextState {
    pub text: String,
    pub format: TextFormat,
}

impl TextState {
    pub fn new(text: &str) -> Self {
        Self {
            text: text.to_string(),
            format: TextFormat::default(),
        }
    }
}

impl TweenTarget for TextState {
    fn get_property(&self, name: &str) -> Option<f64> {
        Some(match name {
            "size" => self.format.size,
            "indent" => self.format.indent,
            "leading" => self.format.leading,
            "leftMargin" => self.format.left_margin,
            "rightMargin" => self.format.right_margin,
            "letterSpacing" => self.format.letter_spacing,
            "text_color_r" => ((self.format.color >> 16) & 0xFF) as f64,
            "text_color_g" => ((self.format.color >> 8) & 0xFF) as f64,
            "text_color_b" => (self.format.color & 0xFF) as f64,
            _ => return None,
        })
    }
    fn set_property(&mut self, name: &str, value: f64) {
        match name {
            "size" => self.format.size = value,
            "indent" => self.format.indent = value,
            "leading" => self.format.leading = value,
            "leftMargin" => self.format.left_margin = value,
            "rightMargin" => self.format.right_margin = value,
            "letterSpacing" => self.format.letter_spacing = value,
            "text_color_r" => {
                self.format.color = (self.format.color & 0x00FF_FFFF)
                    | ((value.round().clamp(0.0, 255.0) as u32) << 16)
            }
            "text_color_g" => {
                self.format.color = (self.format.color & 0xFF00_FFFF)
                    | ((value.round().clamp(0.0, 255.0) as u32) << 8)
            }
            "text_color_b" => {
                self.format.color =
                    (self.format.color & 0xFFFF_0000) | (value.round().clamp(0.0, 255.0) as u32)
            }
            _ => {}
        }
    }
}

/// 注册 `textFormat` 拆分器（拆为 `size` / `text_color_*` / 间距类属性）。
pub fn init(engine: &mut Engine) {
    engine.register_special_property_splitter(
        "textFormat",
        |_value| {
            [
                "size",
                "text_color_r",
                "text_color_g",
                "text_color_b",
                "indent",
                "leading",
                "leftMargin",
                "rightMargin",
                "letterSpacing",
            ]
            .iter()
            .map(|name| (name.to_string(), 0.0))
            .collect()
        },
        Vec::new(),
    );
}