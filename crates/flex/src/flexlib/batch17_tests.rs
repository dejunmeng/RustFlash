//! 第17批：调度渲染器族（renderers）+ VerticalMenuItemRenderer + DateUtil::format_l_nnaa。

use super::*;
use crate::core::{ClassRegistry, Color, Size, UiRoot};
use crate::flexlib::controls::menuClasses::VerticalMenuItemRenderer;
use crate::flexlib::scheduling::scheduleClasses::layout::BackgroundLayoutItem;
use crate::flexlib::scheduling::scheduleClasses::renderers::{
    AbstractGradientScheduleEntryRenderer, AbstractSolidScheduleEntryRenderer,
    BackgroundLayoutItemRenderer, ColoredGradientScheduleEntryRenderer,
    ColoredSolidScheduleEntryRenderer, GradientScheduleEntryRenderer,
    ScheduleEntrySnapshot, SolidScheduleEntryRenderer, adjust_brightness2,
};
use crate::flexlib::scheduling::{SimpleScheduleEntry, SimpleTimeDescriptor, DateUtil};
use crate::mx::Application;

const HOUR: f64 = 3_600_000.0;

// ---------- DateUtil::format_l_nnaa ----------

#[test]
fn format_l_nnaa_twelve_hour_clock() {
    assert_eq!(DateUtil::format_l_nnaa(0.0), "12:00AM");
    assert_eq!(DateUtil::format_l_nnaa(9.0 * HOUR), "9:00AM");
    assert_eq!(DateUtil::format_l_nnaa(9.5 * HOUR), "9:30AM");
    assert_eq!(DateUtil::format_l_nnaa(12.0 * HOUR), "12:00PM");
    assert_eq!(DateUtil::format_l_nnaa(13.0 * HOUR + 10.0 * 60_000.0), "1:10PM");
    assert_eq!(DateUtil::format_l_nnaa(23.0 * HOUR + 59.0 * 60_000.0), "11:59PM");
    // 超一天回绕；负值按 0。
    assert_eq!(DateUtil::format_l_nnaa(24.0 * HOUR), "12:00AM");
    assert_eq!(DateUtil::format_l_nnaa(-1.0), "12:00AM");
}

#[test]
fn adjust_brightness2_channelwise() {
    assert_eq!(adjust_brightness2(0xFF0000, 25.0), 0xFF4040);
    assert_eq!(adjust_brightness2(0x000000, 25.0), 0x404040);
    assert_eq!(adjust_brightness2(0xFFFFFF, -50.0), 0x808080);
    assert_eq!(adjust_brightness2(0x808080, -50.0), 0x404040);
    assert_eq!(adjust_brightness2(0x123456, 0.0), 0x123456);
    assert_eq!(adjust_brightness2(0x123456, 100.0), 0xFFFFFF);
    assert_eq!(adjust_brightness2(0x123456, -100.0), 0x000000);
}

// ---------- Solid 渲染器 ----------

#[test]
fn solid_renderer_defaults_and_data() {
    let mut r = SolidScheduleEntryRenderer::new();
    assert_eq!(r.background_color, 0xCCCCCC);
    assert_eq!(r.padding, 5.0);
    assert_eq!(r.font_size, 11.0);
    assert_eq!(r.color, 0x000000);
    assert_eq!(r.time_font_size, 9.0);
    assert!(r.time_font_weight_bold);
    assert_eq!(r.time_style_name, "defaultTimeStyle");
    assert_eq!(r.format_string(), "L:NNAA");
    assert!(!r.selected());
    assert_eq!(r.alpha(), 0.6);

    r.set_data_simple(&SimpleScheduleEntry::new("Standup", 9.5 * HOUR as f32, 10.0 * HOUR as f32));
    assert_eq!(r.content_label_text(), "9:30AM - 10:00AM");
    assert_eq!(r.content_text_text(), "Standup");
    assert_eq!(r.tool_tip(), "9:30AM - 10:00AM\nStandup");
    assert_eq!(
        r.entry(),
        Some(&ScheduleEntrySnapshot::new("Standup", 9.5 * HOUR, 10.0 * HOUR))
    );
    // 未选中：setTextContent 末尾 updateSelected
    assert!(!r.drop_shadow_enabled());
    assert_eq!(r.border_color(), 0xCCCCCC);
    assert_eq!(r.border_thickness(), 1.0);
    assert_eq!(r.alpha(), 0.6);

    r.set_selected(true);
    assert!(r.drop_shadow_enabled());
    assert_eq!(r.border_color(), 0xFFFFFF);
    assert_eq!(r.border_thickness(), 2.0);
    assert_eq!(r.alpha(), 1.0);
    r.set_selected(false);
    assert_eq!(r.alpha(), 0.6);
    assert_eq!(r.border_color(), 0xCCCCCC);
}

