//! 第15批（Legacy flexlib 缺口补全：调度渲染/时间轴/MDI 管理器/皮肤）单测。

use super::*;
use crate::core::{ClassRegistry, Color, Size, UiRoot};
use crate::flexlib::containers::accordionClasses::AccordionHeaderLocation;
use crate::flexlib::containers::utilityClasses::AdobeFlowLayout;
use crate::flexlib::mdi::effectClasses::MDIGroupEffectItem;
use crate::flexlib::mdi::effects::IMDIEffectsDescriptor;
use crate::flexlib::mdi::{
    dash_line_segments, draw_dashed_line, draw_dashed_poly_line,
    MDIEffectsDescriptorBase as MdiEffects, MDIManager,
};
use crate::flexlib::scheduling::scheduleClasses::layout::{
    BackgroundLayout, EntryLayout, HorizontalLinesLayout, VerticalLinesLayout,
};
use crate::flexlib::scheduling::scheduleClasses::viewers::{
    BackgroundViewer, EntryViewer, HorizontalLinesViewer, VerticalLinesViewer,
};
use crate::flexlib::scheduling::scheduleClasses::{
    DatePositionConverter, GraphicUtils, LineOp, Selection,
};
use crate::flexlib::scheduling::timelineClasses::{
    SimpleTimeDescriptor, TimeRangeDescriptorUtil, TimelineLayout, TimelineViewer,
};
use crate::flexlib::scheduling::{
    AlternatingHorizontalLinesViewer, ScheduleData, SolidVerticalLinesViewer,
};

#[test]
fn date_position_converter_and_selection() {
    let c = DatePositionConverter::new(1000.0, 800.0, 24.0 * 3600.0 * 1000.0);
    assert!((c.position_to_milliseconds(400.0) - 43_200_000.0).abs() < 1e-3);
    assert!((c.milliseconds_to_position(43_200_000.0) - 400.0).abs() < 1e-6);
    assert!((c.position_to_milliseconds_absolute(0.0) - 1000.0).abs() < 1e-6);
    assert!((c.milliseconds_to_position_absolute(1000.0)).abs() < 1e-6);
    // 零宽/零时长不产生 NaN。
    let z = DatePositionConverter::default();
    assert_eq!(z.position_to_milliseconds(10.0), 0.0);
    assert_eq!(z.milliseconds_to_position(10.0), 0.0);

    let mut s: Selection<usize> = Selection::new();
    s.add_item(1);
    assert!(s.has_item(&1));
    assert_eq!(s.selected_item(), Some(&1));
    s.add_item(2); // 单选模式覆盖
    assert!(!s.has_item(&1));
    assert_eq!(s.selected_items(), &[2]);
    s.allow_multiple_selection = true;
    s.add_item(3);
    assert_eq!(s.selected_items(), &[2, 3]);
    s.remove_item(&2);
    assert_eq!(s.selected_items(), &[3]);
    s.set_selected_items(&[5, 6, 7]);
    assert_eq!(s.selected_items(), &[5, 6, 7]);
    s.clear();
    assert!(s.selected_items().is_empty());
}

#[test]
fn line_renderers_solid_and_dotted() {
    let mut solid = crate::flexlib::scheduling::LineRenderer::with_style(1.0, 0x112233, 0.5);
    let mut ops = Vec::new();
    solid.move_to(&mut ops, 0.0, 10.0);
    solid.draw_to(&mut ops, 50.0, 10.0);
    assert_eq!(ops, vec![LineOp::MoveTo(0.0, 10.0), LineOp::LineTo(50.0, 10.0)]);
    assert_eq!(solid.style().color, 0x112233);

    let mut dotted =
        crate::flexlib::scheduling::DottedHorizontalLineRenderer::with_style(1.0, 0, 1.0);
    let mut ops = Vec::new();
    dotted.move_to(&mut ops, 0.0, 5.0);
    dotted.draw_to(&mut ops, 9.0, 5.0);
    // 0..9 每 3px 一段，偶数起点（0,6）落笔。
    assert_eq!(
        ops,
        vec![
            LineOp::MoveTo(0.0, 5.0),
            LineOp::MoveTo(0.0, 5.0),
            LineOp::LineTo(3.0, 5.0),
            LineOp::MoveTo(6.0, 5.0),
            LineOp::LineTo(9.0, 5.0),
        ]
    );
    let segs = GraphicUtils::draw_dotted_horizontal_line(2.0, 0.0, 7.0);
    assert_eq!(segs.len(), 2);
    assert_eq!(segs[0], (0.0, 2.0, 3.0, 2.0));
    assert_eq!(segs[1], (6.0, 2.0, 9.0, 2.0));
    let vsegs = GraphicUtils::draw_dotted_vertical_line(4.0, 0.0, 7.0);
    assert_eq!(vsegs.len(), 2);

    let mut vd = crate::flexlib::scheduling::DottedVerticalLineRenderer::new();
    let mut ops = Vec::new();
    vd.move_to(&mut ops, 4.0, 0.0);
    vd.draw_to(&mut ops, 4.0, 3.0);
    assert!(ops.contains(&LineOp::LineTo(4.0, 3.0)));
}

