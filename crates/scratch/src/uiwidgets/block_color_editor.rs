//! `uiwidgets/BlockColorEditor.as` 的 Rust 移植：积木类别颜色编辑器面板。
//!
//! 原版继承 `Sprite`，包含类别下拉菜单、HSV 三滑块/输入框、积木预览
//! `BlockShape` 以及 Load/Save/Apply 菜单按钮。无显示层/文件选择框，因此：
//! - `FileReferenceList.browse` 的文件选择结果由宿主读入文本后调用
//!   [`BlockColorEditor::load_colors_from_json`]；按钮点击只记录请求计数；
//! - `new FileReference().save(text, "scratch.colors")` 改为
//!   [`BlockColorEditor::save_colors_text`] 返回待保存字符串，并记录
//!   `last_saved_colors`/`save_file_name`；
//! - `Scratch.app.runtime.translationChanged(false)` 改为递增
//!   `translation_changed_requests`；
//! - 类别颜色写回 `specs::set_category_color`（运行时 `Specs.categories` 覆盖）。
//!
//! 保留的怪癖：
//! - 分类内侧的 `categoryMenu` 只为 `id > 0 && id <= 20` 的类别建项
//!   （排除 21/30 两个重复的 `Exension`），且调用 `addItem(name)` 不传选择值；
//! - `saveColors` 对 `Specs.categories` 中 `id != 0` 的**每一项**输出（含重复
//!   `Exension`），删除末尾 `,\n` 后追加 `\n}\n`；
//! - `update()` 中 `hue %= 360`（Flash `%` 对负数保持负号，再 `<0` 加 360）；
//! - 文本输入 `Number("")` 为 0、非法文本为 NaN（NaN 时不更新对应分量）；
//! - 构造函数先 `addHSVControls` 里 `setColor(3102117)`，随后
//!   `selectCategory("Motion")` 用 Motion 类别颜色覆盖。

use crate::blocks::block_shape::{BlockShape, CMD_SHAPE};
use crate::css;
use crate::json::Json;
use crate::specs;
use crate::ui::parts::ui_part::UIPart;
use crate::uiwidgets::editable_label::EditableLabel;
use crate::uiwidgets::icon_button::IconButton;
use crate::uiwidgets::menu::Menu;
use crate::uiwidgets::scrollbar::Scrollbar;
use crate::utils::color::Color;
use crate::watchers::{approx_text_height, approx_text_width};

/// 标签数据（`BlockColorEditor.makeLabel` 返回的 `TextField`）。
#[derive(Clone, Debug, PartialEq)]
pub struct EditorLabel {
    pub text: String,
    pub font_size: i32,
    pub color: i32,
    pub bold: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub selectable: bool,
    pub auto_size_left: bool,
}

impl EditorLabel {
    fn new(text: &str, size: i32, x: f64, y: f64, bold: bool) -> Self {
        Self {
            text: text.to_string(),
            font_size: size,
            color: css::TEXT_COLOR,
            bold,
            x,
            y,
            width: approx_text_width(text, size, bold) as f64,
            height: approx_text_height(size) as f64,
            selectable: false,
            auto_size_left: true,
        }
    }
    fn set_text(&mut self, text: &str) {
        self.text = text.to_string();
        self.width = approx_text_width(text, self.font_size, self.bold) as f64;
        self.height = approx_text_height(self.font_size) as f64;
    }
}

