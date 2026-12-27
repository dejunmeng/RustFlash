//! `myas3.controls.TextInputWatermark`：给任意文本控件挂水印的外部助手
//! （AS3 原版标注「这个不好使」，本移植按其意图实现可测试的状态逻辑）。
//!
//! 目标控件通过 [`WatermarkTarget`] 抽象访问：文本与 `color` /
//! `watermarkColor` 样式。获焦时清空水印文字、失焦为空时恢复水印。

pub trait WatermarkTarget {
    fn text(&self) -> String;
    fn set_text(&mut self, value: &str);
    fn get_style(&self, name: &str) -> Option<u32>;
    fn set_style(&mut self, name: &str, value: u32);
    /// `styleManager.isValidStyleValue` 的对应物：样式值是否为有效颜色。
    fn is_valid_style_value(value: Option<u32>) -> bool {
        value.is_some()
    }
}

pub const DEFAULT_WATERMARK_COLOR: u32 = 0x808080;

pub struct TextInputWatermark<T: WatermarkTarget> {
    target: Option<T>,
    watermark_text: String,
    text_is_watermark: bool,
    old_color: u32,
}

impl<T: WatermarkTarget> TextInputWatermark<T> {
    pub fn new() -> Self {
        Self {
            target: None,
            watermark_text: String::new(),
            text_is_watermark: false,
            old_color: 0x000000,
        }
    }

    pub fn target(&self) -> Option<&T> {
        self.target.as_ref()
    }

    pub fn set_target(&mut self, target: T) {
        let mut target = target;
        if target.text().is_empty() && !self.watermark_text.is_empty() {
            Self::apply_watermark(&mut target, &self.watermark_text, &mut self.old_color);
            self.text_is_watermark = true;
        }
        self.target = Some(target);
    }

    pub fn watermark_text(&self) -> &str {
        &self.watermark_text
    }
    pub fn set_watermark_text(&mut self, value: &str) {
        self.watermark_text = value.to_string();
        if let Some(target) = self.target.as_mut() {
            if target.text().is_empty() {
                Self::apply_watermark(target, &self.watermark_text, &mut self.old_color);
                self.text_is_watermark = true;
            }
        }
    }

    pub fn on_focus_in(&mut self) {
        if let Some(target) = self.target.as_mut() {
            if !self.text_is_watermark && target.text() == self.watermark_text {
                target.set_text("");
                self.text_is_watermark = false;
            }
            target.set_style("color", self.old_color);
        }
    }

    pub fn on_focus_out(&mut self) {
        if let Some(target) = self.target.as_mut() {
            self.text_is_watermark = target.text() == self.watermark_text;
            if target.text().is_empty() {
                Self::apply_watermark(target, &self.watermark_text, &mut self.old_color);
                self.text_is_watermark = true;
            }
        }
    }

    /// 对应 AS3 `value_commit`（`UPDATE_COMPLETE` 时的校验）。
    pub fn on_value_commit(&mut self) {
        if let Some(target) = self.target.as_mut() {
            if target.text().is_empty()
                || (self.text_is_watermark && target.text() == self.watermark_text)
            {
                Self::apply_watermark(target, &self.watermark_text, &mut self.old_color);
                self.text_is_watermark = true;
            } else if target.get_style("color") != Some(self.old_color) {
                target.set_style("color", self.old_color);
            }
        }
    }

    fn apply_watermark(target: &mut T, watermark: &str, old_color: &mut u32) {
        if old_color == &0 && target.get_style("color").is_some() {
            *old_color = target.get_style("color").unwrap();
        }
        target.set_text(watermark);
        let color = if T::is_valid_style_value(target.get_style("watermarkColor")) {
            target.get_style("watermarkColor").unwrap()
        } else {
            DEFAULT_WATERMARK_COLOR
        };
        if target.get_style("color") != Some(color) {
            target.set_style("color", color);
        }
    }
}

impl<T: WatermarkTarget> Default for TextInputWatermark<T> {
    fn default() -> Self {
        Self::new()
    }
}