#[test]
fn grid_and_background_viewers_render() {
    let mut hl = HorizontalLinesLayout::new(20.0, 3);
    let items = hl.update(200.0, 80.0, 0.0);
    assert_eq!(items.len(), 5); // 0..=ceil(80/20)=4
    assert_eq!(items[0].y, 0.0);
    assert_eq!(items[4].y, 80.0);
    assert_eq!(items[0].width, 200.0);

    let mut viewer = HorizontalLinesViewer::new();
    viewer.update_from_layout(&hl);
    let ops = viewer.render_ops();
    assert_eq!(ops.len(), 5 * 2);
    assert_eq!(ops[0], LineOp::MoveTo(0.0, 0.0));
    viewer.y_position = 20.0;
    let shifted = viewer.render_ops();
    assert_eq!(shifted[0], LineOp::MoveTo(0.0, -20.0));
    viewer.dotted_grid_lines = true;
    viewer.horizontal_grid_line_color = 0xCCCCCC;
    let dotted = viewer.render_ops();
    assert!(dotted.len() > ops.len());

    let mut vl = VerticalLinesLayout::new(4, 30.0);
    let items = vl.update(100.0, 50.0, 0.0).to_vec();
    assert_eq!(items.len(), 4); // 0,30,60,90
    assert_eq!(items[3].x, 90.0);
    assert_eq!(items[0].height, 50.0);
    assert_eq!(vl.line_positions(), vec![0.0, 30.0, 60.0, 90.0]);
    let mut vviewer = VerticalLinesViewer::new();
    vviewer.set_lines(items.iter().map(|i| (i.x, i.height)).collect(), 0.0);
    assert_eq!(vviewer.render_ops().len(), 8);
    vviewer.dotted_grid_lines = true;
    assert!(vviewer.render_ops().len() >= 8);

    // 按时间范围计算列线
    let time_items = vl.update_for_time(
        0.0,
        4.0 * 3600.0 * 1000.0,
        400.0,
        200.0,
        60.0,
        0.0,
        3600.0 * 1000.0,
        80.0,
    );
    assert!(!time_items.is_empty());
    assert_eq!(time_items[0].height, 60.0);

    let mut bl = BackgroundLayout::new(22.0);
    bl.layout_background_items(&[
        BackgroundLayoutItem::rect(0.0, 0.0, 100.0, 22.0, 0xAA0000, "Morning"),
        BackgroundLayoutItem::rect(100.0, 0.0, 50.0, 22.0, 0x00AA00, "Noon"),
    ]);
    bl.x_position = 20.0;
    let mut bviewer = BackgroundViewer::new();
    bviewer.update(&bl);
    assert_eq!(bviewer.renderers.len(), 2);
    assert_eq!(bviewer.renderers[0].x, -20.0);
    assert_eq!(bviewer.renderers[0].color, 0xAA0000);
    assert_eq!(bviewer.renderers[1].tooltip, "Noon");
    assert_eq!(bviewer.measured_size(), Size::new(150.0, 100.0));
}