#[derive(Clone, Debug)]
pub struct BlockColorEditor {
    /// `base` Shape 绘制的背景尺寸与颜色。
    pub base_w: f64,
    pub base_h: f64,
    pub base_fill_color: i32,
    pub base_drawn: bool,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    /// Load/Save/Apply 按钮（`UIPart.makeMenuButton`）。
    pub load_button: IconButton,
    pub save_button: IconButton,
    pub apply_button: IconButton,
    pub load_button_click_requests: u32,
    pub save_button_click_requests: u32,
    pub apply_button_click_requests: u32,
    /// 标签列表顺序：0 `Category:`、1 类别名、2 积木预览文本、3 Hue、4 Sat.、5 Bri.。
    pub category_label: EditorLabel,
    pub category_name: EditorLabel,
    pub block_label: EditorLabel,
    pub hue_label: EditorLabel,
    pub sat_label: EditorLabel,
    pub bri_label: EditorLabel,
    pub labels: Vec<EditorLabel>,
    pub category_menu_open: bool,
    pub last_category_menu: Option<Menu>,
    pub block_shape: BlockShape,
    pub hue_box: EditableLabel,
    pub sat_box: EditableLabel,
    pub bri_box: EditableLabel,
    pub hue_slider: Scrollbar,
    pub sat_slider: Scrollbar,
    pub bri_slider: Scrollbar,
    pub hue: f64,
    pub sat: f64,
    pub bri: f64,
    pub translation_changed_requests: u32,
    pub last_saved_colors: Option<String>,
    pub save_file_name: Option<String>,
    pub load_file_requests: u32,
    pub loaded_colors_count: u32,
}

impl BlockColorEditor {
    /// 对应 `new BlockColorEditor()`。
    pub fn new() -> Self {
        let mut e = Self {
            base_w: 0.0,
            base_h: 0.0,
            base_fill_color: css::WHITE,
            base_drawn: false,
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            load_button: UIPart::make_menu_button(
                "Load",
                Some("loadColors"),
                false,
                css::TEXT_COLOR,
            ),
            save_button: UIPart::make_menu_button(
                "Save",
                Some("saveColors"),
                false,
                css::TEXT_COLOR,
            ),
            apply_button: UIPart::make_menu_button(
                "Apply",
                Some("apply"),
                false,
                css::TEXT_COLOR,
            ),
            load_button_click_requests: 0,
            save_button_click_requests: 0,
            apply_button_click_requests: 0,
            category_label: EditorLabel::new("Category:", 12, 120.0, 0.0, true),
            category_name: EditorLabel::new("More Blocks", 12, 185.0, 0.0, false),
            block_label: EditorLabel::new("", 11, 9.0, 33.0, false),
            hue_label: EditorLabel::new("Hue", 15, 35.0, 60.0, true),
            sat_label: EditorLabel::new("Sat.", 15, 110.0, 60.0, true),
            bri_label: EditorLabel::new("Bri.", 15, 185.0, 60.0, true),
            labels: Vec::new(),
            category_menu_open: false,
            last_category_menu: None,
            block_shape: BlockShape::new(CMD_SHAPE, specs::runtime_procedure_color() as u32),
            hue_box: EditableLabel::new(Some("hueTextChanged"), None),
            sat_box: EditableLabel::new(Some("satTextChanged"), None),
            bri_box: EditableLabel::new(Some("briTextChanged"), None),
            hue_slider: Scrollbar::new(10.0, 300.0),
            sat_slider: Scrollbar::new(10.0, 300.0),
            bri_slider: Scrollbar::new(10.0, 300.0),
            hue: 0.0,
            sat: 0.0,
            bri: 0.0,
            translation_changed_requests: 0,
            last_saved_colors: None,
            save_file_name: None,
            load_file_requests: 0,
            loaded_colors_count: 0,
        };
        // setWidthHeight(250,430)
        e.set_width_height(250.0, 430.0);
        e.add_buttons();
        e.add_category_selector();
        e.add_block_shape();
        e.add_hsv_controls();
        e.select_category("Motion");
        e
    }

    fn set_width_height(&mut self, width: f64, height: f64) {
        self.base_w = width;
        self.base_h = height;
        self.width = width;
        self.height = height;
        self.base_fill_color = css::WHITE;
        self.base_drawn = true;
    }

    fn add_buttons(&mut self) {
        self.load_button.x = 5.0;
        self.load_button.y = 0.0;
        self.save_button.x = 45.0;
        self.save_button.y = 0.0;
        self.apply_button.x = 120.0;
        self.apply_button.y = 31.0;
    }

    fn add_category_selector(&mut self) {
        self.category_label = EditorLabel::new("Category:", 12, 120.0, 0.0, true);
        self.category_name = EditorLabel::new("More Blocks", 12, 185.0, 0.0, false);
    }

