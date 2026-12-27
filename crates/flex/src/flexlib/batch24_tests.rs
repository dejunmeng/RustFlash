//! 第24批（收尾）：手风琴 header 位置 / 焦点绘制 / 滑块锁定 / 容器与查看器杂项。

use super::*;
use crate::core::BoxDirection;
use crate::flexlib::containers::{
    Docker, FlowBox, FlowContainer, HAccordion, PopUpToolBar, VAccordion, WindowShade,
};
use crate::flexlib::controls::sliderClasses::{ExtendedSlider, SliderThumb};
use crate::flexlib::controls::{AccordionHeader, CanvasButtonAccordionHeader, VerticalMenuBar};
use crate::flexlib::scheduling::scheduleClasses::EntryViewer;
use crate::flexlib::scheduling::SimpleScheduleEntry;
use crate::flexlib::scheduling::Timeline;

#[test]
fn accordion_header_locations_and_focus() {
    let mut v = VAccordion::new();
    assert_eq!(v.header_location, "above");
    v.set_header_location("below");
    assert_eq!(v.header_location, "below");
    let mut h = HAccordion::new();
    assert_eq!(h.header_location, "left");
    h.set_header_location("right");
    assert_eq!(h.header_location, "right");

    let mut header = AccordionHeader::new("Panel");
    assert!(header.draw_focus(true));
    assert!(header.focused);
    let mut cb = CanvasButtonAccordionHeader::new("Panel");
    assert!(!cb.draw_focus(false));
    assert!(!cb.focused);
    let mut thumb = SliderThumb::horizontal();
    assert!(thumb.draw_focus(true));
    assert!(thumb.focused);
}

#[test]
fn extended_slider_lock_regions() {
    let mut s = ExtendedSlider::horizontal();
    assert!(!s.regions_locked());
    s.lock_regions_while_dragging = true;
    s.begin_drag();
    assert!(s.regions_locked());
    s.release();
    assert!(!s.regions_locked() && !s.dragging);
}

#[test]
fn window_shade_and_popup_toolbar() {
    let mut shade = WindowShade::new("Shade");
    shade.style_changed("headerStyle");
    assert_eq!(shade.last_style_change.as_deref(), Some("headerStyle"));
    shade.toggle();
    assert!(!shade.opened);

    let mut bar = PopUpToolBar::new().with_items(vec!["File".into(), "Edit".into()]);
    assert_eq!(bar.get_title_bar(), "File");
    bar.select(1);
    assert_eq!(bar.get_title_bar(), "Edit");
    bar.toggle_open();
    assert!(bar.open);
}

#[test]
fn timeline_accessors_and_entry() {
    let mut tl = Timeline::new().with_range(0.0, 24.0);
    tl.set_current_time(99.0);
    assert_eq!(tl.current_time, 24.0);
    tl.set_start_time(6.0);
    assert_eq!(tl.current_time, 24.0);
    tl.set_step(2.0);
    tl.advance_current();
    assert_eq!(tl.current_time, 6.0); // 超界回绕

    let mut e = SimpleScheduleEntry::new("Meeting", 1.0, 3.0);
    e.set_start(2.0);
    assert_eq!(e.end, 3.0);
    e.set_end(1.0);
    assert_eq!(e.end, 2.0);
    assert!(e.to_string().contains("Meeting"));
}

#[test]
fn flow_containers_and_docker_descriptors() {
    let mut box_ = FlowBox::new();
    box_.add_child("A");
    box_.set_children(vec!["A".into(), "B".into()]);
    assert_eq!(box_.children.len(), 2);
    let mut container = FlowContainer::new();
    container.set_direction(BoxDirection::Vertical);
    assert_eq!(container.direction, BoxDirection::Vertical);

    let mut docker = Docker::new();
    docker.create_components_from_descriptors(vec!["One".into(), "Two".into()]);
    assert_eq!(docker.items.len(), 2);
}

#[test]
fn vertical_menu_bar_and_entry_viewer_renderer() {
    let mut bar = VerticalMenuBar::new().with_items(vec!["File".into(), "Edit".into()]);
    assert_eq!(bar.get_menu_at(0), Some("File"));
    assert_eq!(bar.get_menu_at(5), None);
    assert!(bar.select(1));
    assert_eq!(bar.selected, Some(1));

    let mut viewer = EntryViewer::new();
    viewer.set_entry_renderer("SolidScheduleEntryRenderer");
    assert_eq!(viewer.entry_renderer.as_deref(), Some("SolidScheduleEntryRenderer"));
}