#[test]
fn entry_layout_and_entry_viewer_selection() {
    let mut layout = EntryLayout::new(20.0);
    layout.start_date = 0.0;
    layout.end_date = 1000.0;
    layout.content_width = 500.0;
    layout.viewport_width = 200.0;
    layout.layout_entries(&[
        (0, 0.0, 500.0, "A".into()),
        (1, 500.0, 1000.0, "B".into()),
        (0, 200.0, 300.0, "C".into()),
    ]);
    assert_eq!(layout.items.len(), 3);
    assert_eq!(layout.items[1].x, 250.0);
    assert_eq!(layout.items[1].y, 20.0);
    assert_eq!(layout.content_height, 40.0);

    let mut viewer = EntryViewer::new();
    viewer.update(&layout);
    assert_eq!(viewer.renderers.len(), 3);
    layout.x_position = 50.0;
    viewer.update(&layout);
    assert_eq!(viewer.renderers[0].x, -50.0);

    // 点击命中重叠项：后加入的 C 在 A 上层。
    let hit = viewer.click_at(100.0, 5.0, false, false);
    assert_eq!(hit, Some(2));
    assert_eq!(viewer.selected_item(), Some(2));
    assert!(viewer.renderers[2].selected);

    viewer.allow_multiple_selection = true;
    viewer.click_at(5.0, 5.0, true, false);
    assert_eq!(viewer.selected_items(), &[2, 0]);
    viewer.click_at(400.0, 25.0, false, false);
    assert_eq!(viewer.selected_items(), &[1]);
    viewer.click_at(5.0, 5.0, true, true);
    assert_eq!(viewer.selected_items(), &[0, 1]);
    viewer.click_at(5.0, 5.0, true, false);
    assert_eq!(viewer.selected_items(), &[1]);
    assert!(viewer.click_at(-50.0, -50.0, false, false).is_none());
    assert_eq!(viewer.measured_size().h, 40.0);
}

#[test]
fn timeline_layout_and_viewer() {
    let ranges = TimeRangeDescriptorUtil::default_time_range_descriptor();
    assert_eq!(ranges.len(), 24);
    assert_eq!(ranges[0].date, 60_000.0);
    assert_eq!(ranges[0].description, "L:NNAA");
    let custom = TimeRangeDescriptorUtil::convert_array_to_time_range_descriptor(&[
        (60_000.0, "m"),
        (3_600_000.0, "h"),
    ]);
    assert_eq!(custom.len(), 2);
    let chosen =
        TimeRangeDescriptorUtil::choose_descriptor(&custom, 400.0, 3600_000.0, 80.0).unwrap();
    // 1 分钟步长宽 400/60 < 80，选择 1 小时步长。
    assert_eq!(chosen.date, 3_600_000.0);
    let none = TimeRangeDescriptorUtil::choose_descriptor(&[], 1.0, 1.0, 1.0);
    assert!(none.is_none());

    let mut layout = TimelineLayout::new()
        .with_dates(0.0, 4.0 * 3600.0 * 1000.0);
    layout.content_width = 400.0;
    layout.viewport_width = 400.0;
    layout.viewport_height = 30.0;
    layout.time_ranges = custom;
    let items = layout.update();
    // 1 小时步长 => 0..=4 共 5 个刻度，每列宽 100。
    assert_eq!(items.len(), 5);
    assert_eq!(items[0].width, 100.0);
    assert_eq!(items[3].x, 300.0);
    assert_eq!(items[0].data, Some(SimpleTimeDescriptor::new(3_600_000.0, "h")));
    assert_eq!(layout.current_date, 4.0 * 3600_000.0);

    layout.scroll_to(100.0);
    assert_eq!(layout.items[0].x, 100.0);
    let mut viewer = TimelineViewer::new();
    viewer.update(layout.clone());
    assert_eq!(viewer.renderers.len(), layout.items.len());
    assert_eq!(viewer.renderers[0].x, 0.0);
    assert_eq!(viewer.renderers[0].data.as_ref().unwrap().date, 3_600_000.0);
    let _ = viewer.measured_size();

    let empty = TimeRangeDescriptorUtil::default_time_range_descriptor();
    let mut l2 = TimelineLayout::new();
    l2.time_ranges = empty;
    l2.end_date = l2.start_date; // 时长 0 不产生 NaN/项
    assert!(l2.update().is_empty());
}