    fn add_block_shape(&mut self) {
        self.block_shape = BlockShape::new(CMD_SHAPE, specs::runtime_procedure_color() as u32);
        self.block_shape.set_width_and_top_height(95, 22, true);
        self.block_shape.x = 5.0;
        self.block_shape.y = 30.0;
        let x = self.block_shape.x + 4.0;
        let y = self.block_shape.y + 3.0;
        self.block_label = EditorLabel::new("", 11, x, y, false);
        self.block_label.color = css::WHITE;
        self.block_label.bold = true;
        self.block_label.set_text("block color test");
        self.block_label.font_size = 11;
    }

    fn add_hsv_controls(&mut self) {
        self.hue_label = EditorLabel::new("Hue", 15, 35.0, 60.0, true);
        self.sat_label = EditorLabel::new("Sat.", 15, 110.0, 60.0, true);
        self.bri_label = EditorLabel::new("Bri.", 15, 185.0, 60.0, true);
        self.hue_box = EditableLabel::new(Some("hueTextChanged"), None);
        self.sat_box = EditableLabel::new(Some("satTextChanged"), None);
        self.bri_box = EditableLabel::new(Some("briTextChanged"), None);
        self.hue_box.set_width(50.0);
        self.sat_box.set_width(50.0);
        self.bri_box.set_width(50.0);
        self.hue_box.x = 25.0;
        self.sat_box.x = 100.0;
        self.bri_box.x = 175.0;
        self.hue_box.y = 85.0;
        self.sat_box.y = 85.0;
        self.bri_box.y = 85.0;
        self.hue_slider = Scrollbar::new(10.0, 300.0);
        self.sat_slider = Scrollbar::new(10.0, 300.0);
        self.bri_slider = Scrollbar::new(10.0, 300.0);
        self.hue_slider.x = self.hue_box.x + 20.0;
        self.sat_slider.x = self.sat_box.x + 20.0;
        self.bri_slider.x = self.bri_box.x + 20.0;
        self.hue_slider.y = self.hue_box.y + 30.0;
        self.sat_slider.y = self.hue_box.y + 30.0;
        self.bri_slider.y = self.hue_box.y + 30.0;
        self.set_color(3_102_117);
    }

    /// 重建标签列表（保持构造顺序）。
    pub fn rebuild_labels(&mut self) {
        self.labels = vec![
            self.category_label.clone(),
            self.category_name.clone(),
            self.block_label.clone(),
            self.hue_label.clone(),
            self.sat_label.clone(),
            self.bri_label.clone(),
        ];
    }

    /// 对应私有 `setCategoryColor(name, color)`。
    pub fn set_category_color(&mut self, name: &str, color: i32) {
        specs::set_category_color(name, color);
    }

    /// 对应 `apply(param1)`：把当前 HSV 颜色应用到当前类别并触发翻译刷新。
    pub fn apply(&mut self) -> i32 {
        let color = Color::from_hsv(self.hue, self.sat, self.bri);
        let name = self.category_name.text.clone();
        self.set_category_color(&name, color);
        self.translation_changed_requests += 1;
        self.apply_button_click_requests += 1;
        color
    }

    /// 对应 `loadColors(param1)`：无文件选择框，只记录打开文件选择请求。
    pub fn load_colors(&mut self) {
        self.load_file_requests += 1;
        self.load_button_click_requests += 1;
    }

    /// 替代 `FileReference` 读取回调：解析颜色 JSON 并应用。
    ///
    /// 原版使用 `JSON.parse(data.toString())` 后遍历键值调用
    /// `setCategoryColor`，再 `selectCategory(categoryName.text)` 与
    /// `translationChanged(false)`。这里兼容 `0xRRGGBB` 前缀（`saveColors`
    /// 输出的格式）。
    pub fn load_colors_from_json(&mut self, text: &str) -> Result<(), String> {
        let parsed = parse_color_json(text)?;
        for (name, color) in &parsed {
            self.set_category_color(name, *color);
            self.loaded_colors_count += 1;
        }
        let current = self.category_name.text.clone();
        self.select_category(&current);
        self.translation_changed_requests += 1;
        Ok(())
    }

