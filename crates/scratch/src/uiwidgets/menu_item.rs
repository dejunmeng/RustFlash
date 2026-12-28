//! `uiwidgets/MenuItem.as` 的 Rust 移植：菜单项/分隔线。
//!
//! 原版继承 `Sprite` 并保存 `menu:Menu` 引用回调 `menu.selected(selection)`；
//! Rust 侧改为保存 `menu_color`/`item_height` 数据副本，点击时由
//! [`MenuItem::mouse_up`] 把选择值交给调用方或传入的 [`Menu`]。

use crate::css;
use crate::translation::Translator;
use crate::utils::color::Color;
use crate::watchers::{approx_text_height, approx_text_width};

/// 菜单项分隔线标签。
pub const SEPARATOR_LABEL: &str = "---";
/// 禁用项文字颜色（6316128）。
pub const DISABLED_TEXT_COLOR: i32 = 6_316_128;

#[derive(Clone, Debug)]
pub struct MenuItem {
    /// 原版私有 `menu:Menu`：这里保留构造时的菜单配色/行高。
    pub menu_color: i32,
    pub menu_item_height: f64,
    /// 显示文本（分隔线为 `"---"`；空字符串表示无 label，对应分隔线）。
    pub label: String,
    /// 原版 `label` 为 null（分隔线）时为 true。
    pub is_separator: bool,
    /// 原版 `selection:Object`（`param3 == null ? param2 : param3`）。
    pub selection: String,
    /// `selection` 是否为函数（`addItem` 第三参数传入回调）。
    pub selection_is_function: bool,
    /// `param4`：为 false 时不注册鼠标监听（禁用项/普通文本）。
    pub enabled: bool,
    pub label_text: String,
    pub label_x: f64,
    pub label_y: f64,
    pub label_width: f64,
    pub label_height: f64,
    pub label_text_color: i32,
    pub base_color: i32,
    pub highlighted: bool,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub hovered: bool,
    pub clicks: u32,
}

impl MenuItem {
    /// 对应 `new MenuItem(menu, label, selection, enabled)`。
    pub fn new(
        menu_color: i32,
        menu_item_height: f64,
        label: &str,
        selection: Option<&str>,
        selection_is_function: bool,
        enabled: bool,
    ) -> Self {
        let is_separator = label == SEPARATOR_LABEL;
        let sel = match selection {
            Some(s) => s.to_string(),
            None => label.to_string(),
        };
        if is_separator {
            return Self {
                menu_color,
                menu_item_height,
                label: String::new(),
                is_separator: true,
                selection: sel,
                selection_is_function,
                enabled,
                label_text: String::new(),
                label_x: 10.0,
                label_y: 0.0,
                label_width: 0.0,
                label_height: 0.0,
                label_text_color: if enabled {
                    css::WHITE
                } else {
                    DISABLED_TEXT_COLOR
                },
                // 分隔线无 label：`setBaseColor` 使用 `menu.color` 亮度 0.5
                base_color: Self::color_with_brightness(menu_color, 0.5),
                highlighted: false,
                x: 0.0,
                y: 0.0,
                w: 0.0,
                h: 1.0,
                hovered: false,
                clicks: 0,
            };
        }
        let text_color = if enabled {
            css::WHITE
        } else {
            DISABLED_TEXT_COLOR
        };
        let lw = approx_text_width(label, css::MENU_FONT_SIZE, false) as f64;
        let lh = approx_text_height(css::MENU_FONT_SIZE) as f64;
        let w = lw + 2.0 * 10.0;
        let h = lh.max(menu_item_height);
        let mut item = Self {
            menu_color,
            menu_item_height,
            label: label.to_string(),
            is_separator: false,
            selection: sel,
            selection_is_function,
            enabled,
            label_text: label.to_string(),
            label_x: 10.0,
            label_y: 0.0,
            label_width: lw,
            label_height: lh,
            label_text_color: text_color,
            base_color: menu_color,
            highlighted: false,
            x: 0.0,
            y: 0.0,
            w,
            h,
            hovered: false,
            clicks: 0,
        };
        item.set_base_color(menu_color);
        item
    }

    /// 对应 `setWidthHeight(w, itemHeight)`。
    pub fn set_width_height(&mut self, width: f64, height: f64) {
        self.w = width;
        self.h = 1.0;
        if !self.is_separator {
            self.h = self.label_height.max(height);
            self.label_y = 0.0_f64.max((self.h - self.label_height) / 2.0);
        }
        self.set_base_color(self.menu_color);
    }

    pub fn get_label(&self) -> &str {
        if self.is_separator {
            ""
        } else {
            &self.label_text
        }
    }

    /// 对应 `translate()`：通过 `Translator.map` 翻译标签文本。
    pub fn translate(&mut self) {
        if !self.is_separator {
            self.label_text = Translator::map(&self.label_text);
            self.label_width =
                approx_text_width(&self.label_text, css::MENU_FONT_SIZE, false) as f64;
            self.label_height = approx_text_height(css::MENU_FONT_SIZE) as f64;
        }
    }

    /// 对应 `selectedColorFrom(param1)`。
    pub fn selected_color_from(color: i32) -> i32 {
        let hsv = Color::rgb2hsv(color as f64);
        let mut s = hsv[1];
        let mut v = 0.9;
        if s > 0.5 {
            s = 0.3;
            v = 1.0;
        }
        Color::from_hsv(hsv[0], s, v)
    }

    /// 对应 `colorWithBrightness(param1, param2)`。
    pub fn color_with_brightness(color: i32, brightness: f64) -> i32 {
        let hsv = Color::rgb2hsv(color as f64);
        Color::from_hsv(hsv[0], hsv[1], brightness)
    }

    fn set_base_color(&mut self, color: i32) {
        if self.is_separator {
            self.base_color = Self::color_with_brightness(self.menu_color, 0.5);
        } else {
            self.base_color = color;
        }
    }

    /// 对应 `setHighlight(param1)`。
    pub fn set_highlight(&mut self, highlight: bool) {
        self.highlighted = highlight;
        let base = if highlight {
            Self::selected_color_from(self.menu_color)
        } else {
            self.menu_color
        };
        self.set_base_color(base);
        self.label_text_color = if highlight {
            Self::color_with_brightness(self.menu_color, 0.3)
        } else {
            css::WHITE
        };
    }

    pub fn mouse_over(&mut self) {
        if !self.enabled || self.is_separator {
            return;
        }
        self.hovered = true;
        self.set_highlight(true);
    }

    pub fn mouse_out(&mut self) {
        if !self.enabled || self.is_separator {
            return;
        }
        self.hovered = false;
        self.set_highlight(false);
    }

    /// 返回点击产生的选择值（仅启用项；分隔线不响应）。
    pub fn mouse_up(&mut self) -> Option<(String, bool)> {
        if !self.enabled || self.is_separator {
            return None;
        }
        self.clicks += 1;
        Some((self.selection.clone(), self.selection_is_function))
    }
}
