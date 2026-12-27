//! `myas3.controls.WatermarkTextInput`：空值时显示水印文字的输入框模型。
//!
//! 移植自 AS3 的状态机：`text` getter 在显示水印时返回空串；失焦且为空时
//! 显示水印并改用 `watermarkColor`（缺省 `0x808080`），获焦时恢复原色。
//! 渲染层仍使用 `mx.controls.TextInput`，本模型只负责文本/颜色状态。

pub const DEFAULT_WATERMARK_COLOR: u32 = 0x808080;

#[derive(Clone, Debug, PartialEq)]
pub struct WatermarkTextInput {
    raw_text: String,
    watermark_text: String,
    text_is_watermark: bool,
    old_color: u32,
    focused: bool,
    color: u32,
    /// `watermarkColor` 样式值（`None` 表示未设置/无效）。
    watermark_color: Option<u32>,
}

impl WatermarkTextInput {
    pub fn new() -> Self {
        let mut input = Self {
            raw_text: String::new(),
            watermark_text: String::new(),
            text_is_watermark: false,
            old_color: 0x000000,
            focused: false,
            color: 0x000000,
            watermark_color: None,
        };
        input.old_color = input.color;
        input
    }

    /// 输入框当前显示的文本（水印状态下也是水印文字）。
    pub fn displayed_text(&self) -> &str {
        &self.raw_text
    }

    /// AS3 `text` getter：水印不是真实值时返回空串。
    pub fn text(&self) -> String {
        if !self.text_is_watermark && self.raw_text == self.watermark_text {
            String::new()
        } else {
            self.raw_text.clone()
        }
    }

    pub fn set_text(&mut self, value: &str) {
        self.text_is_watermark = value == self.watermark_text;
        if !self.focused && value.is_empty() {
            self.set_watermark();
        } else {
            self.raw_text = value.to_string();
            if self.color != self.old_color {
                self.color = self.old_color;
            }
        }
    }

    pub fn watermark_text(&self) -> &str {
        &self.watermark_text
    }
    pub fn set_watermark_text(&mut self, value: &str) {
        self.watermark_text = value.to_string();
        if self.text().is_empty() {
            self.set_watermark();
        }
    }

    pub fn color(&self) -> u32 {
        self.color
    }
    pub fn set_color(&mut self, color: u32) {
        self.color = color;
        self.old_color = color;
    }
    pub fn set_watermark_color_style(&mut self, color: Option<u32>) {
        self.watermark_color = color;
    }
    pub fn is_focused(&self) -> bool {
        self.focused
    }
    pub fn is_showing_watermark(&self) -> bool {
        !self.watermark_text.is_empty() && self.raw_text == self.watermark_text
    }

    pub fn focus_in(&mut self) {
        self.focused = true;
        if !self.text_is_watermark && self.raw_text == self.watermark_text {
            // AS3 走 setter：`text = ""`（此时 text_is_watermark 变为 false）
            self.set_text("");
        }
        self.color = self.old_color;
    }

    pub fn focus_out(&mut self) {
        self.text_is_watermark = self.raw_text == self.watermark_text;
        if self.raw_text.is_empty() {
            self.set_watermark();
        }
        self.focused = false;
    }

    fn set_watermark(&mut self) {
        // 与 AS3 一致：setWatermark 只写文本与颜色，不置 _textIsWatermark
        // （该标志由 setter / focus_out 按文本是否等于水印文本维护）。
        self.raw_text = self.watermark_text.clone();
        self.set_watermark_color();
    }

    fn set_watermark_color(&mut self) {
        let color = self.watermark_color.unwrap_or(DEFAULT_WATERMARK_COLOR);
        if self.color != color {
            self.color = color;
        }
    }
}

impl Default for WatermarkTextInput {
    fn default() -> Self {
        Self::new()
    }
}