    /// 对应 `saveColors(param1)` 的文本生成部分（`FileReference.save` 由宿主完成）。
    pub fn save_colors_text(&self) -> String {
        let mut out = String::from("{\n");
        for cat in specs::CATEGORIES {
            if cat.id != 0 {
                let color = specs::category_color(cat.id);
                out.push_str(&format!(
                    "  \"{}\": 0x{:x},\n",
                    cat.name, color
                ));
            }
        }
        let len = out.len();
        let trimmed = &out[..len - 2];
        format!("{}\n}}\n", trimmed)
    }

    /// 对应 `saveColors(param1)`：记录保存文本与文件名。
    pub fn save_colors(&mut self) -> String {
        let text = self.save_colors_text();
        self.last_saved_colors = Some(text.clone());
        self.save_file_name = Some("scratch.colors".to_string());
        self.save_button_click_requests += 1;
        text
    }

    /// 对应私有 `categoryRollover(event)`：`over=true` 为 MOUSE_OVER。
    pub fn category_rollover(&mut self, over: bool) {
        self.category_label.color = if over {
            css::BUTTON_LABEL_OVER_COLOR
        } else {
            css::TEXT_COLOR
        };
    }

    /// 对应私有 `categoryMenu(event)`：构建类别选择菜单并标记打开。
    /// 返回菜单（需宿主调用 `show_on_stage` 挂载）。
    pub fn category_menu(&mut self) -> Menu {
        let mut menu = Menu::new(Some("selectCategory"), 10_526_880, 28.0);
        for cat in specs::CATEGORIES {
            if cat.id > 0 && cat.id <= 20 {
                menu.add_item(cat.name, None, true);
            }
        }
        self.category_menu_open = true;
        self.last_category_menu = Some(menu.clone());
        menu
    }

    /// 对应私有 `selectCategory(name)`。
    pub fn select_category(&mut self, name: &str) {
        self.category_name.set_text(name);
        let entry = specs::entry_for_category(name);
        self.set_color(entry.2);
    }

    /// 对应私有 `setColor(color)`。
    pub fn set_color(&mut self, color: i32) {
        let hsv = Color::rgb2hsv(color as f64);
        self.hue = hsv[0];
        self.sat = hsv[1];
        self.bri = hsv[2];
        self.update();
    }

    /// 对应私有 `update()`：归一化 HSV、更新预览/输入框/滑块。
    pub fn update(&mut self) {
        self.hue %= 360.0;
        if self.hue < 0.0 {
            self.hue += 360.0;
        }
        self.sat = 0.0_f64.max(self.sat.min(1.0));
        self.bri = 0.0_f64.max(self.bri.min(1.0));
        let color = Color::from_hsv(self.hue, self.sat, self.bri);
        self.block_shape.set_color(color as u32);
        self.block_shape.redraw();
        self.hue_box
            .set_contents(&format!("{}", self.hue.round()));
        self.sat_box
            .set_contents(&format!("{}", (100.0 * self.sat).round()));
        self.bri_box
            .set_contents(&format!("{}", (100.0 * self.bri).round()));
        self.hue_slider.update(self.hue / 360.0, 0.08);
        self.sat_slider.update(self.sat, 0.08);
        self.bri_slider.update(self.bri, 0.08);
    }

    fn parse_number(s: &str) -> f64 {
        let t = s.trim();
        if t.is_empty() {
            return 0.0;
        }
        t.parse::<f64>().unwrap_or(f64::NAN)
    }

    /// 对应 `hueTextChanged()`。
    pub fn hue_text_changed(&mut self) {
        let v = Self::parse_number(self.hue_box.contents());
        if !v.is_nan() {
            self.hue = v;
        }
        self.update();
    }

    /// 对应 `satTextChanged()`。
    pub fn sat_text_changed(&mut self) {
        let v = Self::parse_number(self.sat_box.contents());
        if !v.is_nan() {
            self.sat = v / 100.0;
        }
        self.update();
    }

    /// 对应 `briTextChanged()`。
    pub fn bri_text_changed(&mut self) {
        let v = Self::parse_number(self.bri_box.contents());
        if !v.is_nan() {
            self.bri = v / 100.0;
        }
        self.update();
    }

    /// 对应 `setHue(param1)`：`hue = 360 * param`。
    pub fn set_hue(&mut self, fraction: f64) {
        self.hue = 360.0 * fraction;
        self.update();
    }

