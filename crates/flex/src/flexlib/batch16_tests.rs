//! 第16批：area 数据模型 + ImageMap 形状/事件 + AdvancedForm 快照撤销/校验。

use super::*;
use crate::core::{ClassRegistry, Size, UiRoot};
use crate::flexlib::containers::advanced_form::{FieldKind, FieldValue, FormField};
use crate::flexlib::events::ImageMapEvent;
use crate::flexlib::controls::ShapeKind;
use crate::mx::Application;

fn wa_area() -> Area {
    // Legacy ImageMap_Sample.mxml 中的 WA 多边形。
    Area::new()
        .with_shape("POLY")
        .with_coords("85,11,133,11,134,42,114,42,100,47,96,45,91,48,83,40,76,40,75,29,70,23,71,18,82,20,87,18")
        .with_href("http://en.wikipedia.org/wiki/Washington")
        .with_alt("WA")
        .with_target("_blank")
}

// ---------- area 几何 ----------

#[test]
fn area_shape_kinds_and_coords_parsing() {
    assert_eq!(ShapeKind::parse("rect"), ShapeKind::Rect);
    assert_eq!(ShapeKind::parse("POLY"), ShapeKind::Poly);
    assert_eq!(ShapeKind::parse(" Circle "), ShapeKind::Circle);
    assert_eq!(ShapeKind::parse(""), ShapeKind::Unknown);
    assert_eq!(ShapeKind::parse("ellipse"), ShapeKind::Unknown);

    let a = wa_area();
    assert_eq!(a.shape_kind(), ShapeKind::Poly);
    assert_eq!(a.coords_values().len(), 28);
    assert_eq!(a.points().len(), 14);
    // 无效 token 被跳过
    let bad = Area::new().with_shape("rect").with_coords("0, foo, 10, 10");
    assert_eq!(bad.coords_values(), vec![0.0, 10.0, 10.0]);
    assert_eq!(bad.bounds(), None);
    // 奇数 poly 尾元忽略（7 个值 -> 3 个完整点）
    let odd = Area::new().with_shape("poly").with_coords("0,0,10,0,10,10,99");
    assert_eq!(odd.points().len(), 3);
    assert_eq!(odd.bounds(), Some((0.0, 0.0, 10.0, 10.0)));
}

#[test]
fn area_bounds_and_contains_rect_circle_poly() {
    // rect：坐标顺序颠倒时包围盒取 min/max
    let r = Area::new().with_shape("rect").with_coords("90,50,10,10");
    assert_eq!(r.bounds(), Some((10.0, 10.0, 80.0, 40.0)));
    assert!(r.contains_point(10.0, 10.0) && r.contains_point(90.0, 50.0));
    assert!(!r.contains_point(9.0, 10.0));

    // circle：含边界
    let c = Area::new().with_shape("circle").with_coords("50,50,20");
    assert_eq!(c.bounds(), Some((30.0, 30.0, 40.0, 40.0)));
    assert!(c.contains_point(50.0, 70.0));
    assert!(!c.contains_point(50.0, 71.0));

    // poly：凸四边形内/外
    let p = Area::new().with_shape("poly").with_coords("0,0,10,0,10,10,0,10");
    assert!(p.contains_point(5.0, 5.0));
    assert!(!p.contains_point(15.0, 5.0));
    assert!(!p.contains_point(5.0, -1.0));

    // WA 多边形：内部点命中，远离点不命中
    let wa = wa_area();
    assert!(wa.contains_point(100.0, 25.0));
    assert!(!wa.contains_point(0.0, 0.0));
    assert!(!wa.contains_point(200.0, 200.0));
    // 未知形状永不命中、无包围盒
    let u = Area::new().with_shape("").with_coords("0,0,1,1");
    assert!(!u.contains_point(0.5, 0.5));
    assert_eq!(u.bounds(), None);
}

// ---------- ImageMap ----------

#[test]
fn imagemap_styles_defaults_match_init_styles() {
    let m = ImageMap::new();
    assert!(!m.show_tooltips);
    assert_eq!(m.tool_tip_field, "alt");
    assert_eq!(m.outline_thickness, 1.0);
    assert_eq!(m.outline_color, 0xFF0000);
    // initStyles 实设 1（文档注释写 0，以实设为准）
    assert_eq!(m.outline_alpha, 1.0);
    assert_eq!(m.fill_color, 0xFF0000);
    assert_eq!(m.fill_alpha, 0.0);
}

