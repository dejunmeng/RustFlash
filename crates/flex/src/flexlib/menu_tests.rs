//! 菜单族第4批单测。

use super::*;
use crate::core::{ClassRegistry, Event, EventKind, Size, UiRoot};
use crate::flexlib::baseClasses::PopUpMenuButtonBase;
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn popup_menu_button_base_items_and_toggle() {
    let mut menu = PopUpMenuButtonBase::new().with_items(vec!["File".into(), "Edit".into()]);
    let expect_w = menu.min_width().max(60.0);
    let expect_h = 2.0 * 22.0 + 8.0;
    assert_eq!(menu.measure_base(), Size::new(expect_w, expect_h));
    assert_eq!(menu.selected, None);
    assert!(menu.select(1));
    assert_eq!(menu.selected_label(), Some("Edit"));
    assert!(!menu.select(5));
    assert!(menu.select_label("File"));
    assert_eq!(menu.selected, Some(0));
    assert!(!menu.select_label("Nope"));
    menu.open();
    assert!(menu.open);
    assert_eq!(menu.open_count, 1);
    menu.open();
    assert_eq!(menu.open_count, 1);
    menu.close();
    assert!(!menu.open);
    assert_eq!(menu.close_count, 1);

    let mut root = UiRoot::new(200.0, 150.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
    let id = root.mount(Some(Box::new(menu)), Some(app));
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2);
    assert_eq!(root.tree.node(kids[0]).pos, (4.0, 4.0));
    assert_eq!(root.tree.node(kids[1]).pos, (4.0, 26.0));
    assert_eq!(root.tree.node(kids[0]).text, "File");
    // 点击菜单打开
    let hit = root.pointer_up(5.0, 5.0);
    assert_eq!(hit, Some(id));
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<PopUpMenuButtonBase>())
        .unwrap();
    assert!(comp.open);
    assert_eq!(comp.clicks, 1);
}

#[test]
fn scrollable_menu_selects_and_clips_visible_items() {
    let mut root = UiRoot::new(200.0, 150.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
    let mut m = ScrollableMenu::new().with_items(vec![
        "One".into(),
        "Two".into(),
        "Three".into(),
        "Four".into(),
    ]);
    m.max_visible_items = Some(3);
    assert_eq!(m.visible_count(), 3);
    let id = root.mount(Some(Box::new(m)), Some(app));
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 4);
    assert!(root.tree.node(kids[0]).visible);
    assert!(root.tree.node(kids[2]).visible);
    assert!(!root.tree.node(kids[3]).visible);
    // 测量高度 = 3*22 + 8
    assert_eq!(root.tree.node(id).measured.h, 3.0 * 22.0 + 8.0);

    // 点击选中下一项并切换打开状态
    root.pointer_up(5.0, 5.0);
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScrollableMenu>())
        .unwrap();
    assert_eq!(comp.selected(), Some(0));
    assert_eq!(comp.base.clicks, 1);

    let _ = root.component_mut(id);
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScrollableMenu>())
        .unwrap();
    assert_eq!(comp.selected(), Some(1));
    assert_eq!(comp.base.clicks, 2);
    assert!(!comp.base.open); // 两次 toggle 回到关闭

    // 滚动偏移控制可见起点
    let mut m2 = ScrollableMenu::new().with_items(vec!["A".into(), "B".into(), "C".into()]);
    m2.max_visible_items = Some(2);
    m2.scroll_position = 1;
    assert_eq!(m2.visible_count(), 2);
}

#[test]
fn scrollable_arrow_menu_tracks_arrows() {
    let mut m = ScrollableArrowMenu::new().with_items(vec![
        "A".into(),
        "B".into(),
        "C".into(),
        "D".into(),
    ]);
    m.menu.max_visible_items = Some(2);
    m.update_arrows();
    assert!(!m.has_up_arrow);
    assert!(m.has_down_arrow);
    m.scroll_by(1);
    assert_eq!(m.menu.scroll_position, 1);
    assert!(m.has_up_arrow);
    assert!(m.has_down_arrow);
    m.scroll_by(5);
    assert_eq!(m.menu.scroll_position, 2); // 4-2 最大偏移
    assert!(m.has_up_arrow);
    assert!(!m.has_down_arrow);
    m.scroll_by(-10);
    assert_eq!(m.menu.scroll_position, 0);
    assert!(!m.has_up_arrow);

    let mut root = UiRoot::new(200.0, 150.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
    let mut comp = ScrollableArrowMenu::new().with_items(vec!["A".into(), "B".into(), "C".into()]);
    comp.menu.max_visible_items = Some(2);
    let id = root.mount(Some(Box::new(comp)), Some(app));
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3);
    // 点击滚动并计数
    root.pointer_up(5.0, 5.0);
    let c = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScrollableArrowMenu>())
        .unwrap();
    assert_eq!(c.menu.base.clicks, 1);
    assert_eq!(c.menu.scroll_position, 1);
}

#[test]
fn scrollable_popup_button_opens_menu_and_selects() {
    let mut root = UiRoot::new(200.0, 150.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
    let id = root.mount(
        Some(Box::new(
            ScrollablePopUpMenuButton::new().with_items(vec!["Open".into(), "Save".into()]),
        )),
        Some(app),
    );
    root.validate();
    let menu_child = root.tree.node(id).children[0];
    assert!(!root.tree.node(menu_child).visible);
    // 点击按钮 → 打开菜单
    root.pointer_up(5.0, 5.0);
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScrollablePopUpMenuButton>())
        .unwrap();
    assert!(comp.base.open);
    assert_eq!(comp.base.clicks, 1);
    assert!(root.tree.node(menu_child).visible);
    // 选择菜单项
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<ScrollablePopUpMenuButton>())
            .unwrap();
        assert!(c.select(1));
        assert_eq!(c.base.selected, Some(1));
        assert_eq!(c.base.selected_label(), Some("Save"));
    }
}

#[test]
fn scrollable_menu_bar_horizontal_layout_and_click() {
    let mut root = UiRoot::new(300.0, 150.0);
    let app = root.mount(Some(Box::new(Application::new(300.0, 150.0))), None);
    let mb = ScrollableMenuBar::new().with_items(vec!["File".into(), "Edit".into(), "View".into()]);
    let expect_w = mb.total_width();
    assert!(expect_w >= (4.0 + 4.0 + 4.0) * 12.0 * 0.55);
    let id = root.mount(Some(Box::new(mb)), Some(app));
    root.validate();
    assert!((root.tree.node(id).measured.w - expect_w).abs() < 1e-3);
    assert_eq!(root.tree.node(id).measured.h, 22.0);
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3);
    let w0 = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScrollableMenuBar>())
        .unwrap()
        .item_width(0);
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert!((root.tree.node(kids[1]).pos.0 - w0).abs() < 1e-3);
    // 点击
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScrollableMenuBar>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected, Some(0));
}

#[test]
fn registry_covers_menu_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.baseClasses.PopUpMenuButtonBase",
        "flexlib.controls.ScrollableMenu",
        "flexlib.controls.ScrollableArrowMenu",
        "flexlib.controls.ScrollablePopUpMenuButton",
        "flexlib.controls.ScrollableMenuBar",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
