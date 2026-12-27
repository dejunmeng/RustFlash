//! 第12批（DateUtil / scheduleClasses / layout）单测。

use super::*;
use crate::core::{ClassRegistry, Color, Event, EventKind, Size, UiRoot};
use crate::flexlib::scheduling::scheduleClasses::layout::{BackgroundLayout, SimpleLayout};
use crate::flexlib::scheduling::scheduleClasses::{
    BackgroundItem, ColoredScheduleEntry, RowLocatorItem, Schedule, ScheduleEntry,
    ScheduleNavigator,
};
use crate::flexlib::scheduling::util::DateUtil;
use crate::flexlib::scheduling::{ScheduleViewer, Timeline};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn date_util_conversions() {
    assert_eq!(DateUtil::date_to_minutes(9.0, 30.0), 570.0);
    assert_eq!(DateUtil::date_to_minutes(0.0, 0.0), 0.0);
    assert_eq!(DateUtil::minutes_to_hour_label(570.0), "09:30");
    assert_eq!(DateUtil::minutes_to_hour_label(0.0), "00:00");
    assert_eq!(DateUtil::minutes_to_hour_label(14.0 * 60.0 + 5.0), "14:05");
    assert_eq!(DateUtil::minutes_to_hour_label(-5.0), "00:00");
}

#[test]
fn schedule_entry_trait_impls_and_data_structs() {
    let s = crate::flexlib::scheduling::SimpleScheduleEntry::new("Standup", 9.0, 9.5);
    assert_eq!(s.start(), 9.0);
    assert_eq!(s.end(), 9.5);
    assert_eq!(s.label(), "Standup");

    let c = ColoredScheduleEntry::new("Review", 10.0, 11.0, Color::from_rgb(200, 0, 0));
    assert_eq!(c.start(), 10.0);
    assert_eq!(c.end(), 11.0);
    assert_eq!(c.label(), "Review");
    assert_eq!(c.color, Color::from_rgb(200, 0, 0));
    assert_eq!(c.duration(), 1.0);
    let d = ColoredScheduleEntry::default();
    assert_eq!(d.start(), 0.0);
    assert_eq!(d.end(), 1.0);

    let b = BackgroundItem::new(8.0, 12.0, "Morning");
    assert_eq!(b.label, "Morning");
    assert_eq!(b.duration(), 4.0);
    let r = RowLocatorItem::new(2, "Room B");
    assert_eq!(r.row, 2);
    assert_eq!(r.label, "Room B");
}

#[test]
fn schedule_data_and_component_click() {
    let mut sc = Schedule::new();
    assert_eq!(sc.start_hour, 8.0);
    assert_eq!(sc.end_hour, 18.0);
    sc.add_entry("A");
    sc.add_entry("B");
    assert_eq!(sc.entries.len(), 2);
    assert!(sc.select(1));
    assert_eq!(sc.selected_label(), Some("B"));
    assert!(!sc.select(9));
    assert_eq!(sc.hour_span(), 10.0);
    assert_eq!(sc.measure_schedule(), Size::new(300.0, 24.0 + 2.0 * 22.0));
    sc.click();
    assert_eq!(sc.clicks, 1);
    assert_eq!(sc.selected, Some(0));

    let (mut root, app) = app_root(400.0, 300.0);
    let mut sc = Schedule::new();
    sc.add_entry("A");
    sc.add_entry("B");
    let id = root.mount(Some(Box::new(sc)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(300.0, 68.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 2);
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 24.0));
    assert_eq!(root.tree.node(kids[1]).pos, (0.0, 46.0));
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Schedule>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected, Some(0));
    assert_eq!(comp.selected_label(), Some("A"));
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Schedule>())
        .unwrap();
    assert_eq!(comp.selected, Some(1));
}

#[test]
fn schedule_navigator_scroll_and_click() {
    let mut nav = ScheduleNavigator::new().with_range(480.0, 600.0); // 08:00..10:00
    assert_eq!(nav.current_time, 480.0);
    assert_eq!(nav.current_label(), "08:00");
    assert!(nav.scroll_by(30.0));
    assert_eq!(nav.current_time, 510.0);
    assert_eq!(nav.current_label(), "08:30");
    assert!(!nav.scroll_by(0.0));
    // 夹紧到范围
    assert!(nav.scroll_by(9999.0));
    assert_eq!(nav.current_time, 600.0);
    assert!(!nav.scroll_by(5.0));
    // click 推进 15 分钟并计数；越界回绕
    nav.current_time = 480.0;
    nav.click();
    assert_eq!(nav.clicks, 1);
    assert_eq!(nav.current_time, 495.0);
    nav.current_time = 595.0;
    nav.click();
    assert_eq!(nav.clicks, 2);
    assert_eq!(nav.current_time, 480.0);
}

#[test]
fn layout_items_and_background_layout() {
    let mut sl = SimpleLayout::new(22.0);
    sl.rows = vec![vec!["a".into(), "b".into()], vec!["c".into(), "d".into()]];
    let items: Vec<String> = vec!["1".into(), "2".into(), "3".into(), "4".into(), "5".into()];
    let laid = sl.layout_items(&items);
    assert_eq!(laid.len(), 5);
    assert_eq!(laid[0], (0, 0.0));
    assert_eq!(laid[1], (0, 0.0));
    assert_eq!(laid[2], (1, 22.0));
    assert_eq!(laid[4], (2, 44.0));
    // 空 rows 时列容量缺省 1
    let empty = SimpleLayout::new(10.0);
    let laid = empty.layout_items(&items[..3]);
    assert_eq!(laid, vec![(0, 0.0), (1, 10.0), (2, 20.0)]);

    let mut bl = BackgroundLayout::new(30.0);
    bl.items = vec!["row1".into(), "row2".into(), "row3".into()];
    assert_eq!(bl.item_y(0), 0.0);
    assert_eq!(bl.item_y(2), 60.0);
    assert_eq!(bl.height(), 90.0);
}

#[test]
fn scheduling_registry_and_existing_exports_intact() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.scheduling.ScheduleViewer",
        "flexlib.scheduling.Timeline",
        "flexlib.scheduling.scheduleClasses.SimpleScheduleEntry",
        "flexlib.scheduling.scheduleClasses.Schedule",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
    // 既有类型仍可用
    let _v = ScheduleViewer::new();
    let _t = Timeline::new();
}