    /// 对应 `setSat(param1)`。
    pub fn set_sat(&mut self, value: f64) {
        self.sat = value;
        self.update();
    }

    /// 对应 `setBri(param1)`。
    pub fn set_bri(&mut self, value: f64) {
        self.bri = value;
        self.update();
    }

    /// 把三个 `Scrollbar` 的拖动回调值（`setHue/setSat/setBri`）同步应用到编辑器。
    pub fn sync_slider_callbacks(&mut self) -> (Option<f64>, Option<f64>, Option<f64>) {
        let h = self.hue_slider.take_scroll_value();
        let s = self.sat_slider.take_scroll_value();
        let b = self.bri_slider.take_scroll_value();
        if let Some(v) = h {
            self.set_hue(v);
        }
        if let Some(v) = s {
            self.set_sat(v);
        }
        if let Some(v) = b {
            self.set_bri(v);
        }
        (h, s, b)
    }
}

/// 解析 `{"Name": 0xRRGGBB, ...}` 或标准 JSON 数值。
fn parse_color_json(text: &str) -> Result<Vec<(String, i32)>, String> {
    if let Ok(json) = Json::parse(text) {
        if let Some(obj) = json.as_object() {
            let mut out = Vec::new();
            for (k, v) in obj {
                if let Some(n) = v.as_f64() {
                    out.push((k.clone(), n as i64 as i32));
                } else if let Some(s) = v.as_str() {
                    let c = parse_hex_or_dec(s)?;
                    out.push((k.clone(), c));
                } else {
                    return Err(format!("bad color for {}", k));
                }
            }
            return Ok(out);
        }
        return Err("not an object".to_string());
    }
    // 宽松解析 saveColors 输出的 0x 十六进制格式
    let mut out = Vec::new();
    let body = text
        .trim()
        .trim_start_matches('{')
        .trim_end_matches('}')
        .trim();
    for part in body.split(',') {
        let part = part.trim();
        if part.is_empty() {
            continue;
        }
        let (k, v) = part
            .split_once(':')
            .ok_or_else(|| "bad pair".to_string())?;
        let key = k.trim().trim_matches('"').to_string();
        let val = parse_hex_or_dec(v.trim())?;
        out.push((key, val));
    }
    Ok(out)
}

fn parse_hex_or_dec(s: &str) -> Result<i32, String> {
    let t = s.trim().trim_matches('"');
    if let Some(hex) = t.strip_prefix("0x").or_else(|| t.strip_prefix("0X")) {
        u32::from_str_radix(hex, 16)
            .map(|v| v as i32)
            .map_err(|e| e.to_string())
    } else {
        t.parse::<f64>()
            .map(|v| v as i64 as i32)
            .map_err(|e| e.to_string())
    }
}

impl Default for BlockColorEditor {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::blocks::block_shape::BlockShapeFilter;