#[test]
fn schedule_data_and_sample_viewers() {
    let mut data = ScheduleData::with_seed(42);
    let simple = data.create_random_simple_schedule_entries(5);
    assert_eq!(simple.len(), 5);
    assert!(simple.iter().all(|e| e.end > e.start));
    let colored = data.create_random_colored_schedule_entries(3);
    assert_eq!(colored.len(), 3);
    let rows = data.create_rows_of_random_colored_entries(2, 4);
    assert_eq!(rows.len(), 2);
    assert_eq!(rows[0].len(), 4);
    let seq = data.create_rows_of_sequential_colored_entries(2, 3);
    assert_eq!(seq.len(), 2);
    assert_eq!(seq[0].len(), 3);
    // 可复现
    let mut a = ScheduleData::with_seed(7);
    let mut b = ScheduleData::with_seed(7);
    assert_eq!(
        a.create_random_simple_schedule_entries(2)[0].start,
        b.create_random_simple_schedule_entries(2)[0].start
    );

    let mut alt = AlternatingHorizontalLinesViewer::new(20.0, 4);
    assert_eq!(alt.measured_size(), Size::new(200.0, 80.0));
    assert_eq!(alt.lines[0].1, alt.colors[0]);
    assert_eq!(alt.lines[1].1, alt.colors[1]);
    alt.set_line_count(2);
    assert_eq!(alt.lines.len(), 2);

    let mut solid = SolidVerticalLinesViewer::new(25.0, 3);
    assert_eq!(solid.measured_size(), Size::new(75.0, 100.0));
    assert_eq!(solid.lines, vec![0.0, 25.0, 50.0]);

    let mut root = UiRoot::new(300.0, 200.0);
    let app = root.mount(
        Some(Box::new(crate::mx::Application::new(300.0, 200.0))),
        None,
    );
    let id = root.mount(Some(Box::new(alt)), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).children.len(), 2);
    assert_eq!(root.tree.node(id).actual.h, 40.0);
}

