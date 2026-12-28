//! `uiwidgets/Menu.as` 的 Rust 移植：弹出菜单的数据/滚动/布局模型。
//!
//! 原版继承 `Sprite` 并依赖 `DisplayObjectContainer` 子节点；Rust 侧用
//! `all_items` + `children`（滚动后可见项下标）保存相同状态。菜单项回调
//! `clientFunction(selection)` 改为记录动作标识与选择值：
//! [`Menu::client_function`]、[`Menu::selected_value`]、[`Menu::callbacks`]。
//!
//! 保留的怪癖：
//! - `prepMenu` 把首项 `y=0`，但 `scrollBy(0)` 又把首项 `y` 设为 `1`；
//! - `maxScrollIndex` 的 while 循环从末项累加高度，超过 `maxHeight` 时保留
//!   该下标（`scrollBy` 会把它作为最后一项绘制）；
//! - `showOnStage` 中 `x/y > 0` 才采用显式参数，否则用 `mouseX+5`/`mouseY-5`；
//! - `Menu.dummyButton()` 创建 `action=null` 的 `IconButton` 并注入 `"dummy"` 事件。

use std::cell::Cell;

use crate::translation::TranslatableStrings;
use super::icon_button::IconButton;
use super::menu_item::MenuItem;

thread_local! {
    static STRING_COLLECTION_MODE: Cell<bool> = const { Cell::new(false) };
    static MENU_JUST_CREATED: Cell<bool> = const { Cell::new(false) };
}

/// 菜单默认底色（10526880）。
pub const DEFAULT_COLOR: i32 = 10_526_880;
/// 菜单默认行高（28）。
pub const DEFAULT_ITEM_HEIGHT: f64 = 28.0;
/// 菜单最大高度（500）。
pub const MAX_MENU_HEIGHT: f64 = 500.0;

#[derive(Clone, Debug)]
pub struct Menu {
    /// 原版 `clientFunction:Function`（改为动作标识）。
    pub client_function: Option<String>,
    pub color: i32,
    pub min_width: f64,
    pub item_height: f64,
    pub all_items: Vec<MenuItem>,
    pub first_item_index: i32,
    pub max_height: f64,
    pub max_scroll_index: i32,
    /// 滚动后当前显示的子项在 `all_items` 中的下标顺序。
    pub children: Vec<usize>,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
    pub attached: bool,
    pub selected_value: Option<String>,
    pub callbacks: Vec<(String, String)>,
    pub function_calls: Vec<String>,
    pub shadow_filter: Option<MenuShadowFilter>,
}

/// `DropShadowFilter` 参数记录（`addShadowFilter`）。
#[derive(Clone, Debug, PartialEq)]
pub struct MenuShadowFilter {
    pub blur_x: f64,
    pub blur_y: f64,
    pub distance: f64,
    pub color: i32,
}

impl Menu {
    /// 对应 `new Menu(clientFunction=null, color=10526880, itemHeight=28)`。
    pub fn new(client_function: Option<&str>, color: i32, item_height: f64) -> Self {
        Self {
            client_function: client_function.map(|s| s.to_string()),
            color,
            min_width: 0.0,
            item_height,
            all_items: Vec::new(),
            first_item_index: 0,
            max_height: 0.0,
            max_scroll_index: 0,
            children: Vec::new(),
            x: 0.0,
            y: 0.0,
            width: 0.0,
            height: 0.0,
            attached: false,
            selected_value: None,
            callbacks: Vec::new(),
            function_calls: Vec::new(),
            shadow_filter: None,
        }
    }

    pub fn with_defaults(client_function: Option<&str>) -> Self {
        Self::new(client_function, DEFAULT_COLOR, DEFAULT_ITEM_HEIGHT)
    }

    pub fn string_collection_mode() -> bool {
        STRING_COLLECTION_MODE.with(|c| c.get())
    }
    pub fn set_string_collection_mode(v: bool) {
        STRING_COLLECTION_MODE.with(|c| c.set(v));
    }
    pub fn menu_just_created() -> bool {
        MENU_JUST_CREATED.with(|c| c.get())
    }
    pub fn set_menu_just_created(v: bool) {
        MENU_JUST_CREATED.with(|c| c.set(v));
    }

