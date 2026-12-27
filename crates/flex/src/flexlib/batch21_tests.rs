//! 第21批：TreeGrid 树语义 + ScheduleViewer/ScheduleNavigator/Schedule 视图层。

use super::*;
use crate::flexlib::controls::TreeGrid;
use crate::flexlib::scheduling::scheduleClasses::{Schedule, ScheduleNavigator};
use crate::flexlib::scheduling::ScheduleViewer;

#[test]
fn treegrid_branch_open_close_and_visible_rows() {
    let mut grid = TreeGrid::new().with_data(
        vec!["Name".into(), "Value".into()],
        vec![
            vec!["Root".into(), "1".into()],
            vec!["Child A".into(), "2".into()],
            vec!["Child B".into(), "3".into()],
            vec!["Leaf".into(), "4".into()],
        ],
    ).with_depths(vec![0, 1, 1, 0]);
    assert!(grid.is_branch(0));
    assert!(!grid.is_branch(1));
    assert_eq!(grid.visible_rows(), vec![0, 3]); // Root 未展开，子行隐藏
    grid.open_item_at(0);
    assert!(grid.is_item_open(0));
    assert_eq!(grid.visible_rows(), vec![0, 1, 2, 3]);
    grid.close_item_at(0);
    assert!(!grid.is_item_open(0));
    grid.open_item_at(0);
    grid.close_all_items();
    assert!(grid.open_items.is_empty());
    grid.dispatch_tree_event("open");
    assert_eq!(grid.last_tree_event.as_deref(), Some("open"));
}

#[test]
fn treegrid_item_icons_follow_open_state() {
    let mut grid = TreeGrid::new().with_data(
        vec!["Name".into()],
        vec![vec!["Root".into()], vec!["Child".into()]],
    ).with_depths(vec![0, 1]);
    grid.set_item_icon(0, "closed.png", "open.png");
    assert_eq!(grid.item_to_icon(0).as_deref(), Some("closed.png"));
    grid.open_item_at(0);
    assert_eq!(grid.item_to_icon(0).as_deref(), Some("open.png"));
    assert_eq!(grid.item_to_icon(1), None);
}

#[test]
fn schedule_viewer_goto_and_selection() {
    let mut v = ScheduleViewer::new().with_entries(vec!["A".into(), "B".into()]);
    v.content_width = 100.0;
    v.start_date = 0.0;
    v.end_date = 10_000.0;
    v.goto_time(2_500.0);
    assert_eq!(v.x_position, 25.0);
    v.move_to_time(5_000.0);
    assert_eq!(v.x_position, 50.0);
    v.goto_entry(1);
    assert_eq!(v.y_position, 22.0);
    v.set_selected_item(Some(1));
    assert_eq!(v.selected_items, vec![1]);
    v.set_selected_items(&[0, 1]);
    assert_eq!(v.selected_items, vec![0]); // 单选只保留第一个
    v.allow_multiple_selection = true;
    v.set_selected_items(&[0, 1]);
    assert_eq!(v.selected_items, vec![0, 1]);
    assert_eq!(v.selected, Some(0));
}

#[test]
fn schedule_navigator_goto_time_and_entry() {
    let mut nav = ScheduleNavigator::new();
    nav.content_width = 800.0;
    nav.start_date_ms = 0.0;
    nav.end_date_ms = 86_400_000.0;
    nav.goto_time(21_600_000.0);
    assert_eq!(nav.x_position, 200.0);
    assert_eq!(nav.current_time, 360.0);
    nav.entries = vec![
        (0.0, 3_600_000.0, "Morning".into()),
        (3_600_000.0, 7_200_000.0, "Midday".into()),
    ];
    nav.goto_entry(1);
    assert_eq!(nav.x_position, (3_600_000.0 * 800.0 / 86_400_000.0) as f32);
    assert_eq!(nav.y_position, 22.0);
    nav.move_to_entry(1);
    assert!(nav.animate_to_x.is_some());
    assert_eq!(nav.animate_to_y, Some(22.0));
    nav.on_scroll(10.0, 5.0);
    assert_eq!(nav.x_position_with_offset(), nav.x_position + nav.x_offset);
    nav.set_x_position_with_offset(100.0);
    assert_eq!(nav.x_position, 100.0);
    let before = nav.current_time;
    nav.mouse_wheel_handler(1.0);
    assert_eq!(nav.current_time, before + 15.0);
}

#[test]
fn schedule_initialize_view_layers() {
    let mut s = Schedule::new();
    assert!(!s.is_viewlayers_initialized);
    s.initialize();
    assert!(s.is_viewlayers_initialized);
    assert!(s.entry_layout_factory.is_some());
    assert!(s.background_layout_factory.is_some());
    assert_eq!(s.entry_layout_impl_name, s.entry_layout_factory);
    assert!(s.has_content);
    s.attach_navigator(ScheduleNavigator::new());
    assert!(s.navigator.is_some());
}