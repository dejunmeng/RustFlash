//! 第13批（mdi 事件/效果/容器占位 + treeGridClasses）单测。

use super::*;
use crate::core::{Size, UiRoot};
use crate::flexlib::controls::treeGridClasses::{TreeGridItemRenderer, TreeGridListData};
use crate::flexlib::mdi::containers::{
    MDICanvas, MDIResizeHandle, MDIWindow, MDIWindowControlsContainer, MDIWindowState,
};
use crate::flexlib::mdi::effects::MDIEffectsDescriptorBase;
use crate::flexlib::mdi::effectsLib::{
    MDILinearEffects, MDIRelationalEffects, MDIVistaEffects,
};
use crate::flexlib::mdi::events::{MDIEffectEvent, MDIManagerEvent, MDIWindowEvent};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn mdi_events_fields_clone_and_names() {
    let win = MDIWindow::new("Doc 1");
    let w = MDIWindowEvent::for_window(MDIWindowEvent::MINIMIZE, &win);
    assert_eq!(w.window_title, "Doc 1");
    assert_eq!(w.event_type, "minimize");
    assert!(w.cancelable);
    assert_eq!(w.clone_event(), w);
    assert!(!format!("{:?}", w).is_empty());
    assert!(!MDIWindowEvent::EVENT_NAME.is_empty());

    let m = MDIManagerEvent::for_window(MDIManagerEvent::WINDOW_ADD, &win);
    assert_eq!(m.event_type, "windowAdd");
    assert_eq!(m.window_title, "Doc 1");
    assert_eq!(m.clone_event(), m);
    assert!(!MDIManagerEvent::EVENT_NAME.is_empty());

    let e = MDIEffectEvent::for_windows(
        MDIEffectEvent::EFFECT_START,
        MDIManagerEvent::WINDOW_ADD,
        vec!["Doc 1"],
    );
    assert_eq!(e.mdi_event_type, "windowAdd");
    assert_eq!(e.windows, vec!["Doc 1".to_string()]);
    assert_eq!(e.clone(), e);
    assert!(!MDIEffectEvent::EVENT_NAME.is_empty());
}

#[test]
fn mdi_effect_descriptors() {
    let base = MDIEffectsDescriptorBase::new("custom");
    assert_eq!(base.name(), "custom");
    assert_eq!(MDIEffectsDescriptorBase::default().name(), "");

    let v = MDIVistaEffects::default();
    assert_eq!(v.name(), "MDIVistaEffects");
    assert_eq!(MDIVistaEffects::new().name(), "MDIVistaEffects");
    let l = MDILinearEffects::default();
    assert_eq!(l.name(), "MDILinearEffects");
    let r = MDIRelationalEffects::default();
    assert_eq!(r.name(), "MDIRelationalEffects");
    assert_eq!(r.label(), "MDIVistaEffects");
}

#[test]
fn mdi_container_placeholders_and_reexports() {
    let st = MDIWindowState::new(true, false);
    assert!(st.maximized);
    assert!(!st.minimized);
    assert_eq!(MDIWindowState::default(), MDIWindowState { maximized: false, minimized: false });

    let (mut root, app) = app_root(200.0, 150.0);
    let h = root.mount(Some(Box::new(MDIResizeHandle::new())), Some(app));
    root.validate();
    assert_eq!(root.tree.node(h).actual, Size::new(8.0, 8.0));
    root.pointer_up(2.0, 2.0);
    let comp = root
        .component(h)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<MDIResizeHandle>())
        .unwrap();
    assert_eq!(comp.clicks, 1);

    let (mut root, app) = app_root(200.0, 150.0);
    let c = MDIWindowControlsContainer::new().with_buttons(vec!["_".into(), "[]".into(), "X".into()]);
    assert_eq!(c.measured_size(), Size::new(48.0, 16.0));
    let id = root.mount(Some(Box::new(c)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(48.0, 16.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3);
    assert_eq!(root.tree.node(kids[0]).text, "_");
    assert_eq!(root.tree.node(kids[1]).pos, (16.0, 0.0));
    assert_eq!(root.tree.node(kids[2]).pos, (32.0, 0.0));
    root.dispatch(crate::core::Event::with_target(crate::core::EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<MDIWindowControlsContainer>())
        .unwrap();
    assert_eq!(comp.clicks, 1);

    // 既有 MDIWindow/MDICanvas 可从 mdi::containers 使用
    let w = MDIWindow::new("Doc");
    assert_eq!(w.title, "Doc");
    let canvas = MDICanvas::new().with_windows(vec!["Doc".into()]);
    assert_eq!(canvas.windows.len(), 1);
    let _ = MDICanvas::default();
}

#[test]
fn tree_grid_classes_structures() {
    let mut r = TreeGridItemRenderer::new("Alpha");
    assert_eq!(r.text, "Alpha");
    assert!(!r.selected);
    assert_eq!(r.clicks, 0);
    r.click();
    assert!(r.selected);
    assert_eq!(r.clicks, 1);
    r.click();
    assert!(!r.selected);
    assert_eq!(r.clicks, 2);

    let d = TreeGridListData::new(2, 1);
    assert_eq!((d.row, d.column), (2, 1));
    assert_eq!(TreeGridListData::default(), TreeGridListData::new(0, 0));
    assert_eq!(TreeGridItemRenderer::default().text, "");
}
