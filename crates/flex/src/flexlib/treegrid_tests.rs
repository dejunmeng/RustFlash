//! 树形表格族第7批单测。

use super::*;
use crate::core::{ClassRegistry, Event, EventKind, Size, UiRoot};
use crate::flexlib::containers::ConvertibleTreeList;
use crate::flexlib::controls::{TreeGrid, TreeGridColumn};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn tree_grid_column_measure() {
    let col = TreeGridColumn::new("Name", "name");
    let s = col.measured_size();
    let expect_w = (4.0 * 12.0 * 0.55 + 16.0f32).max(60.0);
    assert!((s.w - expect_w).abs() < 1e-3, "w={}", s.w);
    assert_eq!(s.h, 22.0);
    let col2 = TreeGridColumn::new("Wide Header", "wide").with_width(150.0);
    assert_eq!(col2.measured_size(), Size::new(150.0, 22.0));

    let (mut root, app) = app_root(300.0, 200.0);
    let id = root.mount(Some(Box::new(col2)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(150.0, 22.0));
    assert_eq!(root.tree.node(id).text, "Wide Header");
}

#[test]
fn tree_grid_measure_children_and_click_selection() {
    let (mut root, app) = app_root(400.0, 300.0);
    let g = TreeGrid::new().with_data(
        vec!["Name".into(), "Type".into()],
        vec![
            vec!["Alpha".into(), "Folder".into()],
            vec!["Beta".into(), "File".into()],
            vec!["Gamma".into(), "File".into()],
        ],
    );
    let expect = g.measure_grid();
    // 宽 2*90=180，高 22 + 3*20 = 82
    assert_eq!(expect, Size::new(180.0, 82.0));
    let id = root.mount(Some(Box::new(g)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, expect);

    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2 + 3); // 表头 2 + 行 3
    assert_eq!(root.tree.node(kids[0]).text, "Name");
    assert_eq!(root.tree.node(kids[1]).text, "Type");
    assert_eq!(root.tree.node(kids[2]).text, "Alpha | Folder");
    // 表头定位
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (90.0, 0.0));
    // 行定位
    assert_eq!(root.tree.node(kids[2]).pos, (0.0, 22.0));
    assert_eq!(root.tree.node(kids[3]).pos, (0.0, 42.0));
    assert_eq!(root.tree.node(kids[4]).pos, (0.0, 62.0));
    assert_eq!(root.tree.node(kids[2]).actual, Size::new(180.0, 20.0));

    // 点击（命中行子节点无组件；直接向 grid 派发 Click）
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<TreeGrid>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected_row, Some(0));

    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<TreeGrid>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
    assert_eq!(comp.selected_row, Some(1));

    // 循环到 0
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<TreeGrid>())
        .unwrap();
    assert_eq!(comp.selected_row, Some(0));
    assert_eq!(comp.clicks, 4);
}

#[test]
fn convertible_tree_list_measure_and_toggle() {
    let mut list = ConvertibleTreeList::new().with_items(vec![
        "Root".into(),
        "Child A".into(),
        "Child B".into(),
    ]);
    let m = list.measure_list();
    // 高 = 4*2 + 3*20 = 68，宽 ≥ 80
    assert_eq!(m.h, 68.0);
    assert!(m.w >= 80.0);
    assert!(list.expanded);
    assert!(list.select(1));
    assert_eq!(list.selected_label(), Some("Child A"));
    assert!(!list.select(9));

    let (mut root, app) = app_root(300.0, 200.0);
    let id = root.mount(Some(Box::new(list)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual.h, 68.0);
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3);
    assert_eq!(root.tree.node(kids[0]).text, "Root");
    assert_eq!(root.tree.node(kids[1]).pos, (4.0, 24.0));
    assert!(root.tree.node(kids[2]).visible);

    // 点击选中下一项并折叠（只保留 Root 可见）
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ConvertibleTreeList>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    // 挂载前 select(1) 已把 selected 置为 1，点击后循环到 2
    assert_eq!(comp.selected, Some(2));
    assert!(!comp.expanded);
    let kids = root.tree.node(id).children.clone();
    assert!(root.tree.node(kids[0]).visible);
    assert!(!root.tree.node(kids[1]).visible);
    assert!(!root.tree.node(kids[2]).visible);

    // 再点击展开并选中下一个
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ConvertibleTreeList>())
        .unwrap();
    assert_eq!(comp.clicks, 2);
    assert_eq!(comp.selected, Some(0));
    assert!(comp.expanded);
    let kids = root.tree.node(id).children.clone();
    assert!(root.tree.node(kids[2]).visible);
}

#[test]
fn registry_covers_treegrid_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.controls.TreeGrid",
        "flexlib.controls.TreeGridColumn",
        "flexlib.containers.ConvertibleTreeList",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