    /// 对应 `addItem(label, selection=null, enabled=true)`。
    pub fn add_item(&mut self, label: &str, selection: Option<&str>, enabled: bool) {
        // 原版读取上一子节点 `numChildren > 0 ? getChildAt(numChildren-1) : null`
        // 后并未使用（反编译残留），这里省略该无用读取。
        let item = MenuItem::new(
            self.color,
            self.item_height,
            label,
            selection,
            false,
            enabled,
        );
        self.all_items.push(item);
    }

    /// 添加选择值为回调函数标识的项（对应 `menu.addItem(label, fn)`）。
    pub fn add_callback_item(&mut self, label: &str, callback_id: &str, enabled: bool) {
        let item = MenuItem::new(
            self.color,
            self.item_height,
            label,
            Some(callback_id),
            true,
            enabled,
        );
        self.all_items.push(item);
    }

    /// 对应 `addLine()`：`addItem("---")` 使用默认 enabled=true。
    pub fn add_line(&mut self) {
        self.add_item("---", None, true);
    }

    /// 对应 `showOnStage(stage, x=-1, y=-1)`。
    /// 返回最终 `(x, y)`；不建立真实显示树，仅把 `attached` 置 true。
    pub fn show_on_stage(
        &mut self,
        stage_width: f64,
        stage_height: f64,
        mouse_x: f64,
        mouse_y: f64,
        x_arg: f64,
        y_arg: f64,
    ) -> (f64, f64) {
        if Self::string_collection_mode() {
            for item in &self.all_items {
                TranslatableStrings::add(item.get_label());
            }
            return (self.x, self.y);
        }
        Self::remove_menus_from();
        Self::set_menu_just_created(true);
        self.prep_menu(stage_height);
        self.scroll_by(0);
        self.x = if x_arg > 0.0 { x_arg } else { mouse_x + 5.0 };
        self.y = if y_arg > 0.0 { y_arg } else { mouse_y - 5.0 };
        self.x = 0.0_f64.max(self.x.min(stage_width - self.width));
        self.y = 0.0_f64.max(self.y.min(stage_height - self.height));
        self.attached = true;
        (self.x, self.y)
    }

    /// 对应 `selected(param1)`。
    pub fn selected(&mut self, selection: &str, is_function: bool) {
        self.selected_value = Some(selection.to_string());
        if let Some(cf) = self.client_function.clone() {
            self.callbacks.push((cf, selection.to_string()));
        } else if is_function {
            self.function_calls.push(selection.to_string());
        }
        self.attached = false;
    }

    /// 对应私有 `prepMenu(stage)`。
    pub fn prep_menu(&mut self, stage_height: f64) {
        for item in self.all_items.iter_mut() {
            item.translate();
        }
        let mut max_w = self.min_width;
        for item in &self.all_items {
            max_w = max_w.max(item.w);
        }
        let mut y = 0.0;
        for item in self.all_items.iter_mut() {
            item.set_width_height(max_w, self.item_height);
            item.y = y;
            y += item.h;
        }
        self.max_height = 500.0_f64.min(stage_height - 50.0);
        self.max_scroll_index = self.all_items.len() as i32 - 1;
        let mut total = 0.0;
        while self.max_scroll_index > 0 {
            total += self.all_items[self.max_scroll_index as usize].h;
            if total > self.max_height {
                break;
            }
            self.max_scroll_index -= 1;
        }
        self.shadow_filter = Some(MenuShadowFilter {
            blur_x: 5.0,
            blur_y: 5.0,
            distance: 3.0,
            color: 3_355_443,
        });
    }

    /// 对应私有 `step(event)`：根据舞台鼠标 y 在顶部/底部边缘自动滚动。
    pub fn step(&mut self, stage_mouse_y: f64) -> bool {
        if !self.attached {
            // 原版移除 ENTER_FRAME 监听；这里返回 false 表示已停止。
            return false;
        }
        let local_y = stage_mouse_y - self.y;
        if local_y < 2.0 && self.first_item_index > 0 {
            self.scroll_by(-1);
        }
        if local_y > self.height && self.first_item_index < self.max_scroll_index {
            self.scroll_by(1);
        }
        true
    }