#[test]
fn imagemap_set_map_layout_and_hit_area() {
    let mut m = ImageMap::new();
    m.src_width = 100.0;
    m.src_height = 50.0;
    m.set_map(vec![
        Area::new().with_shape("rect").with_coords("10,10,30,20").with_alt("A").with_href("http://a"),
        Area::new().with_shape("circle").with_coords("70,25,10").with_alt("B").with_href("http://b").with_target("_self"),
    ]);
    assert_eq!(m.map().len(), 2);
    // hotspots 镜像按包围盒派生
    assert_eq!(m.hotspots.len(), 2);
    assert_eq!((m.hotspots[1].x, m.hotspots[1].y, m.hotspots[1].w, m.hotspots[1].h), (60.0, 15.0, 20.0, 20.0));

    // 源坐标命中：矩形内、圆内、空处
    assert_eq!(m.hit_area(20.0, 15.0), Some(0));
    assert_eq!(m.hit_area(70.0, 35.0), Some(1));
    assert_eq!(m.hit_area(50.0, 25.0), None);
    // 实际坐标 2x 缩放：(40,30) -> 源 (20,15)
    assert_eq!(m.hit_area_at(40.0, 30.0, 200.0, 100.0), Some(0));
    // 提示默认关闭；开启后取 alt / href
    let area_a = m.map()[0].clone();
    assert_eq!(m.tooltip_for(&area_a), None);
    let mut m2 = m;
    m2.show_tooltips = true;
    assert_eq!(m2.tooltip_for(&area_a), Some("A".to_string()));
    m2.tool_tip_field = "href".to_string();
    assert_eq!(m2.tooltip_for(&area_a), Some("http://a".to_string()));
}

#[test]
fn imagemap_shape_events_carry_href_item_and_target() {
    let mut m = ImageMap::new();
    m.add_area(wa_area());
    m.add_hotspot(Hotspot::new(10.0, 10.0, 20.0, 10.0, "R"));

    let ev = m.shape_event(0, ImageMapEvent::SHAPE_CLICK).unwrap();
    assert_eq!(ev.kind, "shapeClick");
    assert_eq!(ev.href, "http://en.wikipedia.org/wiki/Washington");
    assert_eq!(ev.link_target, "_blank");
    assert_eq!(ev.item.as_ref().unwrap().alt, "WA");
    assert_eq!(ev.hotspot_index, 0);
    assert_eq!(m.selected, Some(0));
    assert_eq!(m.last_event.as_ref().unwrap().kind, "shapeClick");
    assert_eq!(m.events.len(), 1);

    // add_hotspot 派生的 rect area：target 缺省为空串（Legacy doDispatchEvent）
    let ev2 = m.shape_event(1, ImageMapEvent::SHAPE_OVER).unwrap();
    assert_eq!(ev2.kind, "shapeOver");
    assert_eq!(ev2.href, "");
    assert_eq!(ev2.link_target, "");
    assert_eq!(ev2.item.as_ref().unwrap().shape, "rect");
    // 非点击事件不改变选中
    assert_eq!(m.selected, Some(0));
    // 未知索引无事件
    assert!(m.shape_event(99, ImageMapEvent::SHAPE_CLICK).is_none());
    assert_eq!(m.events.len(), 2);
}

#[test]
fn imagemap_lays_out_area_children_and_scales() {
    let mut root = UiRoot::new(200.0, 100.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 100.0))), None);
    let mut m = ImageMap::new();
    m.src_width = 100.0;
    m.src_height = 50.0;
    m.add_area(Area::new().with_shape("circle").with_coords("50,25,10").with_alt("C"));
    let id = root.mount(Some(Box::new(m)), Some(app));
    root.tree.node_mut(id).explicit = Size::new(200.0, 100.0); // 2x
    root.validate();
    let kids = root.tree.node(id).children.clone();
    assert_eq!(kids.len(), 1);
    // 圆包围盒 (40,15,20,20) 缩放 2x -> (80,30,40,40)
    assert_eq!(root.tree.node(kids[0]).pos, (80.0, 30.0));
    assert_eq!(root.tree.node(kids[0]).actual, Size::new(40.0, 40.0));
    assert_eq!(root.tree.node(kids[0]).text, "C");
    // 命中测试落在子节点上
    assert_eq!(root.pointer_up(100.0, 50.0), Some(kids[0]));
}

// ---------- AdvancedForm 数据层 ----------

fn sample_form() -> AdvancedForm {
    let mut f = AdvancedForm::new();
    f.add_field(FormField::text("first", "Ada"));
    f.add_field(FormField::check_box("agree", false));
    f.add_field(FormField::combo_box("color", 1));
    f.add_field(FormField::numeric_stepper("qty", 2.0));
    f.reset_form(); // 取初始快照
    f
}

#[test]
fn advanced_form_defaults_and_reset_snapshot() {
    let mut f = AdvancedForm::new();
    assert_eq!(f.undo_history_size, 5);
    assert_eq!(f.model_type, "shared");
    assert!(f.is_valid);
    assert_eq!(f.undo_current_index(), -1);
    f.set_model_type("memory");
    assert_eq!(f.model_type, "memory");
    f.set_undo_history_size(3);
    assert_eq!(f.undo_history_size, 3);

    let f = sample_form();
    assert!(f.snapshot_keys().contains(&"reset".to_string()));
    assert!(!f.can_undo());
    assert!(!f.can_redo());
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Ada".into())));
}

