//! 第18批：MDI 事件类型/效果描述符覆写/窗口状态与管理器默认行为对齐。

use super::*;
use crate::flexlib::mdi::containers::{MDIWindowControlsContainer, MDIWindowState};
use crate::flexlib::mdi::effect_classes::MDIGroupEffectItem;
use crate::flexlib::mdi::effects::{IMDIEffectsDescriptor, MDIEffectPlan, RetileWhen};
use crate::flexlib::mdi::effectsLib::{MDILinearEffects, MDIRelationalEffects, MDIVistaEffects};
use crate::flexlib::mdi::events::{MDIEffectEvent, MDIManagerEvent, MDIWindowEvent};
use crate::flexlib::mdi::MDIManager;

fn window() -> MDIWindow {
    let mut w = MDIWindow::new("Doc");
    w.x = 10.0;
    w.y = 20.0;
    w.width = 300.0;
    w.height = 200.0;
    w
}

#[test]
fn mdi_window_event_constants_and_clone() {
    assert_eq!(MDIWindowEvent::MINIMIZE, "minimize");
    assert_eq!(MDIWindowEvent::DRAG_START, "dragStart");
    assert_eq!(MDIWindowEvent::RESIZE_END, "resizeEnd");
    let mut w = window();
    w.min_width = 160.0;
    let ev = MDIWindowEvent::for_window(MDIWindowEvent::MAXIMIZE, &w)
        .with_resize_handle("topLeft")
        .with_bubbles(true);
    assert_eq!(ev.event_type, "maximize");
    assert_eq!(ev.window_title, "Doc");
    assert_eq!(ev.resize_handle.as_deref(), Some("topLeft"));
    assert!(ev.bubbles && ev.cancelable);
    assert_eq!(ev.clone_event(), ev);
}

#[test]
fn mdi_manager_event_types_and_items() {
    assert_eq!(MDIManagerEvent::WINDOW_DRAG, "windowDrag");
    assert_eq!(MDIManagerEvent::TILE, "tile");
    assert_eq!(MDIManagerEvent::CASCADE, "cascade");
    let ev = MDIManagerEvent::with_items(MDIManagerEvent::TILE, Vec::new());
    assert_eq!(ev.event_type, "tile");
    assert!(ev.effect_items.is_empty());
    assert!(ev.cancelable);
}

#[test]
fn mdi_effect_event_start_end() {
    assert_eq!(MDIEffectEvent::EFFECT_START, "effectStart");
    let e = MDIEffectEvent::new(MDIEffectEvent::EFFECT_END, "minimize", vec!["A".into()]);
    assert_eq!(e.mdi_event_type, "minimize");
    assert_eq!(e.windows, vec!["A".to_string()]);
}

#[test]
fn base_descriptor_noop_and_retile_plans() {
    let base = MDIEffectsDescriptorBase::new("base");
    let w = window();
    assert!(IMDIEffectsDescriptor::get_window_add_effect(&base, &w).is_none());
    assert!(IMDIEffectsDescriptor::get_window_focus_start_effect(&base, &w).is_none());
    assert!(IMDIEffectsDescriptor::get_window_drag_effect(&base, &w).is_none());
    assert!(IMDIEffectsDescriptor::get_window_resize_end_effect(&base, &w).is_none());
    let retile = IMDIEffectsDescriptor::re_tile_min_windows_effect(&base, &w, (5.0, 6.0));
    assert!(matches!(retile, MDIEffectPlan::Move { x_to: 5.0, y_to: 6.0, .. }));
    // 关闭：保持当前尺寸。
    assert!(matches!(
        IMDIEffectsDescriptor::get_window_close_effect(&base, &w),
        MDIEffectPlan::Resize { width_to: Some(300.0), height_to: Some(200.0), .. }
    ));
}

#[test]
fn vista_descriptor_blur_and_parallel_plans() {
    let vista = MDIVistaEffects::new();
    assert_eq!(vista.duration(), 150.0);
    let w = window();
    let add = IMDIEffectsDescriptor::get_window_add_effect(&vista, &w);
    assert_eq!(add.total_duration(), 300.0);
    assert!(add.leaves().iter().all(|p| matches!(p, MDIEffectPlan::Blur { .. })));
    let max = IMDIEffectsDescriptor::get_window_maximize_effect(&vista, &w, 800.0, 600.0, 10.0);
    assert!(max.leaves().iter().any(|p| matches!(
        p, MDIEffectPlan::Move { duration: 300.0, .. }
    )));
    let close = IMDIEffectsDescriptor::get_window_close_effect(&vista, &w);
    assert!(matches!(close, MDIEffectPlan::Blur { blur_from: 0.0, blur_to: 10.0, .. }));
    // 平铺：未对齐尺寸的项被立即 setWindowSize。
    let mut item = MDIGroupEffectItem::new(w.clone());
    item.move_to = (0.0, 0.0);
    item.width_to = 100.0;
    item.height_to = 50.0;
    let out = IMDIEffectsDescriptor::get_tile_effect(&vista, vec![item]);
    assert_eq!((out[0].window.width, out[0].window.height), (100.0, 50.0));
}