    #[test]
    fn constructor_layout_labels_and_motion_category() {
        specs::reset_category_colors();
        let mut e = BlockColorEditor::new();
        assert_eq!((e.base_w, e.base_h), (250.0, 430.0));
        assert_eq!((e.width, e.height), (250.0, 430.0));
        assert_eq!(e.base_fill_color, css::WHITE);
        // 按钮位置
        assert_eq!(e.load_button.action, "loadColors");
        assert_eq!((e.load_button.x, e.load_button.y), (5.0, 0.0));
        assert_eq!(e.save_button.action, "saveColors");
        assert_eq!((e.save_button.x, e.save_button.y), (45.0, 0.0));
        assert_eq!(e.apply_button.action, "apply");
        assert_eq!((e.apply_button.x, e.apply_button.y), (120.0, 31.0));
        assert!(e.load_button.is_momentary);
        // 类别标签与选择
        assert_eq!(e.category_label.text, "Category:");
        assert_eq!(e.category_label.color, css::TEXT_COLOR);
        e.category_rollover(true);
        assert_eq!(e.category_label.color, css::BUTTON_LABEL_OVER_COLOR);
        e.category_rollover(false);
        assert_eq!(e.category_label.color, css::TEXT_COLOR);
        // 构造末尾 selectCategory("Motion") 覆盖 addHSVControls 的默认色
        assert_eq!(e.category_name.text, "Motion");
        let motion_color = specs::CATEGORIES
            .iter()
            .find(|c| c.name == "Motion")
            .unwrap()
            .color;
        let hsv = Color::rgb2hsv(motion_color as f64);
        assert_eq!(e.block_shape.color as i32, Color::from_hsv(hsv[0], hsv[1], hsv[2]));
        assert!((e.hue - hsv[0]).abs() < 1e-9);
        assert!((e.sat - hsv[1]).abs() < 1e-9);
        assert!((e.bri - hsv[2]).abs() < 1e-9);
        // BlockShape 预览
        assert_eq!((e.block_shape.w, e.block_shape.top_h), (95, 22));
        assert_eq!(e.block_label.text, "block color test");
        assert_eq!(e.block_label.x, 9.0);
        assert_eq!(e.block_label.y, 33.0);
        assert_eq!(e.block_label.color, css::WHITE);
        assert!(e.block_label.bold);
        assert!(matches!(e.block_shape.filters[0], BlockShapeFilter::Bevel { .. }));
        // HSV 标签/输入框/滑块布局
        assert_eq!((e.hue_label.text.as_str(), e.hue_label.x, e.hue_label.y), ("Hue", 35.0, 60.0));
        assert_eq!((e.sat_label.text.as_str(), e.sat_label.x), ("Sat.", 110.0));
        assert_eq!((e.bri_label.text.as_str(), e.bri_label.x), ("Bri.", 185.0));
        assert_eq!(e.hue_box.x, 25.0);
        assert_eq!(e.sat_box.x, 100.0);
        assert_eq!(e.bri_box.x, 175.0);
        assert_eq!(e.hue_box.y, 85.0);
        assert_eq!(e.hue_box.width, 50.0);
        assert_eq!(e.hue_slider.x, 45.0);
        assert_eq!(e.sat_slider.x, 120.0);
        assert_eq!(e.bri_slider.x, 195.0);
        assert_eq!(e.hue_slider.y, 115.0);
        assert_eq!(e.hue_slider.w, 10.0);
        assert_eq!(e.hue_slider.h, 300.0);
        // 文本框显示 round 值
        assert_eq!(e.hue_box.contents(), format!("{}", e.hue.round()));
        assert_eq!(e.sat_box.contents(), format!("{}", (e.sat * 100.0).round()));
        assert_eq!(e.bri_box.contents(), format!("{}", (e.bri * 100.0).round()));
        // 滑块位置更新（size 0.08）
        assert!((e.hue_slider.slider_size() - 0.08).abs() < 1e-9);
        assert!((e.hue_slider.scroll_value() - e.hue / 360.0).abs() < 1e-9);
        e.rebuild_labels();
        assert_eq!(e.labels.len(), 6);
        assert_eq!(e.labels[0].text, "Category:");
        assert_eq!(e.labels[1].text, "Motion");
        assert_eq!(e.labels[2].text, "block color test");
        assert_eq!(e.labels[3].text, "Hue");
    }