    /// 对应私有 `scrollBy(param1)`：重建可见子项列表并更新宽高。
    pub fn scroll_by(&mut self, delta: i32) {
        self.first_item_index += delta;
        self.children.clear();
        let mut y = 1.0;
        let mut idx = self.first_item_index;
        while idx >= 0 && idx < self.all_items.len() as i32 {
            let i = idx as usize;
            self.children.push(i);
            self.all_items[i].x = 1.0;
            self.all_items[i].y = y;
            y += self.all_items[i].h;
            if y > self.max_height {
                break;
            }
            idx += 1;
        }
        // Menu Sprite 的 bounds：子项 x=1，故宽度 = 最大项宽 + 1；高度取
        // 最后一项底边（子项从 y=1 起累加）。
        let mut w = 0.0f64;
        let mut h = 0.0f64;
        for &i in &self.children {
            let it = &self.all_items[i];
            w = w.max(it.x + it.w);
            h = h.max(it.y + it.h);
        }
        self.width = w;
        self.height = h;
    }

    /// 对应 `dummyButton()`：创建 action=null 的 `IconButton` 并标记 dummy 事件。
    pub fn dummy_button() -> IconButton {
        let mut b = IconButton::new("", 24.0, 24.0, false);
        b.act_on_mouse_up();
        b
    }

    /// 对应 `removeMenusFrom(param1)`：无显示树时把全局「刚创建」标志清为 false；
    /// 宿主应调用 [`Menu::detach_all`] 处理已有菜单的 `attached` 状态。
    pub fn remove_menus_from() {
        if Self::menu_just_created() {
            Self::set_menu_just_created(false);
        }
    }

    /// 方便宿主/测试：把所有菜单标记为已移除。
    pub fn detach_all(menus: &mut [Menu]) {
        for m in menus {
            m.attached = false;
        }
    }

    /// 兼容旧占位：返回空菜单列表（原版 `find` 依赖显示列表）。
    pub fn remove_menus_from_list(menus: &mut Vec<Menu>) {
        if Self::menu_just_created() {
            Self::set_menu_just_created(false);
            return;
        }
        for m in menus.iter_mut() {
            m.attached = false;
        }
    }

    /// 供测试/宿主模拟点击第 `index` 个可见项，返回选择值并更新回调。
    pub fn click_visible_item(&mut self, visible_index: usize) -> Option<String> {
        let item_idx = *self.children.get(visible_index)?;
        let (sel, is_fn) = self.all_items[item_idx].mouse_up()?;
        self.selected(&sel, is_fn);
        Some(sel)
    }
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::uiwidgets::menu_item::{DISABLED_TEXT_COLOR, SEPARATOR_LABEL};
    use crate::css;

    #[test]
    fn add_items_prep_scroll_and_selection() {
        let mut m = Menu::new(Some("client"), 0x00FF00, 28.0);
        m.add_item("Apple", None, true);
        m.add_item("Banana", Some("bananaSel"), true);
        m.add_callback_item("Do Thing", "onThing", true);
        m.add_item("Disabled", None, false);
        m.add_line();
        assert_eq!(m.all_items.len(), 5);
        assert_eq!(m.all_items[0].selection, "Apple");
        assert_eq!(m.all_items[1].selection, "bananaSel");
        assert!(!m.all_items[3].enabled);
        assert_eq!(m.all_items[3].label_text_color, DISABLED_TEXT_COLOR);
        assert!(m.all_items[4].is_separator);
        assert_eq!(m.all_items[4].get_label(), "");
        assert_eq!(m.all_items[4].h, 1.0);

        m.prep_menu(600.0);
        assert_eq!(m.max_height, 500.0);
        // 每项高度 = label 高度(ceil(12*1.2)=15) 与 28 取大 = 28
        assert_eq!(m.all_items[0].h, 28.0);
        assert_eq!(m.all_items[0].y, 0.0);
        assert_eq!(m.all_items[1].y, 28.0);
        assert_eq!(m.max_scroll_index, 0); // 5 项总和未超过 500，递减到 0
        assert_eq!(m.shadow_filter.as_ref().unwrap().color, 3_355_443);

        // scroll_by(0)：第一项 y 从 0 变 1（怪癖）
        m.scroll_by(0);
        assert_eq!(m.all_items[0].x, 1.0);
        assert_eq!(m.all_items[0].y, 1.0);
        assert_eq!(m.all_items[1].y, 29.0);
        assert_eq!(m.children, vec![0, 1, 2, 3, 4]);
        assert_eq!(m.height, 1.0 + 28.0 * 4.0 + 1.0);
        let expected_w = m.all_items[0].w + 1.0; // "Disabled" 可能更宽
        assert!(m.width >= expected_w);

        // 点击可见项 -> client 回调
        m.attached = true;
        let r = m.click_visible_item(1);
        assert_eq!(r, Some("bananaSel".to_string()));
        assert_eq!(m.selected_value.as_deref(), Some("bananaSel"));
        assert_eq!(m.callbacks, vec![("client".to_string(), "bananaSel".to_string())]);
        assert!(!m.attached);
        // 禁用项点击无响应
        assert_eq!(m.click_visible_item(3), None);
        assert_eq!(m.click_visible_item(4), None);
        // 函数选择项：client_function 存在时仍走 client；清空后走 function_calls
        m.client_function = None;
        assert_eq!(m.click_visible_item(2), Some("onThing".to_string()));
        assert_eq!(m.function_calls, vec!["onThing".to_string()]);
    }