#[test]
fn mdi_manager_tile_cascade_and_window_states() {
    let mut mgr = MDIManager::new(600.0, 400.0);
    let mut w1 = MDIWindow::new("W1");
    w1.width = 200.0;
    w1.height = 150.0;
    let i1 = mgr.add(w1);
    assert_eq!(i1, 0);
    let mut w2 = MDIWindow::new("W2");
    w2.width = 200.0;
    w2.height = 150.0;
    mgr.add(w2);
    let mut w3 = MDIWindow::new("W3");
    w3.width = 200.0;
    w3.height = 150.0;
    mgr.add(w3);
    assert_eq!(mgr.window_list.len(), 3);
    assert!(mgr.window_list[1].x > mgr.window_list[0].x);
    assert!(mgr.window_list[2].has_focus);
    assert_eq!(mgr.get_open_window_list(), vec![0, 1, 2]);

    // 平铺 3 个窗口：2 列 2 行，每格 300×200。
    let items = mgr.tile(false, 0.0);
    assert_eq!(items.len(), 3);
    assert_eq!(items[0].width_to, 300.0);
    assert_eq!(items[0].height_to, 200.0);
    assert_eq!(items[0].move_to, (0.0, 0.0));
    assert_eq!(items[1].move_to, (300.0, 0.0));
    assert_eq!(items[2].move_to, (0.0, 200.0));
    assert_eq!(mgr.window_list[0].width, 300.0);
    assert_eq!(mgr.window_list[2].y, 200.0);

    // Tile + Fill：最后一个孤儿窗口占满整行。
    let filled = mgr.tile_items(true, 10.0);
    assert_eq!(filled[2].width_to, 600.0);

    // 单窗口平铺 => 最大化；再次 tile 还原。
    mgr.remove(0);
    mgr.remove(0);
    assert_eq!(mgr.window_list.len(), 1);
    mgr.tile(false, 0.0);
    assert!(mgr.window_list[0].maximized);
    assert_eq!(mgr.window_list[0].width, 600.0);
    mgr.tile(false, 0.0);
    assert!(!mgr.window_list[0].maximized);
    assert_eq!(mgr.window_list[0].width, 300.0);

    // 层叠：2 窗口 => 半容器大小。
    let mut m2 = MDIManager::new(400.0, 300.0);
    for name in ["A", "B"] {
        let mut w = MDIWindow::new(name);
        w.width = 100.0;
        w.height = 80.0;
        m2.add(w);
    }
    let items = m2.cascade();
    assert_eq!(items.len(), 2);
    assert_eq!(items[0].width_to, 200.0);
    assert_eq!(items[0].height_to, 150.0);
    assert_eq!(items[0].move_to, (0.0, 0.0));
    assert_eq!(items[1].move_to, (20.0, 40.0));
    assert_eq!(m2.window_list[1].x, 20.0);

    // 添加居中、焦点、最小化与显示全部。
    let mut m3 = MDIManager::new(400.0, 300.0);
    let mut cw = MDIWindow::new("C");
    cw.width = 100.0;
    cw.height = 60.0;
    let ci = m3.add_center(cw);
    assert_eq!((m3.window_list[ci].x, m3.window_list[ci].y), (100.0, 90.0));
    m3.minimize_window(ci);
    assert!(m3.window_list[ci].minimized);
    assert!(m3.get_open_window_list().is_empty());
    m3.show_all_windows();
    assert!(!m3.window_list[ci].minimized);
    assert!(m3.bring_to_front(ci));
    m3.resize(ci);
    assert!((m3.window_list[ci].width - 240.0).abs() < 1e-3); // 400*0.6
    m3.abs_pos(ci, 5.0, 6.0);
    assert_eq!((m3.window_list[ci].x, m3.window_list[ci].y), (5.0, 6.0));
    m3.center(ci);
    assert!((m3.window_list[ci].height - 180.0).abs() < 1e-3); // 300*0.6
    assert_eq!((m3.window_list[ci].x, m3.window_list[ci].y), (0.0, 0.0));
    let resized = m3.clone().resize_container(120.0, 120.0);
    assert!((resized.window_list[ci].width - 240.0).abs() < 1e-3);

    // 管理接口不重复加入同名窗口。
    let mut managed = MDIWindow::new("M");
    managed.width = 50.0;
    managed.height = 40.0;
    mgr.manage(managed.clone());
    mgr.manage(managed);
    assert!(mgr.window_list.iter().filter(|w| w.title == "M").count() == 1);
    m2.remove_all();
    assert!(m2.window_list.is_empty());
}

