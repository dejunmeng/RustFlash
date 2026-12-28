//! `ui/PaletteSelector.as` 的 Rust 移植。
//!
//! 调色板分类选择栏（继承 `Sprite`）：10 个分类两列排布（第 6 项 Control
//! 起换到右列，x = 208/2 - 3 = 101）。`select(category)` 更新各子项选中态并
//! 触发 `PaletteBuilder.showBlocksForCategory`；原版 `app` 为 `Scratch`，这里
//! 只保留可选标识并记录 `show_blocks_calls` 供宿主处理。

use crate::specs;
use crate::translation::Translator;
use crate::ui::palette_selector_item::PaletteSelectorItem;

pub const CATEGORY_NAMES: [&str; 10] = [
    "Motion",
    "Looks",
    "Sound",
    "Pen",
    "Data",
    "Events",
    "Control",
    "Sensing",
    "Operators",
    "More Blocks",
];

pub struct PaletteSelector {
    pub selected_category: i32,
    pub app: Option<String>,
    pub items: Vec<PaletteSelectorItem>,
    pub width: f64,
    pub height: f64,
    pub x: f64,
    pub y: f64,
    /// 每次 `select` 调用 `PaletteBuilder.showBlocksForCategory` 的记录。
    pub show_blocks_calls: Vec<i32>,
    pub graphics_cleared: u32,
    pub draw_rect: (i32, i32, i32, f64),
}

impl PaletteSelector {
    /// 对应 `new PaletteSelector(app)`。
    pub fn new(app: Option<&str>) -> Self {
        let mut s = Self {
            selected_category: 0,
            app: app.map(|s| s.to_string()),
            items: Vec::new(),
            width: 0.0,
            height: 0.0,
            x: 0.0,
            y: 0.0,
            show_blocks_calls: Vec::new(),
            graphics_cleared: 0,
            draw_rect: (0, 0, 208, 0.0),
        };
        s.init_categories();
        s
    }

    /// 对应 `updateTranslation()`：重建分类项（不重新选择/不触发显示）。
    pub fn update_translation(&mut self) {
        self.init_categories();
    }

    /// 对应私有 `initCategories()`。
    pub fn init_categories(&mut self) {
        let first_col_count = 5i32;
        let total_w = 208i32;
        let start_y = 3i32;
        let mut loc4 = 0f64;
        let mut loc5 = 0i32;
        let mut loc7 = start_y;
        self.items.clear();
        self.graphics_cleared += 1;
        for (i, name) in CATEGORY_NAMES.iter().enumerate() {
            if i as i32 == first_col_count {
                loc5 = total_w / 2 - 3;
                loc7 = start_y;
            }
            let translated = Translator::map(name);
            let (id, _canon, color) = specs::entry_for_category(name);
            let mut item = PaletteSelectorItem::new(id, &translated, color as u32);
            loc4 = item.height;
            item.x = loc5 as f64;
            item.y = loc7 as f64;
            self.items.push(item);
            loc7 += loc4 as i32;
        }
        let h = start_y + first_col_count * (loc4 as i32) + 5;
        self.width = total_w as f64;
        self.height = h as f64;
        self.draw_rect = (0, 0, total_w, h as f64);
    }

    /// 对应 `select(category)`：更新所有子项选中态并触发显示该分类积木。
    pub fn select(&mut self, category: i32) {
        for item in self.items.iter_mut() {
            item.set_selected(item.category_id == category);
        }
        self.selected_category = category;
        self.show_blocks_calls.push(category);
    }

    /// 模拟点击第 `index` 个分类项（`PaletteSelectorItem.mouseUp` 的父级调用）。
    pub fn click_item(&mut self, index: usize) -> bool {
        let Some(item) = self.items.get(index) else {
            return false;
        };
        let id = item.mouse_up();
        self.select(id);
        true
    }

    /// 对应静态 `strings()`。
    pub fn strings() -> &'static [&'static str; 10] {
        &CATEGORY_NAMES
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
    fn init_layout_columns_and_select_updates_children() {
        let mut s = PaletteSelector::new(None);
        assert_eq!(s.items.len(), 10);
        assert_eq!(s.selected_category, 0);
        assert_eq!(s.items[0].category_id, 1); // Motion
        assert_eq!((s.items[0].x, s.items[0].y), (0.0, 3.0));
        assert_eq!(s.items[4].x, 0.0);
        // 第 6 项（index 5, Events）换到右列 x=101, y=3
        assert_eq!((s.items[5].x, s.items[5].y), (101.0, 3.0));
        assert!(s.items[5].y > 0.0);
        // 宽度固定 208；高度 = 3 + 5 * 最后一项高度 + 5
        assert_eq!(s.width, 208.0);
        assert_eq!(s.height, 3.0 + 5.0 * s.items[9].height + 5.0);
        assert_eq!(s.draw_rect.2, 208);

        s.select(2);
        assert_eq!(s.selected_category, 2);
        assert_eq!(s.show_blocks_calls, vec![2]);
        assert!(s.items[1].is_selected); // Looks id=2
        assert!(!s.items[0].is_selected);
        s.click_item(0);
        assert_eq!(s.selected_category, 1);
        assert_eq!(s.show_blocks_calls, vec![2, 1]);
        s.update_translation();
        assert_eq!(s.items.len(), 10);
        assert_eq!(s.selected_category, 1);
    }
}
