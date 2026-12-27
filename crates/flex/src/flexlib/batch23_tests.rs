//! 第23批：SuperTab 关闭策略 / 导航器重排 / ConvertibleTreeList 模式 / 菜单与工具条。

use super::*;
use crate::flexlib::containers::{ConvertibleTreeList, SuperTab, SuperTabNavigator};
use crate::flexlib::controls::{
    ButtonScrollingCanvas, DockableToolBar, ScrollableArrowMenu, ScrollableMenu, ScrollableMenuBar,
    SuperTabBar,
};

#[test]
fn super_tab_close_policy_visibility() {
    let mut tab = SuperTab::new("Doc");
    tab.set_close_policy(SuperTab::CLOSE_ALWAYS);
    assert!(tab.show_close_button(false));
    tab.set_close_policy(SuperTab::CLOSE_SELECTED);
    assert!(!tab.show_close_button(true));
    tab.selected = true;
    assert!(tab.show_close_button(false));
    tab.set_close_policy(SuperTab::CLOSE_ROLLOVER);
    assert!(tab.show_close_button(true));
    assert!(!tab.show_close_button(false));
    tab.set_close_policy(SuperTab::CLOSE_NEVER);
    assert!(!tab.show_close_button(true));
    assert!(!tab.close_tab());
    tab.set_close_policy(SuperTab::CLOSE_ALWAYS);
    assert!(tab.close_tab());
    assert!(tab.close_requested);
    tab.show_indicator_at(12.0);
    assert!(tab.show_indicator && tab.indicator_x == 12.0);
}

#[test]
fn super_tab_bar_per_tab_policies_and_reorder() {
    let mut bar = SuperTabBar::new().with_tabs(vec!["A".into(), "B".into(), "C".into()]);
    assert_eq!(bar.get_close_policy_for_tab(0), "close_rollover");
    bar.set_close_policy_for_tab(1, "close_always");
    assert_eq!(bar.get_close_policy_for_tab(1), "close_always");
    assert!(bar.reorder(0, 2));
    assert_eq!(bar.tabs, vec!["B", "C", "A"]);
    assert_eq!(bar.last_event.as_deref(), Some(SuperTabBar::TABS_REORDERED));
    assert!(bar.on_close_tab_clicked(0));
    assert_eq!(bar.tabs, vec!["C", "A"]);
    bar.reset_tabs();
    assert_eq!(bar.selected_index, 0);
}

#[test]
fn super_tab_navigator_reorder_and_popup_policy() {
    let mut nav = SuperTabNavigator::new().with_tabs(vec!["A".into(), "B".into(), "C".into()]);
    assert_eq!(nav.pop_up_button_policy, SuperTabNavigator::POPUPPOLICY_AUTO);
    nav.set_close_policy_for_tab(0, "close_never");
    assert_eq!(nav.get_close_policy_for_tab(0), Some("close_never"));
    assert!(nav.select(2));
    assert!(nav.reorder_tab_list(2, 0));
    assert_eq!(nav.tabs, vec!["C", "A", "B"]);
    assert_eq!(nav.selected_index(), 0);
    nav.style_changed("tabStyle");
    assert_eq!(nav.last_style_change.as_deref(), Some("tabStyle"));
}

#[test]
fn convertible_tree_list_modes_and_selection() {
    let mut list = ConvertibleTreeList::new().with_items(vec!["A".into(), "B".into()]);
    assert_eq!(list.mode, ConvertibleTreeList::TREE);
    list.set_mode(ConvertibleTreeList::ICON_LIST);
    // ICON_LIST：仅图标、无标签。
    assert!(list.rendered_items().iter().all(|(label, icon)| label.is_none() && *icon));
    list.set_mode(ConvertibleTreeList::FULL_LIST);
    // FULL_LIST：标签与图标并存（Legacy modeChanged）。
    assert!(list.rendered_items().iter().all(|(label, icon)| label.is_some() && *icon));
    list.set_mode(ConvertibleTreeList::TEXT_LIST);
    // TEXT_LIST：仅标签、无图标。
    assert!(list.rendered_items().iter().all(|(label, icon)| label.is_some() && !*icon));
    list.set_data_provider(vec!["X".into(), "Y".into(), "Z".into()]);
    assert_eq!(list.items.len(), 3);
    list.set_selected_items(&[0, 2]);
    assert_eq!(list.selected_items, vec![0]); // 单选
    list.allow_multiple_selection = true;
    list.set_selected_items(&[0, 2]);
    assert_eq!(list.selected_items, vec![0, 2]);
    assert_eq!(list.selected_item(), Some("X"));
}

#[test]
fn scrollable_menu_create_show_move() {
    let mut menu = ScrollableMenu::create_menu(vec!["A".into(), "B".into()], true);
    assert!(menu.show_root);
    menu.show(10.0, 20.0);
    assert!(menu.open && menu.x == 10.0 && menu.y == 20.0);
    menu.move_to(30.0, 40.0);
    assert_eq!((menu.x, menu.y), (30.0, 40.0));
    menu.max_visible_items = Some(1);
    menu.scroll_by(1);
    assert_eq!(menu.scroll_position, 1);
    menu.scroll_by(5);
    assert_eq!(menu.scroll_position, 1);

    let mut arrow = ScrollableArrowMenu::create_menu(vec!["A".into(), "B".into(), "C".into()], true);
    arrow.menu.max_visible_items = Some(1);
    arrow.initialize();
    assert!(arrow.has_down_arrow);
    assert!(!arrow.has_up_arrow);
    assert_eq!(arrow.scroll_speed, 80.0);

    let bar = ScrollableMenuBar::new().with_items(vec!["File".into(), "Edit".into()]);
    assert_eq!(bar.get_menu_at(1), Some("Edit"));
    assert_eq!(bar.get_menu_at(9), None);
}

#[test]
fn button_scrolling_canvas_children_and_positions() {
    let mut canvas = ButtonScrollingCanvas::new().with_content(300.0, 200.0);
    canvas.initialize();
    canvas.add_child("first");
    canvas.add_child_at("second", 0);
    assert_eq!(canvas.get_child_at(0), Some("second"));
    assert_eq!(canvas.get_child_index("first"), Some(1));
    assert_eq!(canvas.get_children().len(), 2);
    canvas.set_horizontal_scroll_position(50.0);
    assert_eq!(canvas.horizontal_scroll_position(), 50.0);
    assert_eq!(canvas.max_horizontal_scroll_position(), 300.0);
    assert_eq!(canvas.button_width, ButtonScrollingCanvas::DEFAULT_BUTTON_WIDTH);
}

#[test]
fn dockable_tool_bar_dock_and_width() {
    let mut bar = DockableToolBar::new("Tools");
    assert!(bar.is_docked());
    assert_eq!(bar.initial_position, "top");
    bar.toggle_docked();
    assert!(!bar.is_docked());
    bar.width = 240.0;
    assert_eq!(bar.get_explicit_or_measured_width(), 240.0);
    bar.width = f32::NAN;
    assert!(bar.get_explicit_or_measured_width() >= 40.0);
}