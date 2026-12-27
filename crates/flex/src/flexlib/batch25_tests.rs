//! 第25批（收尾核查）：事件类型常量、TreeGridListData、RowLocator、snap、
//! newParser、GraphicUtils *To、TimelineViewer itemRenderer 等剩余 API。

use super::*;
use crate::flexlib::charts::HorizontalAxisDataSelector;
use crate::flexlib::controls::iconLoaderClasses::{
    IconParserFactory, IIconParser, IcoParser,
};
use crate::flexlib::controls::treeGridClasses::TreeGridListData;
use crate::flexlib::scheduling::scheduleClasses::{
    AbstractEntryLayout, DatePositionConverter, GraphicUtils, RowLocatorItem,
};
use crate::flexlib::scheduling::timeline_classes::TimelineViewer;
use crate::flexlib::{SuperTabEvent, TabReorderEvent, WindowShadeEvent};

#[test]
fn events_type_constants_and_clones() {
    assert_eq!(SuperTabEvent::TAB_CLOSE, "tabClose");
    assert_eq!(SuperTabEvent::TAB_UPDATED, "tabUpdated");
    let e = SuperTabEvent::new(2, "Doc").with_type(SuperTabEvent::TAB_CLOSE);
    assert_eq!(e.tab_index, 2);
    assert_eq!(e.clone_event(), e);
    assert_eq!(TabReorderEvent::new(0, 2).clone_event().to, 2);
    let w = WindowShadeEvent::new(true).with_type(WindowShadeEvent::OPEN_BEGIN);
    assert_eq!(w.event_type, "openBegin");
    assert_eq!(WindowShadeEvent::CLOSE_END, "closeEnd");
    assert_eq!(w.clone_event(), w);
}

#[test]
fn treegrid_list_data_full_fields() {
    let d = TreeGridListData::new(1, 2).with_text("Root").with_depth(1);
    assert_eq!(d.text, "Root");
    assert_eq!(d.depth, 1);
    assert_eq!(d, TreeGridListData::new(1, 2).with_text("Root").with_depth(1));
    assert!(!d.has_children);
}

#[test]
fn row_locator_store_on_entry_layout() {
    let mut layout = AbstractEntryLayout::new(20.0);
    let mut item = RowLocatorItem::new(0, "A").with_row_item(3);
    item.layout_item = None;
    layout.set_row_locator_item(0, item.clone());
    assert_eq!(layout.get_row_locator_item(0), Some(item));
    assert_eq!(layout.delete_row_locator_item(0).map(|i| i.row_item), Some(3));
    assert_eq!(layout.get_row_locator_item(0), None);
}

#[test]
fn selector_snap_and_parser_factory() {
    let mut sel = HorizontalAxisDataSelector::new().with_values(vec![10.0, 20.0, 30.0]);
    assert!(sel.snap);
    assert_eq!(sel.snap_to(49.0), Some(2)); // 49/24 ≈ 2.04 → 2
    assert_eq!(sel.snap_to(0.0), Some(0));

    let ico = [0u8, 0, 1, 0, 0, 0];
    assert!(IconParserFactory::new_parser(&ico).is_some());
    assert!(IconParserFactory::new_parser(b"icns").is_some());
    assert!(IconParserFactory::new_parser(b"xxxx").is_none());
    let mut p = IcoParser::new();
    p.set_data(ico.to_vec());
    assert!(!IIconParser::valid_icon(&p));
}

#[test]
fn graphic_utils_to_variants_and_converter_string() {
    assert_eq!(
        GraphicUtils::draw_dotted_horizontal_line_to(5.0, 0.0, 9.0),
        GraphicUtils::draw_dotted_horizontal_line(5.0, 0.0, 9.0)
    );
    assert_eq!(
        GraphicUtils::draw_dotted_vertical_line_to(3.0, 0.0, 9.0),
        GraphicUtils::draw_dotted_vertical_line(3.0, 0.0, 9.0)
    );
    let c = DatePositionConverter::new(100.0, 50.0, 1000.0);
    assert_eq!(c.position_to_date(25.0), 600.0);
    assert!(c.to_string().contains("totalMilliseconds:1000"));
}

#[test]
fn timeline_viewer_item_renderer() {
    let mut v = TimelineViewer::new();
    v.set_item_renderer("SimpleTimelineEntryRenderer");
    assert_eq!(v.item_renderer.as_deref(), Some("SimpleTimelineEntryRenderer"));
}