#[test]
fn mdi_group_effect_item_and_dashed_graphics() {
    let mut w = MDIWindow::new("G");
    w.x = 10.0;
    w.y = 20.0;
    w.width = 100.0;
    w.height = 80.0;
    let mut item = MDIGroupEffectItem::new(w);
    assert_eq!(item.width_from, 100.0);
    assert_eq!(item.height_from, 80.0);
    item.width_to = 200.0;
    item.height_to = 120.0;
    item.move_to = (5.0, 6.0);
    assert!(!item.is_correct_size());
    assert!(!item.is_correct_position());
    assert!(!item.is_in_place());
    item.apply();
    assert_eq!((item.window.x, item.window.y), (5.0, 6.0));
    assert!(item.is_correct_size());
    assert!(item.is_correct_position());
    assert!(item.is_in_place());

    let segs = draw_dashed_line(&[10.0, 5.0], 0.0, 0.0, 30.0, 0.0);
    assert!(!segs.is_empty());
    let first = segs.iter().find(|s| s.4).unwrap();
    assert_eq!((first.0, first.1, first.2, first.3), (0.0, 0.0, 10.0, 0.0));
    let poly = draw_dashed_poly_line(&[4.0, 4.0], &[(0.0, 0.0), (8.0, 0.0), (8.0, 8.0)]);
    assert!(poly.len() >= 2);
    let mut state = crate::flexlib::mdi::DashState::new();
    let s = dash_line_segments(&[8.0], &mut state, 0.0, 0.0, 10.0, 0.0);
    assert_eq!(s.len(), 2);
    let s2 = dash_line_segments(&[8.0], &mut state, 10.0, 0.0, 20.0, 0.0);
    assert!(s2.len() >= 1);

    let effects = MdiEffects::new("fx").with_duration(25.0);
    assert_eq!(IMDIEffectsDescriptor::name(&effects), "fx");
    assert_eq!(IMDIEffectsDescriptor::duration(&effects), 25.0);
    let mut w2 = MDIWindow::new("G2");
    w2.width = 50.0;
    w2.height = 40.0;
    let restore = IMDIEffectsDescriptor::get_window_restore_effect(
        &effects,
        &w2,
        (1.0, 2.0, 30.0, 40.0),
    );
    assert_eq!(restore.total_duration(), 25.0);
    assert!(restore.leaves().iter().any(|p| matches!(
        p,
        crate::flexlib::mdi::MDIEffectPlan::Move { x_to: 1.0, y_to: 2.0, .. }
    )));
    assert!(restore.leaves().iter().any(|p| matches!(
        p,
        crate::flexlib::mdi::MDIEffectPlan::Resize { width_to: Some(30.0), height_to: Some(40.0), .. }
    )));
    let maxed =
        IMDIEffectsDescriptor::get_window_maximize_effect(&effects, &w2, 800.0, 600.0, 20.0);
    assert!(maxed.leaves().iter().any(|p| matches!(
        p,
        crate::flexlib::mdi::MDIEffectPlan::Resize { width_to: Some(800.0), height_to: Some(580.0), .. }
    )));
    let minimized =
        IMDIEffectsDescriptor::get_window_minimize_effect(&effects, &w2, Some((3.0, 4.0)));
    assert!(minimized.leaves().iter().any(|p| matches!(
        p,
        crate::flexlib::mdi::MDIEffectPlan::Move { x_to: 3.0, y_to: 4.0, .. }
    )));
    // 最小化宽度对齐 Legacy：window.minWidth（默认 200）。
    assert!(minimized.leaves().iter().any(|p| matches!(
        p,
        crate::flexlib::mdi::MDIEffectPlan::Resize { width_to: Some(200.0), .. }
    )));
    let mut item = MDIGroupEffectItem::new(w2.clone());
    item.move_to = (1.0, 2.0);
    item.width_to = 30.0;
    let tile = IMDIEffectsDescriptor::get_tile_effect(&effects, vec![item.clone()]);
    assert_eq!(tile.len(), 1);
    let cascade = IMDIEffectsDescriptor::get_cascade_effect(&effects, vec![item]);
    assert_eq!(cascade.len(), 1);
}

#[test]
fn skins_adobe_flow_and_legacy_aliases() {
    let skin = EnhancedButtonSkin::new();
    assert_eq!(skin.fill_for_state(), skin.fill_color);
    let mut sel = EnhancedButtonSkin::new();
    sel.selected = true;
    assert_eq!(sel.fill_for_state(), sel.selected_fill_color);
    assert_eq!(skin.measured_size(), Size::new(100.0, 22.0));
    assert_eq!(
        SliderHighlightSkin::new().line_alphas(),
        [0.7, 1.0, 0.4]
    );
    assert_eq!(SliderHighlightSkin::new().measured_size(), Size::new(1.0, 2.0));
    assert_eq!(
        SliderThumbHighlightSkin::new().measured_size(),
        Size::new(15.0, 11.0)
    );
    assert!(SliderThumbHighlightSkin::new().grip_visible);
    assert!(!SliderThumbHighlightSkin::no_grip().grip_visible);
    let tab = TabPopUpButtonSkin::default();
    assert_eq!(tab.measured_size(), Size::new(16.0, 16.0));
    assert_eq!(
        AccordionHeaderLocation::ABOVE,
        "above"
    );
    assert_eq!(AccordionHeaderLocation::BELOW, "below");
    assert_eq!(AccordionHeaderLocation::LEFT, "left");
    assert_eq!(AccordionHeaderLocation::RIGHT, "right");

    let mut root = UiRoot::new(200.0, 120.0);
    let app = root.mount(
        Some(Box::new(crate::mx::Application::new(200.0, 120.0))),
        None,
    );
    let id = root.mount(Some(Box::new(skin)), Some(app));
    let sid = root.mount(Some(Box::new(SliderHighlightSkin::new())), Some(app));
    root.validate();
    assert_eq!(root.tree.node(id).actual, Size::new(100.0, 22.0));
    assert_eq!(root.tree.node(sid).background_color, Some(Color::from_rgb(0, 102, 204)));

    let mut adobe = AdobeFlowLayout::new();
    adobe.row_count = 2;
    adobe.flow.h_gap = Some(6.0);
    assert_eq!(adobe.last_width, 0.0);
    let mut ctx_probe = (adobe.row_count, adobe.flow.h_gap);
    ctx_probe.0 = 2;
    assert_eq!(ctx_probe.1, Some(6.0));

    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    for name in [
        "flexlib.skins.EnhancedButtonSkin",
        "flexlib.skins.SliderHighlightSkin",
        "flexlib.skins.SliderThumbHighlightSkin",
        "flexlib.skins.SliderThumbNoGripHighlightSkin",
        "flexlib.skins.TabPopUpButtonSkin",
    ] {
        assert!(reg.contains(name), "missing {name}");
        let c = create_flexlib(name).expect(name);
        assert_eq!(c.class_name(), name);
    }
    // 这些类型均实现 Component，可直接挂载。
    let _ = crate::flexlib::skins::SliderThumbHighlightSkin::no_grip();
}

