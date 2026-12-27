//! SuperTab / MDI 族第8批单测。

use super::*;
use crate::core::{ClassRegistry, Event, EventKind, Size, UiRoot};
use crate::flexlib::containers::{MDICanvas, MDIWindow, SuperTab, SuperTabNavigator};
use crate::flexlib::controls::SuperTabBar;
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn super_tab_measures_and_shows_content() {
    let mut st = SuperTab::new("Tab One").with_content("Hello");
    let s = st.measured_size();
    assert!(s.w >= 80.0);
    assert_eq!(s.h, 22.0 + 40.0);
    let (mut root, app) = app_root(200.0, 150.0);
    let id = root.mount(Some(Box::new(st)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).text, "Hello");
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<SuperTab>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.title, "Tab One");
    assert!(comp.closable);
}

#[test]
fn super_tab_bar_horizontal_layout_and_click() {
    let mut bar = SuperTabBar::new().with_tabs(vec!["One".into(), "Two".into(), "Three".into()]);
    let w0 = bar.tab_width(0);
    let total = bar.total_width();
    assert!(total >= 3.0 * 50.0);
    assert_eq!(bar.selected_tab(), Some("One"));
    assert!(bar.select(2));
    assert_eq!(bar.selected_tab(), Some("Three"));
    assert!(!bar.select(9));

    let (mut root, app) = app_root(300.0, 200.0);
    let bar = SuperTabBar::new().with_tabs(vec!["One".into(), "Two".into()]);
    let id = root.mount(Some(Box::new(bar)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).measured.h, 22.0);
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2);
    assert_eq!(root.tree.node(kids[0]).text, "One");
    assert_eq!(root.tree.node(kids[1]).pos, (w0, 0.0));
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<SuperTabBar>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected_index, 1);
}

#[test]
fn super_tab_navigator_tabs_select_close_and_layout() {
    let mut nav = SuperTabNavigator::new().with_tabs(vec!["A".into(), "B".into(), "C".into()]);
    assert_eq!(nav.num_tabs(), 3);
    assert_eq!(nav.selected_tab(), Some("A"));
    assert!(nav.select(1));
    assert_eq!(nav.selected_tab(), Some("B"));
    assert!(!nav.select(9));
    nav.add_tab("D");
    assert_eq!(nav.num_tabs(), 4);
    // 关闭选中项
    nav.selected_index = 2;
    assert!(nav.close_selected());
    assert_eq!(nav.num_tabs(), 3);
    assert_eq!(nav.close_count, 1);
    assert_eq!(nav.selected_tab(), Some("D"));
    let m = nav.measure_nav();
    assert!(m.w >= 200.0);
    assert_eq!(m.h, 22.0 + 120.0);

    let (mut root, app) = app_root(400.0, 300.0);
    let mut nav = SuperTabNavigator::new().with_tabs(vec!["A".into(), "B".into()]);
    nav.select(0);
    let id = root.mount(Some(Box::new(nav)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(200.0, 142.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3); // 2 headers + 1 content
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos.0, root.tree.node(kids[0]).actual.w);
    assert_eq!(root.tree.node(kids[2]).pos, (0.0, 22.0));
    assert_eq!(root.tree.node(kids[2]).actual, Size::new(200.0, 120.0));
    assert_eq!(root.tree.node(kids[2]).text, "A");

    // 点击循环选中
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<SuperTabNavigator>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected_index(), 1);
    assert_eq!(comp.selected_tab(), Some("B"));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(root.tree.node(kids[2]).text, "B");
}

#[test]
fn mdi_window_click_and_drag() {
    let mut w = MDIWindow::new("Doc 1");
    w.x = 10.0;
    w.y = 20.0;
    w.width = 200.0;
    w.height = 150.0;
    assert_eq!(w.measured_size(), Size::new(200.0, 150.0));
    w.drag_by(30.0, -5.0);
    assert_eq!((w.x, w.y), (40.0, 15.0));
    assert!(w.dragging);
    w.end_drag();
    assert!(!w.dragging);

    let (mut root, app) = app_root(400.0, 300.0);
    let id = root.mount(Some(Box::new(w)), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 150.0);
    root.validate();
    assert_eq!(root.tree.node(id).pos, (40.0, 15.0));
    assert_eq!(root.tree.node(id).actual, Size::new(200.0, 150.0));
    assert_eq!(root.tree.node(id).text, "Doc 1");
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<MDIWindow>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
}

#[test]
fn mdi_canvas_windows_layout_and_active_cycle() {
    let mut c = MDICanvas::new().with_windows(vec!["W1".into(), "W2".into()]);
    assert_eq!(c.active_window(), Some("W1"));
    let m = c.measure_canvas();
    // 2 windows: 180+20=200 < 320 → 320; height 240
    assert_eq!(m, Size::new(320.0, 240.0));
    assert!(c.select(1));
    assert_eq!(c.active_window(), Some("W2"));
    c.add_window("W3");
    assert_eq!(c.windows.len(), 3);

    let (mut root, app) = app_root(400.0, 300.0);
    let c = MDICanvas::new().with_windows(vec!["W1".into(), "W2".into()]);
    let id = root.mount(Some(Box::new(c)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(320.0, 240.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2);
    assert_eq!(root.tree.node(kids[0]).text, "W1");
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (20.0, 20.0));
    assert_eq!(root.tree.node(kids[0]).actual, Size::new(180.0, 120.0));

    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<MDICanvas>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.active, 1);
    assert_eq!(comp.active_window(), Some("W2"));
}

#[test]
fn registry_covers_supertab_mdi_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.containers.SuperTabNavigator",
        "flexlib.controls.SuperTabBar",
        "flexlib.containers.SuperTab",
        "flexlib.containers.MDIWindow",
        "flexlib.containers.MDICanvas",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