#[test]
fn solid_renderer_empty_label_falls_back_to_default() {
    let mut r = AbstractSolidScheduleEntryRenderer::new();
    r.set_default_label("Untitled");
    r.set_data_simple(&SimpleScheduleEntry::new("", HOUR as f32, 2.0 * HOUR as f32));
    assert_eq!(r.content_text_text(), "Untitled");
    assert_eq!(r.content_label_text(), "1:00AM - 2:00AM");
    assert_eq!(r.tool_tip(), "1:00AM - 2:00AM\nUntitled");
}

// ---------- Gradient 渲染器 ----------

#[test]
fn gradient_renderer_defaults_and_selection_brightness() {
    let mut r = GradientScheduleEntryRenderer::new();
    assert_eq!(r.fill_colors, [0x7AA4BC, 0x53839F]);
    assert_eq!(r.background_color, 0x996633);
    assert_eq!(r.border_color, 0x339966);
    assert_eq!(r.corner_radius, 6.0);
    assert_eq!(r.highlight_alphas, [0.08, 0.0]);
    assert_eq!(r.fill_alphas, [1.0, 1.0]);
    assert_eq!(r.shadow_distance, 2.0);
    assert_eq!(r.orig_fill_colors(), None);

    r.set_selected(true);
    // 原始填充色被捕获，当前填充色 +25% 亮化
    assert_eq!(r.orig_fill_colors(), Some([0x7AA4BC, 0x53839F]));
    assert_eq!(r.fill_colors, [0x9BBBCD, 0x7EA2B7]);
    assert!(r.drop_shadow_enabled());
    r.set_selected(false);
    // 取消选中以 +0 恢复原始填充色
    assert_eq!(r.fill_colors, [0x7AA4BC, 0x53839F]);
    assert!(!r.drop_shadow_enabled());

    r.set_data_simple(&SimpleScheduleEntry::new("Focus", 14.0 * HOUR as f32, 15.5 * HOUR as f32));
    assert_eq!(r.content_label_text(), "2:00PM - 3:30PM");
    assert_eq!(r.content_text_text(), "Focus");
}

#[test]
fn gradient_renderer_external_fill_colors_become_original() {
    let mut r = AbstractGradientScheduleEntryRenderer::new();
    r.set_fill_colors([0x111111, 0x222222]);
    assert_eq!(r.orig_fill_colors(), Some([0x111111, 0x222222]));
    r.set_selected(true);
    assert_eq!(r.fill_colors, [0x4D4D4D, 0x595959]);
    // 内部着色不覆盖原始色
    assert_eq!(r.orig_fill_colors(), Some([0x111111, 0x222222]));
}

// ---------- Colored 变体 ----------

#[test]
fn colored_solid_renderer_uses_entry_background() {
    let entry = ColoredScheduleEntry::new("Review", 10.0 * HOUR as f32, 11.0 * HOUR as f32, Color::from_rgb(200, 0, 0));
    assert_eq!(entry.background_color(), 0xC80000);
    assert_eq!(ColoredScheduleEntry::default().background_color(), 0x2266AA);

    let mut r = ColoredSolidScheduleEntryRenderer::new();
    r.set_data_colored(&entry);
    assert_eq!(r.background_color, 0xC80000);
    assert_eq!(r.entry().unwrap().background_color, Some(0xC80000));
    assert_eq!(r.content_label_text(), "10:00AM - 11:00AM");
    assert_eq!(r.content_text_text(), "Review");
}

#[test]
fn colored_gradient_renderer_fill_from_background() {
    let entry = ColoredScheduleEntry::new("Demo", HOUR as f32, 2.0 * HOUR as f32, Color::from_rgb(255, 0, 0));
    let mut r = ColoredGradientScheduleEntryRenderer::new();
    r.set_data_colored(&entry);
    // fillColors = [亮化(bg, 25), bg]，且成为后续选中的原始色
    assert_eq!(r.fill_colors, [0xFF4040, 0xFF0000]);
    assert_eq!(r.orig_fill_colors(), Some([0xFF4040, 0xFF0000]));
    assert_eq!(r.content_text_text(), "Demo");
    r.set_selected(true);
    assert_eq!(r.fill_colors, [0xFF7070, 0xFF4040]);
}

#[test]
fn background_layout_item_renderer_maps_item() {
    let item = BackgroundLayoutItem::rect(10.0, 20.0, 30.0, 40.0, 0x112233, "tip");
    let r = BackgroundLayoutItemRenderer::from_layout_item(&item);
    assert_eq!((r.x, r.y, r.width, r.height), (10.0, 20.0, 30.0, 40.0));
    assert_eq!(r.background_color, 0x112233);
    assert_eq!(r.tooltip, "tip");
    assert_eq!(r.measured_size(), Size::new(30.0, 40.0));
    assert_eq!(BackgroundLayoutItemRenderer::new().measured_size(), Size::new(0.0, 0.0));
}

