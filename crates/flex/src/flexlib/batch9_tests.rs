//! 第9批（IconLoader / Fire / PopUpToolBar / HorizontalAxisDataSelector）单测。

use super::*;
use crate::core::{ClassRegistry, Event, EventKind, Size, UiRoot};
use crate::flexlib::charts::HorizontalAxisDataSelector;
use crate::flexlib::containers::PopUpToolBar;
use crate::flexlib::controls::{Fire, IconLoader};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn icon_loader_default_and_explicit_size_with_click() {
    let mut il = IconLoader::new().with_source("flexlib/assets/icon.png");
    assert_eq!(il.measured_size(), Size::new(16.0, 16.0));
    assert!(!il.scale_content);
    il.set_source("icon.png".into());
    assert!(!il.bytes.is_empty());

    let (mut root, app) = app_root(200.0, 150.0);
    let id = root.mount(Some(Box::new(il)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(16.0, 16.0));
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<IconLoader>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(root.tree.node(id).text, "icon.png");

    // 显式尺寸优先
    root.tree.node_mut(id).explicit = Size::new(32.0, 32.0);
    root.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(32.0, 32.0));
}

#[test]
fn fire_fixed_size_and_heat_on_click() {
    let mut f = Fire::new();
    assert_eq!(f.measured_size(), Size::new(40.0, 40.0));
    assert_eq!(f.heat, 0.0);
    assert_eq!(f.intensity, 1.0);
    f.heat_up();
    assert!((f.heat - 0.1).abs() < 1e-4);
    assert!((f.intensity - 1.1).abs() < 1e-4);
    for _ in 0..50 {
        f.heat_up();
    }
    assert_eq!(f.heat, 1.0);
    assert_eq!(f.intensity, 2.0);

    let (mut root, app) = app_root(200.0, 150.0);
    let id = root.mount(Some(Box::new(Fire::new())), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(40.0, 40.0));
    let _ = root.pointer_up(10.0, 10.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Fire>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert!((comp.heat - 0.1).abs() < 1e-4);
    assert_eq!(root.tree.node(id).background_color, Some(crate::core::Color::from_rgb(0xFF, 0x66, 0x00)));
}

#[test]
fn pop_up_tool_bar_toggles_and_cycles_selection() {
    let mut tb = PopUpToolBar::new().with_items(vec!["Cut".into(), "Copy".into(), "Paste".into()]);
    assert!(!tb.open);
    assert_eq!(tb.selected, None);
    let m = tb.measure_bar();
    assert_eq!(m.h, 26.0);
    assert_eq!(m.w.max(60.0), m.w);
    assert!(tb.select(1));
    assert_eq!(tb.selected_label(), Some("Copy"));
    assert!(!tb.select(9));

    let (mut root, app) = app_root(300.0, 200.0);
    let id = root.mount(Some(Box::new(PopUpToolBar::new().with_items(vec!["A".into(), "B".into()]))), Some(app));
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2);
    // 初始 open=false → 子项不可见；展开时竖向堆叠于 22px 标题栏下方。
    assert!(!root.tree.node(kids[0]).visible);
    assert_eq!(root.tree.node(kids[1]).pos.0, 0.0);
    assert_eq!(root.tree.node(kids[1]).pos.1, 22.0 + 26.0);

    // Click 切换 open 并选中下一项
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<PopUpToolBar>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert!(comp.open);
    assert_eq!(comp.selected, Some(0));
    let kids = root.tree.node(id).children.clone();
    assert!(root.tree.node(kids[0]).visible);
    assert!(root.tree.node(kids[1]).visible);

    // 再次点击：关闭并选到下一项
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<PopUpToolBar>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
    assert!(!comp.open);
    assert_eq!(comp.selected, Some(1));
}

#[test]
fn horizontal_axis_selector_measure_layout_and_select() {
    let mut sel = HorizontalAxisDataSelector::new().with_values(vec![1.0, 2.5, 3.0, 4.0]);
    assert_eq!(sel.measure_selector(), Size::new(4.0 * 24.0, 40.0));
    assert_eq!(sel.selected, None);
    assert!(sel.select(2));
    assert_eq!(sel.selected_value(), Some(3.0));
    assert!(!sel.select(9));
    sel.select_next();
    assert_eq!(sel.selected, Some(3));

    let (mut root, app) = app_root(400.0, 200.0);
    let id = root.mount(
        Some(Box::new(HorizontalAxisDataSelector::new().with_values(vec![10.0, 20.0, 30.0]))),
        Some(app),
    );
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(72.0, 40.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3);
    assert_eq!(root.tree.node(kids[0]).text, "10");
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (24.0, 0.0));
    assert_eq!(root.tree.node(kids[2]).pos, (48.0, 0.0));
    assert_eq!(root.tree.node(kids[2]).actual, Size::new(24.0, 40.0));

    // 点击选中下一项并计数
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<HorizontalAxisDataSelector>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected, Some(0));
    assert_eq!(comp.selected_value(), Some(10.0));

    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<HorizontalAxisDataSelector>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
    assert_eq!(comp.selected, Some(1));
    assert_eq!(comp.selected_value(), Some(20.0));
}

#[test]
fn registry_covers_batch9() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.controls.IconLoader",
        "flexlib.controls.Fire",
        "flexlib.containers.PopUpToolBar",
        "flexlib.charts.HorizontalAxisDataSelector",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