#[test]
fn linear_descriptor_single_dimension_steps() {
    let linear = MDILinearEffects::new();
    let w = window();
    let restore =
        IMDIEffectsDescriptor::get_window_restore_effect(&linear, &w, (1.0, 2.0, 30.0, 40.0));
    assert_eq!(restore.total_duration(), 400.0);
    assert!(matches!(restore, MDIEffectPlan::Sequence(_)));
    let leaves = restore.leaves();
    assert_eq!(leaves.len(), 4);
    assert!(matches!(leaves[0], MDIEffectPlan::Move { y_to: 2.0, .. }));
    assert!(matches!(leaves[2], MDIEffectPlan::Resize { width_to: Some(30.0), height_to: None, .. }));
    let close = IMDIEffectsDescriptor::get_window_close_effect(&linear, &w);
    assert!(matches!(
        close,
        MDIEffectPlan::Resize { width_to: Some(1.0), height_to: Some(1.0), duration: 100.0 }
    ));
}

#[test]
fn relational_descriptor_retile_wrapping() {
    let rel = MDIRelationalEffects::new();
    assert_eq!(rel.name(), "MDIRelationalEffects");
    let w = window();
    let min = IMDIEffectsDescriptor::get_window_minimize_effect(&rel, &w, Some((1.0, 1.0)));
    assert!(matches!(min, MDIEffectPlan::Retile { when: RetileWhen::End, .. }));
    let res = IMDIEffectsDescriptor::get_window_restore_effect(&rel, &w, (0.0, 0.0, 100.0, 100.0));
    assert!(matches!(res, MDIEffectPlan::Retile { when: RetileWhen::Start, .. }));
    assert_eq!(rel.label(), "MDIVistaEffects");
}

#[test]
fn mdi_window_state_and_context_menu() {
    assert_eq!(MDIWindowState::NORMAL, 0);
    assert_eq!(MDIWindowState::MINIMIZED, 1);
    assert_eq!(MDIWindowState::MAXIMIZED, 2);
    assert_eq!(MDIWindowState::from_state(1).to_state(), 1);

    let mut w = window();
    assert_eq!(w.window_state(), 0);
    let items = w.context_menu_items();
    assert_eq!(items[0], (MDIWindow::CONTEXT_MENU_LABEL_MINIMIZE, true));
    assert_eq!(items[1], (MDIWindow::CONTEXT_MENU_LABEL_MAXIMIZE, true));
    assert_eq!(items[2], (MDIWindow::CONTEXT_MENU_LABEL_RESTORE, false));
    w.minimize();
    assert_eq!(w.window_state(), 1);
    assert_eq!(w.context_menu_items()[0].1, false);
    assert_eq!(w.context_menu_items()[2].1, true);
    w.close();
    assert!(w.closed);
}

#[test]
fn mdi_window_save_style_and_title_accessors() {
    let mut w = window();
    assert_eq!(w.get_title_text_field(), "Doc");
    assert_eq!(w.get_title_icon_object(), None);
    w.save_style(0.5);
    assert!(w.style_saved);
    assert_eq!(w.restore_style(), Some(0.5));
    assert!(!w.style_saved);
    w.maximize(800.0, 600.0);
    assert_eq!(w.saved_window_rect(), Some((10.0, 20.0, 300.0, 200.0)));
    w.un_minimize_alias();
}

#[test]
fn mdi_window_controls_container_visibility() {
    let cc = MDIWindowControlsContainer::new().with_window("Doc");
    assert_eq!(cc.visible_buttons(true, true), vec!["minimize", "maximizeRestore", "close"]);
    assert_eq!(cc.visible_buttons(true, false), vec!["minimize", "maximizeRestore"]);
    assert!(cc.visible_buttons(false, true).is_empty());
    assert_eq!(cc.window_title.as_deref(), Some("Doc"));
}

#[test]
fn mdi_manager_effects_context_menu_and_default_behavior() {
    let mut m = MDIManager::new(800.0, 600.0);
    assert_eq!(m.effects_name, "MDIEffectsDescriptorBase");
    m.set_effects("MDIVistaEffects", 150.0);
    assert_eq!((m.effects_name.as_str(), m.effects_duration), ("MDIVistaEffects", 150.0));
    assert_eq!(m.context_menu_items().len(), 4);

    m.add(window());
    m.add(window());
    let affected = m.execute_default_behavior(MDIManagerEvent::CASCADE);
    assert_eq!(affected.len(), 2);
    assert!(m.execute_default_behavior("unknown").is_empty());
    assert!(MDIManager::global().container_width > 0.0);

    m.minimize_window(0);
    let affected = m.execute_default_behavior("showAll");
    assert_eq!(affected, vec![0]);
    assert!(!m.window_list[0].minimized);

    m.position(1);
    assert_eq!(m.window_list[1].x, 30.0);
}