#[test]
fn advanced_form_undo_redo_roundtrip() {
    let mut f = sample_form();
    // 改文本并失焦（与快照不同 -> 快照）
    f.set_field_value("first", FieldValue::Text("Bob".into()));
    f.notify_focus_out("first");
    assert_eq!(f.undo_current_index(), 0);
    assert!(f.can_undo());
    // 再改一个字段（change 即快照）
    f.set_field_value("agree", FieldValue::Selected(true));
    f.notify_change("agree");
    assert_eq!(f.undo_current_index(), 1);

    assert!(f.do_undo());
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Bob".into())));
    assert_eq!(f.field_value("agree"), Some(&FieldValue::Selected(false)));
    assert!(f.do_undo());
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Ada".into())));
    assert!(!f.can_undo());

    assert!(f.do_redo());
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Bob".into())));
    assert!(f.do_redo());
    assert_eq!(f.field_value("agree"), Some(&FieldValue::Selected(true)));
    assert!(!f.can_redo());
}

#[test]
fn advanced_form_undo_history_window_and_redo_truncation() {
    let mut f = AdvancedForm::new();
    f.undo_history_size = 2;
    f.add_field(FormField::text("v", "0"));
    f.reset_form();
    for i in 1..=5 {
        f.set_field_value("v", FieldValue::Text(i.to_string()));
        f.notify_focus_out("v");
    }
    assert_eq!(f.undo_current_index(), 4);
    // 只能撤销 2 步（窗口内）
    assert!(f.do_undo());
    assert!(f.do_undo());
    assert!(!f.can_undo());
    assert_eq!(f.field_value("v"), Some(&FieldValue::Text("3".into())));
    // 撤销后编辑：重做尾巴被截断
    f.set_field_value("v", FieldValue::Text("X".into()));
    f.notify_focus_out("v");
    assert!(!f.can_redo());
    assert_eq!(f.field_value("v"), Some(&FieldValue::Text("X".into())));
}

#[test]
fn advanced_form_radio_and_focus_out_snapshot_rules() {
    let mut f = AdvancedForm::new();
    f.add_field(FormField::radio_button("r1", true));
    f.add_field(FormField::radio_button("r2", false));
    f.add_field(FormField::text("t", "same"));
    f.reset_form();
    // RadioButton 选中时 change 不快照；取消选中时快照
    f.set_field_value("r1", FieldValue::Selected(true));
    f.notify_change("r1");
    assert_eq!(f.undo_current_index(), -1);
    f.set_field_value("r1", FieldValue::Selected(false));
    f.notify_change("r1");
    assert_eq!(f.undo_current_index(), 0);
    // 失焦值未变 -> 不快照；值变了 -> 快照
    f.notify_focus_out("t");
    assert_eq!(f.undo_current_index(), 0);
    f.set_field_value("t", FieldValue::Text("changed".into()));
    f.notify_focus_out("t");
    assert_eq!(f.undo_current_index(), 1);
}

#[test]
fn advanced_form_keyboard_and_reset_form() {
    let mut f = sample_form();
    f.set_field_value("first", FieldValue::Text("Zed".into()));
    f.notify_focus_out("first");
    // Ctrl+Z 撤销；Stepper 目标下 Ctrl+Z 不处理
    assert!(f.handle_key_down(true, 90, false));
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Ada".into())));
    assert!(!f.handle_key_down(true, 90, true));
    // Ctrl+Y 重做；非 Ctrl 不处理
    assert!(f.handle_key_down(true, 89, false));
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Zed".into())));
    assert!(!f.handle_key_down(false, 90, false));

    // resetForm：恢复初始值并清空历史
    f.reset_form();
    assert_eq!(f.field_value("first"), Some(&FieldValue::Text("Ada".into())));
    assert_eq!(f.undo_counter(), 0);
    assert_eq!(f.undo_current_index(), -1);
    assert!(!f.can_undo());
}

#[test]
fn advanced_form_validators_gate_is_valid() {
    let mut f = sample_form();
    assert!(f.is_valid);
    f.register_validator("name_validator");
    // 登记后 isValid 先为 false（Legacy creationComplete 行为）
    assert!(!f.is_valid);
    f.register_validator("qty_validator");
    f.set_validator_valid("name_validator", true);
    assert!(!f.is_valid);
    f.set_validator_valid("qty_validator", true);
    assert!(f.is_valid);
    f.set_validator_valid("qty_validator", false);
    assert!(!f.is_valid);
    // reset_values 期间校验器被禁用，恢复后重新启用但 isValid 保持 false
    f.set_validator_valid("qty_validator", true);
    f.set_field_value("first", FieldValue::Text("Bob".into()));
    f.notify_focus_out("first");
    assert!(f.do_undo());
    assert!(!f.is_valid);
    assert_eq!(f.validator_enabled("name_validator"), Some(true));
}

#[test]
fn advanced_form_field_kind_dispatch_is_explicit() {
    let f = FormField::combo_box("c", 2);
    assert_eq!(f.kind, FieldKind::ComboBox);
    assert_eq!(f.value, FieldValue::SelectedIndex(2));
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    assert!(reg.contains("flexlib.containers.AdvancedForm"));
}