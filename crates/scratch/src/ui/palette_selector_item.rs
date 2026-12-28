//! `ui/PaletteSelectorItem.as` 的 Rust 移植。
//!
//! 积木调色板左侧分类选择项（继承 `Sprite`）：文本标签 + 色条，选中时色条
//! 拉宽、文字变白加粗。无 Flash Graphics/TextField，绘制结果记录在字段中。
//! 文字尺寸使用 `watchers::approx_text_width/height` 近似。

use crate::css::{self, TextFormatSpec};
use crate::watchers::{approx_text_height, approx_text_width};

/// 色条绘制参数。
#[derive(Clone, Debug, PartialEq)]
pub struct SelectorItemDraw {
    /// `beginFill(65280, 0)` 透明命中区域。
    pub hit_color: u32,
    pub hit_alpha: f64,
    pub hit_rect: (f64, f64, f64, f64),
    pub bar_color: u32,
    pub bar_rect: (f64, f64, f64, f64),
}

pub struct PaletteSelectorItem {
    pub category_id: i32,
    pub label_text: String,
    pub label_format: TextFormatSpec,
    pub label_text_color: i32,
    pub label_x: f64,
    pub label_y: f64,
    pub label_width: f64,
    pub label_height: f64,
    pub is_selected: bool,
    pub color: u32,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    pub draw: Option<SelectorItemDraw>,
    pub graphics_cleared: u32,
}

impl PaletteSelectorItem {
    /// 对应 `new PaletteSelectorItem(categoryID, labelText, color)`。
    pub fn new(category_id: i32, label_text: &str, color: u32) -> Self {
        let mut item = Self {
            category_id,
            label_text: label_text.to_string(),
            label_format: TextFormatSpec::new(css::FONT, 12.0, css::OFF_COLOR, false),
            label_text_color: css::OFF_COLOR,
            label_x: 0.0,
            label_y: 0.0,
            label_width: approx_text_width(label_text, 12, false) as f64,
            label_height: approx_text_height(12) as f64,
            is_selected: false,
            color,
            width: 100.0,
            height: 0.0,
            x: 0.0,
            y: 0.0,
            draw: None,
            graphics_cleared: 0,
        };
        item.set_selected(false);
        item
    }

    /// 对应 `addLabel`：autoSize=LEFT，selectable=false。
    pub fn add_label(&mut self, text: &str) {
        self.label_text = text.to_string();
        self.label_width = approx_text_width(text, 12, false) as f64;
        self.label_height = approx_text_height(12) as f64;
    }

    /// 对应 `setSelected(param1)`。
    pub fn set_selected(&mut self, selected: bool) {
        let width = 100.0f64;
        let height = self.label_height + 2.0;
        let bar_x = 8.0f64;
        let bar_w_unselected = 7.0f64;
        self.is_selected = selected;
        let color = if selected { css::WHITE } else { css::OFF_COLOR };
        self.label_format = TextFormatSpec::new(css::FONT, 12.0, color, selected);
        self.label_text_color = color;
        self.label_x = 17.0;
        self.label_y = 1.0;
        self.height = height;
        self.width = width;
        // graphics.clear()
        self.graphics_cleared += 1;
        let hit_rect = (0.0, 0.0, width, height);
        let bar_rect = (
            bar_x,
            1.0,
            if selected {
                width - bar_x - 1.0
            } else {
                bar_w_unselected
            },
            height - 2.0,
        );
        self.draw = Some(SelectorItemDraw {
            hit_color: 65_280,
            hit_alpha: 0.0,
            hit_rect,
            bar_color: self.color,
            bar_rect,
        });
    }

    /// 鼠标悬停：选中项保持白色，否则用 `CSS.buttonLabelOverColor`。
    pub fn mouse_over(&mut self) {
        self.label_text_color = if self.is_selected {
            css::WHITE
        } else {
            css::BUTTON_LABEL_OVER_COLOR
        };
        self.label_format.color = self.label_text_color;
    }

    pub fn mouse_out(&mut self) {
        self.label_text_color = if self.is_selected {
            css::WHITE
        } else {
            css::OFF_COLOR
        };
        self.label_format.color = self.label_text_color;
    }

    /// 对应 `mouseUp`：原版通过 `parent as PaletteSelector` 调用 `select(categoryID)`。
    /// 这里返回 `category_id`，由容器 [`super::palette_selector::PaletteSelector`] 触发选择。
    pub fn mouse_up(&self) -> i32 {
        self.category_id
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
    fn selection_geometry_and_colors() {
        let mut item = PaletteSelectorItem::new(1, "Motion", 0x4A6CD4);
        assert!(!item.is_selected);
        assert_eq!(item.label_text_color, css::OFF_COLOR);
        let d = item.draw.as_ref().unwrap();
        assert_eq!(d.bar_rect.2, 7.0);
        assert_eq!(item.height, item.label_height + 2.0);
        item.mouse_over();
        assert_eq!(item.label_text_color, css::BUTTON_LABEL_OVER_COLOR);
        item.mouse_out();
        assert_eq!(item.label_text_color, css::OFF_COLOR);
        item.set_selected(true);
        assert_eq!(item.label_text_color, css::WHITE);
        assert!(item.label_format.bold);
        assert_eq!(item.draw.as_ref().unwrap().bar_rect.2, 91.0);
        item.mouse_over();
        assert_eq!(item.label_text_color, css::WHITE);
        assert_eq!(item.mouse_up(), 1);
    }
}
