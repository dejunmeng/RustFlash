//! Docker / 滚动画布族第6批单测。

use super::*;
use crate::core::{ClassRegistry, DirtyFlags, Size, UiRoot};
use crate::flexlib::containers::Docker;
use crate::flexlib::controls::{ButtonScrollingCanvas, DockableToolBar, DragScrollingCanvas};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn docker_measures_and_cycles_active_item() {
    let mut d = Docker::new().with_items(vec!["Files".into(), "Classes".into(), "Servers".into()]);
    assert_eq!(d.active_item(), Some("Files"));
    assert_eq!(d.measure_docker(), Size::new(3.0 * 90.0, 26.0));
    assert!(d.select(2));
    assert_eq!(d.active_item(), Some("Servers"));
    assert!(!d.select(9));
    d.next();
    assert_eq!(d.active_index, 0);

    let (mut root, app) = app_root(300.0, 200.0);
    let mut d = Docker::new().with_items(vec!["Files".into(), "Classes".into()]);
    d.horizontal = true;
    let id = root.mount(Some(Box::new(d)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(180.0, 26.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2);
    assert_eq!(root.tree.node(kids[0]).text, "Files");
    assert_eq!(root.tree.node(kids[1]).text, "Classes");
    // 横向等分单元格
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (90.0, 0.0));
    assert_eq!(root.tree.node(kids[0]).actual, Size::new(90.0, 26.0));

    // 点击第一个子项：事件落到子节点自身（无组件），直接向 Docker 派发 Click 验证循环
    root.dispatch(crate::core::Event::with_target(
        crate::core::EventKind::Click,
        id,
    ));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Docker>())
        .unwrap();
    assert_eq!(comp.active_index, 1);
    assert_eq!(comp.active_item(), Some("Classes"));
    assert_eq!(comp.clicks, 1);
}

#[test]
fn docker_vertical_layout() {
    let (mut root, app) = app_root(300.0, 200.0);
    let mut d = Docker::new().with_items(vec!["A".into(), "B".into()]);
    d.horizontal = false;
    let id = root.mount(Some(Box::new(d)), Some(app));
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (0.0, 26.0));
    // 纵向测量高度 = 2*26
    assert_eq!(root.tree.node(id).measured.h, 52.0);
}

#[test]
fn dockable_tool_bar_height_and_toggle() {
    let (mut root, app) = app_root(300.0, 200.0);
    let tb = DockableToolBar::new("Tools");
    assert_eq!(tb.height, 26.0);
    assert!(tb.docked);
    let id = root.mount(Some(Box::new(tb)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual.h, 26.0);
    assert_eq!(root.tree.node(id).text, "Tools");
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<DockableToolBar>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert!(!comp.docked);
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<DockableToolBar>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
    assert!(comp.docked);
}

#[test]
fn drag_scrolling_canvas_scrolls_and_clamps() {
    let mut c = DragScrollingCanvas::new().with_content(400.0, 300.0);
    assert_eq!(c.offset(), (0.0, 0.0));
    assert_eq!(c.state.measure_canvas(), Size::new(400.0, 300.0));

    let (mut root, app) = app_root(400.0, 300.0);
    let id = root.mount(Some(Box::new(c)), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 100.0);
    let child = root.mount(Some(Box::new(crate::mx::Label::new("Content"))), Some(id));
    root.tree.node_mut(child).pos = (10.0, 10.0);
    root.validate();
    // 视口 200x100，内容 400x300 → max offset (200, 200)
    {
        let comp = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<DragScrollingCanvas>())
            .unwrap();
        assert!(comp.scroll_by(50.0, 0.0));
        assert_eq!(comp.offset(), (50.0, 0.0));
        assert!(!comp.scroll_by(0.0, 0.0));
        assert!(comp.scroll_by(1000.0, 1000.0));
        assert_eq!(comp.offset(), (200.0, 200.0));
        // 负向夹紧到 0
        assert!(comp.scroll_by(-1000.0, -1000.0));
        assert_eq!(comp.offset(), (0.0, 0.0));
    }
    // 子节点按 -offset 平移
    {
        let comp = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<DragScrollingCanvas>())
            .unwrap();
        comp.scroll_by(30.0, 15.0);
    }
    root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
    root.validate();
    assert_eq!(root.tree.node(child).pos, (-30.0, -15.0));

    // 点击滚动计数并推进
    let before = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<DragScrollingCanvas>())
        .unwrap()
        .offset();
    root.pointer_up(150.0, 50.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<DragScrollingCanvas>())
        .unwrap();
    assert_eq!(comp.clicks(), 1);
    assert_eq!(comp.offset().0, before.0 + 20.0);
}

#[test]
fn button_scrolling_canvas_click_scrolls() {
    let (mut root, app) = app_root(400.0, 300.0);
    let c = ButtonScrollingCanvas::new().with_content(500.0, 200.0);
    let id = root.mount(Some(Box::new(c)), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 100.0);
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(200.0, 100.0));
    root.pointer_up(50.0, 50.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ButtonScrollingCanvas>())
        .unwrap();
    assert_eq!(comp.clicks(), 1);
    assert_eq!(comp.button_clicks, 1);
    assert_eq!(comp.offset(), (20.0, 0.0));
    assert_eq!(comp.state.scroll_count, 1);
    // 到最大偏移后回绕 0
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<ButtonScrollingCanvas>())
            .unwrap();
        c.scroll_by(1000.0, 0.0);
        assert_eq!(c.offset(), (300.0, 0.0));
    }
    root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
    root.validate();
    root.pointer_up(50.0, 50.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ButtonScrollingCanvas>())
        .unwrap();
    assert_eq!(comp.offset(), (0.0, 0.0));
    assert_eq!(comp.button_clicks, 2);
}

#[test]
fn registry_covers_docker_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.containers.Docker",
        "flexlib.controls.DockableToolBar",
        "flexlib.controls.DragScrollingCanvas",
        "flexlib.controls.ButtonScrollingCanvas",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