#[test]
fn renderer_class_name_constants_match_legacy() {
    assert_eq!(SOLID_SCHEDULE_ENTRY_RENDERER, "flexlib.scheduling.scheduleClasses.renderers.SolidScheduleEntryRenderer");
    assert_eq!(COLORED_GRADIENT_SCHEDULE_ENTRY_RENDERER, "flexlib.scheduling.scheduleClasses.renderers.ColoredGradientScheduleEntryRenderer");
    assert_eq!(BACKGROUND_LAYOUT_ITEM_RENDERER, "flexlib.scheduling.scheduleClasses.renderers.BackgroundLayoutItemRenderer");
}

// ---------- SimpleTimelineEntryRenderer::set_data ----------

#[test]
fn timeline_entry_renderer_set_data_formats_by_description() {
    let mut r = crate::flexlib::scheduling::SimpleTimelineEntryRenderer::default();
    r.set_data(&SimpleTimeDescriptor::new(9.5 * HOUR, "L:NNAA"));
    assert_eq!(r.label, "9:30AM");
    assert_eq!(r.data.as_ref().unwrap().description, "L:NNAA");
    // 非 L:NNAA 格式回落到步长标签
    r.set_data(&SimpleTimeDescriptor::new(9.5 * HOUR, "DD/MM/YY"));
    assert_eq!(r.label, "570m");
}

// ---------- VerticalMenuItemRenderer ----------

#[test]
fn vertical_menu_item_renderer_flips_branch_icon() {
    let mut r = VerticalMenuItemRenderer::new("File").with_branch_icon(12.0, 12.0);
    let icon = r.branch_icon.as_ref().unwrap();
    assert_eq!(icon.scale_x, -1.0);
    assert_eq!(icon.x, 17.0); // leftMargin(5) + width(12)
    assert_eq!(icon.y, 0.0);
    assert_eq!(r.left_margin, 5.0);
    assert_eq!(r.measured_size().h, 22.0);
    assert!(r.measured_size().w >= icon.x + icon.width);

    // 边距变更后 updateDisplayList 重新定位
    r.left_margin = 10.0;
    r.update_display_list();
    assert_eq!(r.branch_icon.as_ref().unwrap().x, 22.0);
    assert_eq!(r.branch_icon.as_ref().unwrap().scale_x, -1.0);

    // 无分支图标时 updateDisplayList 是空操作
    let mut plain = VerticalMenuItemRenderer::new("Edit");
    plain.update_display_list();
    assert_eq!(plain.branch_icon, None);
}

#[test]
fn vertical_menu_item_renderer_mounts_and_clicks() {
    let mut root = UiRoot::new(200.0, 100.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 100.0))), None);
    let id = root.mount(Some(Box::new(VerticalMenuItemRenderer::new("File").with_branch_icon(12.0, 12.0))), Some(app));
    root.tree.node_mut(id).explicit = Size::new(120.0, 22.0);
    root.validate();
    assert_eq!(root.tree.node(id).text, "File");
    assert_eq!(root.pointer_up(10.0, 10.0), Some(id));
    let comp = root
        .component(id)
        .and_then(|c| c.as_any())
        .and_then(|a| a.downcast_ref::<VerticalMenuItemRenderer>())
        .unwrap();
    assert_eq!(comp.clicks, 1);
    assert!(comp.selected);
    assert_eq!(comp.branch_icon.as_ref().unwrap().scale_x, -1.0);
}

#[test]
fn vertical_menu_item_renderer_registered() {
    let mut reg = ClassRegistry::new();
    register_flexlib(&mut reg);
    assert!(reg.contains(VERTICAL_MENU_ITEM_RENDERER));
    let c = create_flexlib(VERTICAL_MENU_ITEM_RENDERER).expect(VERTICAL_MENU_ITEM_RENDERER);
    assert_eq!(c.class_name(), VERTICAL_MENU_ITEM_RENDERER);
    assert!(reg.create(VERTICAL_MENU_ITEM_RENDERER).is_some());
    // VerticalMenuBar 子节点类名已对齐 menuClasses 包路径
    let mut root = UiRoot::new(200.0, 100.0);
    let app = root.mount(Some(Box::new(Application::new(200.0, 100.0))), None);
    let mb = root.mount(
        Some(Box::new(VerticalMenuBar::new().with_items(vec!["File".into()]))),
        Some(app),
    );
    root.validate();
    let kids = root.tree.node(mb).children.clone();
    assert_eq!(root.tree.node(kids[0]).class_name, "flexlib.controls.menuClasses.VerticalMenuItemRenderer");
}