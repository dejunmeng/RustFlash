//! 第19批：调度核心——日期换算/位置换算/选择集/时间描述符接口/条目布局接口。

use super::*;
use crate::flexlib::scheduling::scheduleClasses::layout::{
    AbstractEntryLayout, BestFitLayout, CollectionEvent, EntryLayoutItem, IEntryLayout, Layout,
};
use crate::flexlib::scheduling::timeline_classes::{
    ITimeDescriptor, ITimelineEntryRenderer, SimpleTimeDescriptor, SimpleTimelineEntryRenderer,
    TimeRangeDescriptorUtil,
};
use crate::flexlib::scheduling::{DatePositionConverter, DateUtil, Selection};

#[test]
fn date_util_split_time_offset_matches_set_time() {
    assert_eq!(DateUtil::split_time_offset(0.0), (0.0, 0.0, 0.0, 0.0));
    assert_eq!(DateUtil::split_time_offset(3_723_004.0), (1.0, 2.0, 3.0, 4.0));
    assert_eq!(DateUtil::split_time_offset(25.0 * 3_600_000.0), (1.0, 0.0, 0.0, 0.0));
    let base = 10.0 * DateUtil::DAY_IN_MILLISECONDS;
    assert_eq!(DateUtil::set_time_components(base, 3_600_000.0), base + 3_600_000.0);
    assert_eq!(DateUtil::set_time_components(base, -1.0), base - 1.0 + DateUtil::DAY_IN_MILLISECONDS);
}

#[test]
fn date_position_converter_date_round_trip() {
    let c = DatePositionConverter::new(1_000.0, 200.0, 10_000.0);
    assert_eq!(c.position_to_date(100.0), 6_000.0);
    assert_eq!(c.date_to_position(6_000.0), 100.0);
    assert_eq!(c.date_to_position(1_000.0), 0.0);
    assert!(c.to_string().contains("startDateMilliseconds:1000"));
    assert!(c.to_string().contains("totalMilliseconds:10000"));
}

#[test]
fn selection_count_and_single_mode() {
    let mut s: Selection<String> = Selection::new();
    assert_eq!(s.get_number_of_selected_items(), 0);
    assert!(s.is_empty());
    s.add_item("a".into());
    s.add_item("b".into()); // 单选覆盖
    assert_eq!(s.get_number_of_selected_items(), 1);
    assert_eq!(s.selected_item(), Some(&"b".to_string()));
    s.allow_multiple_selection = true;
    s.add_item("c".into());
    assert_eq!(s.len(), 2);
    s.remove_item(&"b".to_string());
    assert_eq!(s.get_number_of_selected_items(), 1);
    s.set_selected_item(Some("x".into()));
    assert_eq!(s.selected_items(), &["x".to_string()]);
}

#[test]
fn time_descriptor_trait_and_renderer_trait() {
    let mut d = SimpleTimeDescriptor::new(3_600_000.0, "L:NNAA");
    assert_eq!(ITimeDescriptor::get_date(&d), 3_600_000.0);
    ITimeDescriptor::set_date(&mut d, 7_200_000.0);
    ITimeDescriptor::set_description(&mut d, "DD/MM/YY");
    assert_eq!(ITimeDescriptor::get_description(&d), "DD/MM/YY");

    let mut r = SimpleTimelineEntryRenderer::new();
    ITimelineEntryRenderer::set_data(&mut r, &d);
    assert_eq!(r.get_data().map(|x| x.date), Some(7_200_000.0));
    assert_eq!(ITimelineEntryRenderer::get_data(&r).unwrap().description, "DD/MM/YY");
    assert_eq!(
        TimeRangeDescriptorUtil::get_default_time_range_descriptor().len(),
        TimeRangeDescriptorUtil::default_time_range_descriptor().len()
    );
}

#[test]
fn entry_layout_trait_crud_and_move() {
    let mut layout = AbstractEntryLayout::new(20.0);
    IEntryLayout::set_data_provider(&mut layout, vec!["a".into(), "b".into(), "c".into()]);
    assert_eq!(layout.items.len(), 3);
    assert_eq!(layout.find_layout_item(1).map(|it| it.row), Some(1));
    assert_eq!(layout.find_layout_item(9), None);

    IEntryLayout::add_item(&mut layout, &CollectionEvent::add(vec!["d".into()], 3));
    assert_eq!(layout.data_provider(), &["a", "b", "c", "d"]);

    IEntryLayout::move_item(&mut layout, &CollectionEvent::move_event(vec![], 0, 2));
    assert_eq!(layout.data_provider(), &["b", "c", "a", "d"]);

    IEntryLayout::replace_item(&mut layout, &CollectionEvent::new("collectionChange", vec!["B".into()]).add_index(0));
    assert_eq!(layout.data_provider()[0], "B");

    IEntryLayout::remove_item(&mut layout, &CollectionEvent::remove(vec!["B".into()], 0));
    assert_eq!(layout.data_provider(), &["c", "a", "d"]);
    IEntryLayout::reset_item(&mut layout, &CollectionEvent::new("reset", Vec::new()));
    assert_eq!(layout.items.len(), 3);
    IEntryLayout::set_row_height(&mut layout, 30.0);
    assert_eq!(layout.items[1].y, 30.0);
    assert_eq!(layout.items[1].zoom, 1.0);
    assert!(layout.items[0].to_string().contains("EntryLayoutItem"));
}

#[test]
fn best_fit_layout_delegates_trait() {
    let mut layout = BestFitLayout::new(22.0);
    IEntryLayout::set_data_provider(&mut layout, vec!["x".into()]);
    assert_eq!(layout.row_height(), 22.0);
    assert!(layout.find_layout_item(0).is_some());
    IEntryLayout::refresh_item(&mut layout, &CollectionEvent::new("update", vec!["y".into()]).add_index(0));
    assert_eq!(layout.data_provider(), &["y"]);
    let _ = EntryLayoutItem::new(0, 0, 0.0, 0.0, 10.0, 10.0);
}

#[test]
fn layout_aggregate_holds_entry_layout() {
    let mut layout = Layout::new();
    layout.start_date = 0.0;
    layout.end_date = 86_400_000.0;
    assert_eq!(layout.total_milliseconds(), 86_400_000.0);
    layout.scroll_to(10.0, 20.0);
    assert_eq!((layout.x_position, layout.y_position), (10.0, 20.0));
    let mut entry = AbstractEntryLayout::new(20.0);
    entry.set_data_provider(vec!["a".into(), "b".into()]);
    layout.set_entry_layout(Box::new(entry));
    layout.update();
    assert!(layout.entry_layout.is_some());
}