#[test]
fn schedule_interface_traits_match_legacy_contracts() {
    use crate::flexlib::scheduling::scheduleClasses::interfaces::{
        schedule_internal, IBackgroundLayout, IHorizontalLinesLayout, IHorizontalLinesViewer,
        ILayout, ILayoutClient, ILayoutProvider, IVerticalLinesLayout, IVerticalLinesViewer,
    };
    use crate::flexlib::scheduling::{
        EntryLayout, HorizontalLinesLayout, HorizontalLinesViewer,
        LayoutBase, LayoutUpdateEvent, VerticalLinesLayout, VerticalLinesViewer,
    };
    assert_eq!(
        schedule_internal::NAMESPACE_URI,
        "http://www.adobe.com/ac/scheduling/internal"
    );

    let mut base = LayoutBase::default();
    let mut event_layout = LayoutBase::default();
    event_layout.start_date = 1000.0;
    event_layout.end_date = 4000.0;
    event_layout.viewport_width = 320.0;
    let ev = LayoutUpdateEvent::new(event_layout);
    ILayoutClient::update(&mut base, &ev);
    assert_eq!(ILayout::total_milliseconds(&base), 3000.0);
    assert_eq!(base.viewport_width(), 320.0);
    ILayoutProvider::update(&mut base);

    let mut entry = EntryLayout::new(20.0);
    entry.update(&ev);
    assert_eq!(entry.start_date(), 1000.0);
    assert_eq!(entry.end_date(), 4000.0);

    let mut bg = crate::flexlib::scheduling::scheduleClasses::layout::BackgroundLayout::default();
    bg.update(&ev);
    assert!(bg.background_items().is_empty());
    bg.set_background_items(vec![crate::flexlib::scheduling::scheduleClasses::layout::BackgroundLayoutItem::rect(
        0.0, 0.0, 40.0, 10.0, 0x112233, "",
    )]);
    assert_eq!(bg.background_items().len(), 1);

    let mut hl = HorizontalLinesLayout::new(24.0, 4);
    ILayoutClient::update(&mut hl, &ev);
    assert_eq!(IHorizontalLinesLayout::row_height(&hl), 24.0);
    let mut vl = VerticalLinesLayout::new(4, 30.0);
    ILayoutClient::update(&mut vl, &ev);
    assert_eq!(IVerticalLinesLayout::minimum_time_range_width(&vl), 0.0);
    assert!(vl.time_ranges().is_empty());

    let mut hv = HorizontalLinesViewer::new();
    hv.set_dotted_grid_lines(true);
    assert!(hv.dotted_grid_lines());
    assert_eq!(IHorizontalLinesViewer::horizontal_grid_line_color(&hv), 0xCCCCCC);
    IHorizontalLinesViewer::update(&mut hv, &ev);
    let mut vv = VerticalLinesViewer::new();
    vv.set_dotted_grid_lines(true);
    assert!(vv.dotted_grid_lines());
    assert_eq!(IVerticalLinesViewer::vertical_grid_line_color(&vv), 0xCCCCCC);
    IVerticalLinesViewer::update(&mut vv, &ev);
}