    #[test]
    fn apply_colors_menu_save_load_and_callbacks() {
        specs::reset_category_colors();
        let mut e = BlockColorEditor::new();
        // 修改 HSV 并 apply 到当前 "Motion"
        e.hue_box.set_contents("120");
        e.hue_text_changed();
        e.sat_box.set_contents("100");
        e.sat_text_changed();
        e.bri_box.set_contents("50");
        e.bri_text_changed();
        let applied = e.apply();
        assert_eq!(applied, Color::from_hsv(120.0, 1.0, 0.5));
        assert_eq!(e.translation_changed_requests, 1);
        assert_eq!(e.apply_button_click_requests, 1);
        assert_eq!(e.block_shape.color as i32, applied);
        assert_eq!(specs::category_color(1), applied);
        assert_eq!(specs::entry_for_category("Motion").2, applied);

        // 非法数字不更新对应分量
        let h_before = e.hue;
        e.hue_box.set_contents("abc");
        e.hue_text_changed();
        assert_eq!(e.hue, h_before);
        // Number("") == 0
        e.hue_box.set_contents("");
        e.hue_text_changed();
        assert_eq!(e.hue, 0.0);
        // 负 hue 归一化：setHue(0.25)=90；setColor negative? update with hue=-30 -> 330
        e.set_hue(0.25);
        assert_eq!(e.hue, 90.0);
        e.hue = -30.0;
        e.update();
        assert_eq!(e.hue, 330.0);
        // clamp sat/bri
        e.set_sat(2.0);
        assert_eq!(e.sat, 1.0);
        e.set_bri(-1.0);
        assert_eq!(e.bri, 0.0);
        // 滑块回调
        e.set_sat(0.5);
        e.set_bri(0.5);
        e.set_hue(0.0);
        e.hue_slider.last_scroll_value = Some(0.5);
        e.sat_slider.last_scroll_value = Some(0.75);
        e.bri_slider.last_scroll_value = Some(0.25);
        let ev = e.sync_slider_callbacks();
        assert_eq!(ev, (Some(0.5), Some(0.75), Some(0.25)));
        assert_eq!(e.hue, 180.0);
        assert_eq!(e.sat, 0.75);
        assert_eq!(e.bri, 0.25);

        // 菜单只包含 id 1..=20（15 项，20 重复 Exension 只出现一次? ids:1..12=12项 + 20=1 =13项）
        let menu = e.category_menu();
        assert!(e.category_menu_open);
        // ids 1..=12 (12) + id20 Exension (1) = 13；21/30 被排除
        assert_eq!(menu.all_items.len(), 13);
        assert_eq!(menu.all_items[0].label, "Motion");
        assert_eq!(menu.all_items[12].label, "Exension");
        assert_eq!(menu.all_items[12].selection, "Exension");

        // Special category colors Data/List/More Blocks/Parameter/Exension
        e.set_category_color("Data", 0x111111);
        assert_eq!(specs::runtime_variable_color(), 0x111111);
        e.set_category_color("List", 0x222222);
        assert_eq!(specs::runtime_list_color(), 0x222222);
        e.set_category_color("More Blocks", 0x333333);
        assert_eq!(specs::runtime_procedure_color(), 0x333333);
        e.set_category_color("Parameter", 0x444444);
        assert_eq!(specs::runtime_parameter_color(), 0x444444);
        e.set_category_color("Exension", 0x555555);
        assert_eq!(specs::runtime_extensions_color(), 0x555555);
        // 选择 More Blocks 读取覆盖色
        e.select_category("More Blocks");
        assert_eq!(e.category_name.text, "More Blocks");
        assert_eq!(e.block_shape.color as u32, 0x333333);

        // saveColors 文本
        let saved = e.save_colors();
        assert_eq!(e.save_file_name.as_deref(), Some("scratch.colors"));
        assert!(saved.starts_with("{\n"));
        assert!(saved.ends_with("\n}\n"));
        assert!(saved.contains("  \"Motion\": 0x"));
        assert!(saved.contains("  \"Data\": 0x111111,\n"));
        assert!(!saved.contains(",\n}\n")); // 末尾 ,\n 被删除
        let lines: Vec<&str> = saved.lines().collect();
        assert_eq!(lines[0], "{");
        assert_eq!(lines[lines.len() - 1], "}");
        assert!(e.save_button_click_requests == 1);

        // loadColors JSON（标准 JSON 数值）
        e.load_colors_from_json("{\"Motion\": 112233, \"List\": 445566}").unwrap();
        assert_eq!(specs::category_color(1), 112233);
        assert_eq!(specs::runtime_list_color(), 445566);
        // loadColors 后重新 selectCategory(当前类别 More Blocks) 保留
        assert_eq!(e.category_name.text, "More Blocks");
        assert_eq!(e.loaded_colors_count, 2);
        // 宽松 0x 格式（把 saveColors 输出重新载入）
        let saved2 = e.save_colors();
        let e2_before = specs::category_color(1);
        let mut e3 = BlockColorEditor::new();
        e3.load_colors_from_json(&saved2).unwrap();
        assert_eq!(specs::category_color(1), 112233);
        assert_eq!(e2_before, 112233);
        // 打开文件请求计数
        e.load_colors();
        assert_eq!(e.load_file_requests, 1);
        assert_eq!(e.load_button_click_requests, 1);
        specs::reset_category_colors();
    }
}