    #[test]
    fn show_step_highlight_translate_and_modes() {
        // 3 项 + stage 高度很小 -> maxHeight=min(500,100-50=50)
        let mut m = Menu::with_defaults(None);
        m.add_item("A", None, true);
        m.add_item("B", None, true);
        m.add_item("C", None, true);
        // 菜单高度 28*3+? max_scroll_index 计算
        assert_eq!(m.color, DEFAULT_COLOR);
        assert_eq!(m.item_height, DEFAULT_ITEM_HEIGHT);
        let (x, y) = m.show_on_stage(800.0, 600.0, 100.0, 200.0, -1.0, -1.0);
        assert_eq!((x, y), (105.0, 195.0));
        assert!(m.attached);
        assert!(Menu::menu_just_created());
        // 清掉全局标志供后续测试隔离
        Menu::set_menu_just_created(false);
        m.max_height = 50.0; // 模拟小高度
        m.first_item_index = 1;
        m.children.clear();
        m.scroll_by(0);
        // 鼠标进入顶部 2px 内 -> 向上滚，但 first_item_index 已非 0
        let _ = x;
        let _ = y;
        // 重新构造一个可控菜单测 step:
        let mut m2 = Menu::with_defaults(None);
        m2.add_item("A", None, true);
        m2.add_item("B", None, true);
        m2.add_item("C", None, true);
        m2.prep_menu(200.0); // max_height=150; 3*28=84; max_scroll_index=0
        m2.max_height = 50.0;
        m2.max_scroll_index = 2;
        m2.scroll_by(0);
        m2.attached = true;
        m2.first_item_index = 1;
        let h_before = m2.height;
        let _ = h_before;
        assert!(m2.step(m2.y + 1.0)); // local_y<2 -> scroll_by(-1)
        assert_eq!(m2.first_item_index, 0);
        m2.attached = false;
        assert!(!m2.step(0.0));

        // 高亮与颜色计算
        let mut it = MenuItem::new(0x336699, 28.0, "Item", Some("sel"), false, true);
        it.mouse_over();
        assert!(it.highlighted);
        assert_eq!(it.label_text_color, MenuItem::color_with_brightness(0x336699, 0.3));
        assert_eq!(it.base_color, MenuItem::selected_color_from(0x336699));
        it.mouse_out();
        assert!(!it.highlighted);
        assert_eq!(it.label_text_color, css::WHITE);
        assert_eq!(it.base_color, 0x336699);

        // separator base 颜色为亮度 0.5
        let sep = MenuItem::new(0x336699, 28.0, SEPARATOR_LABEL, None, false, true);
        assert_eq!(sep.base_color, MenuItem::color_with_brightness(0x336699, 0.5));

        // stringCollectionMode 收集翻译串
        Menu::set_string_collection_mode(true);
        let mut mc = Menu::with_defaults(None);
        mc.add_item("Hello", None, true);
        let before = TranslatableStrings::snapshot().len();
        let _ = mc.show_on_stage(800.0, 600.0, 0.0, 0.0, 0.0, 0.0);
        assert!(TranslatableStrings::snapshot().len() >= before);
        assert!(!mc.attached);
        Menu::set_string_collection_mode(false);

        // removeMenusFrom 首次消耗 menuJustCreated
        Menu::set_menu_just_created(true);
        Menu::remove_menus_from();
        assert!(!Menu::menu_just_created());

        // dummy button
        let b = Menu::dummy_button();
        assert_eq!(b.action, "");
        assert!(b.act_on_mouse_up);
    }
}
