//! 第22批：Fire 粒子 / Highlighter 导航 / Finder / StringBoundaries / AccordionBase / SliderBase。

use super::*;
use crate::flexlib::baseClasses::{AccordionBase, SliderBase};
use crate::flexlib::controls::textClasses::{Finder, StringBoundaries};
use crate::flexlib::controls::{Fire, Highlighter};

#[test]
fn fire_burning_and_particles() {
    let mut fire = Fire::new();
    assert_eq!(fire.w_factor, 6.0);
    assert_eq!(fire.h_factor, 5.0);
    assert_eq!(fire.displacement_scale_x, 50.0);
    assert!(!fire.burning);
    fire.start_burning();
    assert!(fire.burning && fire.initialized);
    // Legacy 默认值：angle 90、SCREEN 混合、单色、detail(八度)=2
    assert_eq!(fire.angle, 90.0);
    assert_eq!(fire.fire_blend_mode, "screen");
    assert_eq!(fire.colors, vec![0xFF6600]);
    assert_eq!(fire.detail, 2);
    assert_eq!(fire.offsets.len(), 2);
    fire.tick(); // ySpeed=1：各八度偏移点向下推进 1
    assert_eq!(fire.offsets[0], (0.0, 1.0));
    assert_eq!(fire.offsets[1], (0.0, 1.0));
    fire.x_speed = 2.0;
    fire.tick();
    assert_eq!(fire.offsets[0], (2.0, 2.0));
    fire.stop_burning();
    fire.tick(); // 停火后保留最后一帧，偏移不再推进
    assert_eq!(fire.offsets[0], (2.0, 2.0));
    // detail 变化时偏移数组长度随之调整
    fire.set_detail(4);
    assert_eq!(fire.offsets.len(), 4);
    fire.set_color(0x00FF00);
    assert_eq!(fire.colors, vec![0x00FF00]);
    fire.heat_up();
    assert_eq!(fire.heat, 0.1);
}

#[test]
fn highlighter_next_previous_and_reset() {
    let mut h = Highlighter::new_for("cat dog cat bird cat", 0xFF00FF00, 1.0, 2.0);
    h.highlight_word_instances("cat", true);
    assert_eq!(h.match_count(), 3);
    assert_eq!(h.current_match().map(|r| r.clone()), Some(0..3));
    assert_eq!(h.highlight_next("cat", true), Some(8..11));
    assert_eq!(h.highlight_next("cat", true), Some(17..20));
    assert_eq!(h.highlight_next("cat", true), Some(0..3)); // 环绕
    assert_eq!(h.highlight_previous("cat", true), Some(17..20));
    assert_eq!(h.highlight_next("CAT", false), Some(8..11)); // 忽略大小写
    assert_eq!(h.highlight_visible_boundaries(4, 12).len(), 1);
    h.reset();
    assert_eq!(h.match_count(), 0);
    assert_eq!(h.highlight_next("zzz", true), None);
    h.clear_all_highlights();
}

#[test]
fn finder_carat_navigation() {
    let mut f = Finder::new("one two one two one");
    assert_eq!(f.indexes_of("one", true), vec![0, 8, 16]);
    assert_eq!(f.find_next("one", true), Some(0));
    assert_eq!(f.carat, 3);
    assert_eq!(f.find_next("one", true), Some(8));
    assert_eq!(f.find_previous("one", true), Some(8));
    assert_eq!(f.find_previous("one", true), Some(0));
    f.set_carat(999);
    assert_eq!(f.carat, f.text.len());
}

#[test]
fn string_boundaries_words_and_rects() {
    assert_eq!(StringBoundaries::word_at("hello world", 2), 0..5);
    assert_eq!(StringBoundaries::word_at("hello world", 7), 6..11);
    assert!(StringBoundaries::is_multiline("a\nb"));
    assert_eq!(StringBoundaries::char_rectangles("abc", 1, 3).len(), 2);
    assert!(StringBoundaries::is_visible(2, 5, 0, 4));
    assert!(!StringBoundaries::is_visible(5, 6, 0, 4));
    assert_eq!(StringBoundaries::X_CORRECTION, 0.0);
}

#[test]
fn accordion_state_and_reorder() {
    let mut acc = AccordionBase::new(false);
    acc.create_components_from_descriptors(vec![
        ("One".into(), 100.0, 50.0),
        ("Two".into(), 120.0, 60.0),
        ("Three".into(), 80.0, 40.0),
    ]);
    assert_eq!(acc.num_panels(), 3);
    assert_eq!(acc.get_header_at(1).as_deref(), Some("Two"));
    assert!(acc.select(2));
    let state = acc.save_state();
    assert_eq!(state, "selectedIndex=2");
    assert!(acc.select(0));
    assert!(acc.load_state(&state));
    assert_eq!(acc.selected_index(), 2);
    assert!(!acc.load_state("selectedIndex=99"));
    assert!(acc.set_child_index(2, 0));
    assert_eq!(acc.get_header_at(0).as_deref(), Some("Three"));
    assert_eq!(acc.selected_index(), 0);
    acc.draw_focus(true);
    assert!(acc.focused);
    acc.style_changed("headerStyle");
    assert_eq!(acc.last_style_change.as_deref(), Some("headerStyle"));
}

#[test]
fn slider_multi_thumb_values() {
    let mut s = SliderBase::new(0.0, 100.0, 10.0);
    assert_eq!(s.thumb_count(), 1);
    s.set_thumb_count(3);
    assert_eq!(s.thumb_count(), 3);
    assert!(s.set_thumb_value_at(1, 50.0));
    assert_eq!(s.get_thumb_at(1), Some(50.0));
    assert!(!s.set_thumb_value_at(1, 50.0));
    assert!(!s.set_thumb_value_at(9, 10.0));
    assert!(s.set_thumb_value_at(0, 999.0)); // 夹紧到 maximum
    assert_eq!(s.value, 100.0);
    s.set_values(vec![20.0, 40.0]);
    assert_eq!(s.thumb_count(), 2);
    assert_eq!(s.value, 20.0);
    assert!(s.set_value(30.0));
    assert_eq!(s.get_thumb_at(0), Some(30.0));
}