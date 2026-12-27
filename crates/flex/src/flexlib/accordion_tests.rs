//! 手风琴族第5批单测。

use super::*;
use crate::core::{ClassRegistry, DirtyFlags, Size, UiRoot};
use crate::flexlib::baseClasses::AccordionBase;
use crate::flexlib::containers::{HAccordion, VAccordion};
use crate::flexlib::controls::{AccordionHeader, CanvasButtonAccordionHeader};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn accordion_base_measure_and_selection() {
    let mut acc = AccordionBase::new(false);
    acc.add_panel("One", 200.0, 40.0);
    acc.add_panel("Two", 200.0, 60.0);
    assert_eq!(acc.num_panels(), 2);
    assert_eq!(acc.selected_index(), 0);
    assert_eq!(acc.selected_label(), Some("One"));
    // 垂直测量：header 22*2 + 选中内容 40 = 84；宽度取内容宽 200
    let m = acc.measure_accordion();
    assert_eq!(m, Size::new(200.0, 22.0 * 2.0 + 40.0));
    assert!(acc.select(1));
    assert_eq!(acc.selected_index(), 1);
    assert_eq!(acc.selected_label(), Some("Two"));
    let m2 = acc.measure_accordion();
    assert_eq!(m2.h, 22.0 * 2.0 + 60.0);
    assert!(!acc.select(9));
    acc.select_next();
    assert_eq!(acc.selected_index(), 0);

    // 横向：header 22*2 + 选中内容宽 200 = 244；高度取最大内容高 60
    let mut hacc = AccordionBase::new(true);
    hacc.add_panel("A", 200.0, 40.0);
    hacc.add_panel("B", 100.0, 60.0);
    let hm = hacc.measure_accordion();
    assert_eq!(hm, Size::new(22.0 * 2.0 + 200.0, 60.0));
}

#[test]
fn vaccordion_layout_and_click_switches_panels() {
    let (mut root, app) = app_root(300.0, 200.0);
    let mut v = VAccordion::new();
    v.add_panel("One", 200.0, 40.0);
    v.add_panel("Two", 200.0, 60.0);
    let id = root.mount(Some(Box::new(v)), Some(app));
    root.validate();
    // 测量高度：44 + 40 = 84
    assert_eq!(root.tree.node(id).actual, Size::new(200.0, 84.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 4);
    // header0 (0,0), content0 (0,22) 可见；header1 (0,62), content1 隐藏
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (0.0, 22.0));
    assert!(root.tree.node(kids[1]).visible);
    assert_eq!(root.tree.node(kids[2]).pos, (0.0, 62.0));
    assert!(!root.tree.node(kids[3]).visible);

    // 点击 accordion 自身区域（header 是子节点，点击正文空白循环到下一个）
    let hit = root.pointer_up(10.0, 30.0);
    assert_eq!(hit, Some(kids[1])); // 落在 content0
    // 直接向 accordion 派发 Click 验证切换
    root.dispatch(crate::core::Event::with_target(crate::core::EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<VAccordion>())
        .unwrap();
    assert_eq!(comp.selected_index(), 1);
    assert_eq!(comp.clicks(), 1);
    // 重新布局后 content1 可见、content0 隐藏
    let kids = root.tree.node(id).children.clone();
    assert!(!root.tree.node(kids[1]).visible);
    assert!(root.tree.node(kids[3]).visible);
    assert_eq!(root.tree.node(id).actual.h, 22.0 * 2.0 + 60.0);
}

#[test]
fn haccordion_horizontal_layout() {
    let (mut root, app) = app_root(400.0, 200.0);
    let mut h = HAccordion::new();
    h.add_panel("A", 120.0, 80.0);
    h.add_panel("B", 160.0, 80.0);
    let id = root.mount(Some(Box::new(h)), Some(app));
    root.validate();
    // 宽度 44 + 120 = 164，高度 80
    assert_eq!(root.tree.node(id).actual, Size::new(164.0, 80.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (22.0, 0.0));
    assert_eq!(root.tree.node(kids[2]).pos, (22.0 + 120.0, 0.0));
    assert!(root.tree.node(kids[1]).visible);
    assert!(!root.tree.node(kids[3]).visible);
    // 切换
    {
        let c = root
            .component_mut(id)
            .and_then(|c| c.as_any_mut())
            .and_then(|a| a.downcast_mut::<HAccordion>())
            .unwrap();
        assert!(c.select(1));
    }
    root.tree.node_mut(id).dirty.insert(DirtyFlags::ALL);
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert!(!root.tree.node(kids[1]).visible);
    assert!(root.tree.node(kids[3]).visible);
    assert_eq!(root.tree.node(kids[3]).pos, (44.0, 0.0));
}

#[test]
fn accordion_header_measure_and_click() {
    let (mut root, app) = app_root(300.0, 200.0);
    let h = AccordionHeader::new("Personal Information");
    let expect_w = ("Personal Information".chars().count() as f32 * 12.0 * 0.55 + 16.0).max(60.0);
    let id = root.mount(Some(Box::new(h)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).measured, Size::new(expect_w, 22.0));
    assert_eq!(root.tree.node(id).text, "Personal Information");
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<AccordionHeader>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert!(comp.selected);
    root.pointer_up(5.0, 5.0);
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<AccordionHeader>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
    assert!(!comp.selected);
}

#[test]
fn canvas_button_accordion_header_with_children() {
    let (mut root, app) = app_root(300.0, 200.0);
    let id = root.mount(
        Some(Box::new(CanvasButtonAccordionHeader::new("Header"))),
        Some(app),
    );
    root.tree.node_mut(id).explicit = Size::new(120.0, 24.0);
    let child = root.mount(Some(Box::new(crate::mx::Label::new("Inner"))), Some(id));
    root.tree.node_mut(child).pos = (4.0, 2.0);
    root.tree.node_mut(child).percent.w = 100.0;
    root.validate();
    assert_eq!(root.tree.node(child).actual.w, 120.0);
    // 点击空白处（child 在 (4,2) 起，点击 (2,2) 命中 header 自身）
    let hit = root.pointer_up(2.0, 2.0);
    assert_eq!(hit, Some(id));
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<CanvasButtonAccordionHeader>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert!(comp.selected);
}

#[test]
fn registry_covers_accordion_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.baseClasses.AccordionBase",
        "flexlib.containers.HAccordion",
        "flexlib.containers.VAccordion",
        "flexlib.controls.AccordionHeader",
        "flexlib.controls.CanvasButtonAccordionHeader",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
