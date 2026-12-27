//! 调度族第10批单测。

use super::*;
use crate::core::{ClassRegistry, Color, Event, EventKind, Size, UiRoot};
use crate::flexlib::scheduling::{ScheduleViewer, SimpleScheduleEntry, Timeline};
use crate::mx::Application;

fn app_root(w: f32, h: f32) -> (UiRoot, usize) {
    let mut root = UiRoot::new(w, h);
    let app = root.mount(Some(Box::new(Application::new(w, h))), None);
    (root, app)
}

#[test]
fn simple_schedule_entry_measure() {
    let e = SimpleScheduleEntry::new("Meeting", 9.0, 11.0);
    assert_eq!(e.duration(), 2.0);
    let s = e.measured_size();
    // 宽度取文本宽+12 与 时长*20 的较大值（2*20=40）
    assert!(s.w >= 40.0);
    assert_eq!(s.h, 20.0);
    assert_eq!(e.color, Color::from_rgb(0x44, 0x88, 0xCC));
    let mut long = SimpleScheduleEntry::new("X", 0.0, 10.0);
    long.color = Color::from_rgb(255, 0, 0);
    assert_eq!(long.measured_size().w, 200.0);

    let mut root = UiRoot::new(200.0, 150.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 150.0))), None);
    let id = root.mount(Some(Box::new(long)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).text, "X");
    assert_eq!(
        root.tree.node(id).background_color,
        Some(Color::from_rgb(255, 0, 0))
    );
}

#[test]
fn schedule_viewer_measure_layout_and_click_select() {
    let sv = ScheduleViewer::new()
        .with_hours(8.0, 12.0)
        .with_entries(vec!["A".into(), "B".into(), "C".into()]);
    assert_eq!(sv.hour_count(), 5);
    let m = sv.measure_viewer();
    // 宽 5*30=150，高 24 + 3*22 = 90
    assert_eq!(m, Size::new(150.0, 90.0));

    let (mut root, app) = app_root(300.0, 200.0);
    let id = root.mount(
        Some(Box::new(
            ScheduleViewer::new()
                .with_hours(8.0, 10.0)
                .with_entries(vec!["A".into(), "B".into()]),
        )),
        Some(app),
    );
    root.validate();
    // 3 列 * 30 = 90 vs 最小 120；高 24+2*22=68
    assert_eq!(root.tree.node(id).actual, Size::new(120.0, 68.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 3 + 2); // 3 列标题 + 2 行
    assert_eq!(root.tree.node(kids[0]).text, "8:00");
    assert_eq!(root.tree.node(kids[1]).text, "9:00");
    assert_eq!(root.tree.node(kids[2]).text, "10:00");
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[1]).pos, (30.0, 0.0));
    assert_eq!(root.tree.node(kids[2]).pos, (60.0, 0.0));
    assert_eq!(root.tree.node(kids[3]).text, "A");
    assert_eq!(root.tree.node(kids[3]).pos, (0.0, 24.0));
    assert_eq!(root.tree.node(kids[4]).pos, (0.0, 46.0));
    assert_eq!(root.tree.node(kids[3]).actual, Size::new(120.0, 22.0));

    // 点击选中下一项
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScheduleViewer>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.selected, Some(0));
    assert_eq!(comp.selected_label(), Some("A"));

    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<ScheduleViewer>())
        .unwrap();
    assert_eq!(comp.clicks, 3);
    assert_eq!(comp.selected, Some(0)); // 2 项循环回 0
}

#[test]
fn timeline_ticks_marker_and_click_moves_time() {
    let mut tl = Timeline::new().with_range(8.0, 12.0);
    assert_eq!(tl.span(), 4.0);
    assert_eq!(tl.tick_count(), 5); // 8..=12
    assert_eq!(tl.current_time, 8.0);
    assert_eq!(tl.measure_timeline(), Size::new(4.0 * 30.0, 28.0));
    assert_eq!(tl.time_to_x(8.0), 0.0);
    assert_eq!(tl.time_to_x(10.0), 60.0);
    assert_eq!(tl.x_to_time(60.0), 10.0);
    tl.advance_current();
    assert_eq!(tl.current_time, 9.0);

    let (mut root, app) = app_root(300.0, 200.0);
    let id = root.mount(Some(Box::new(Timeline::new().with_range(8.0, 12.0))), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(120.0, 28.0));
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 5 + 1); // 5 刻度 + 1 标记
    assert_eq!(root.tree.node(kids[0]).text, "8:00");
    assert_eq!(root.tree.node(kids[4]).text, "12:00");
    assert_eq!(root.tree.node(kids[0]).pos, (0.0, 0.0));
    assert_eq!(root.tree.node(kids[2]).pos, (60.0, 0.0));
    // 标记初始位于 start_time
    assert_eq!(root.tree.node(kids[5]).pos, (0.0, 0.0));

    // 点击：current_time 前进 1 并计数
    root.dispatch(Event::with_target(EventKind::Click, id));
    root.flush_events();
    root.validate();
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Timeline>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert_eq!(comp.current_time, 9.0);
    let kids = root.tree.node(id).children.clone();
    assert_eq!(root.tree.node(kids[5]).pos, (30.0, 0.0));

    // 连续点击越过 end_time 时回绕到 start（再点 4 次：10,11,12,回绕 8）
    for _ in 0..4 {
        root.dispatch(Event::with_target(EventKind::Click, id));
        root.flush_events();
    }
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<Timeline>())
        .unwrap();
    assert_eq!(comp.clicks, 5);
    assert_eq!(comp.current_time, 8.0);
}

#[test]
fn registry_covers_scheduling_batch() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.scheduling.ScheduleViewer",
        "flexlib.scheduling.Timeline",
        "flexlib.scheduling.scheduleClasses.SimpleScheduleEntry",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
}
