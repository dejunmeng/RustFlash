//! 舞台预览：把 [`DesignerDoc`] 实例化为真正的 `rustflash-flex` 组件树，
//! 用 `display::cpu::paint_cpu_rgba` 以 1:1 像素绘制，再叠加设计器网格。
//!
//! 预览使用与 MXML 运行时相同的组件（CanvasButton / WindowShade / HSlider /
//! SuperTabNavigator / Docker / ...），因此设计器所见即 flexlib 皮肤实际效果。

use crate::catalog::find;
use crate::model::{color_argb, DesignerDoc, Widget};
use rustflash_flex::core::{BoxDirection, Color, Component, Size, StyleValue, UiRoot};
use rustflash_flex::display::cpu::{paint_cpu_rgba, CpuTarget};
use rustflash_flex::flexlib::baseClasses::SliderBase;
use rustflash_flex::flexlib::controls::{
    row_of, DataGrid as FlexDataGrid, DataGridColumn, TreeGrid,
};
use rustflash_flex::flexlib::{
    Base64Image, CanvasButton, ConvertibleTreeList, Docker, Fire, FlowBox, FlowContainer,
    HAccordion, HSlider, Highlighter, IconLoader, MDICanvas, MDIWindow, PopUpToolBar,
    PromptingTextArea, PromptingTextInput, SuperTabNavigator, VAccordion, VSlider,
    WindowShade,
};
use rustflash_flex::mx::containers::{
    ApplicationControlBar, Canvas, FlexBox, Form, FormItem, HBox, Panel, Tile, TitleWindow, VBox,
    ViewStack,
};
use rustflash_flex::mx::controls::{
    Button, Chart, CheckBox, ColorPicker, ComboBox, DataGrid as MxDataGrid, Image, Label, Legend,
    List, NumericStepper, RadioButton, Spacer, Text, TextInput, ToggleButtonBar, VRule,
};

#[derive(Clone, Debug)]
pub struct PreviewFrame {
    pub width: u32,
    pub height: u32,
    /// RGBA8，`width * height * 4`。
    pub rgba: Vec<u8>,
}

impl PreviewFrame {
    pub fn pixel(&self, x: u32, y: u32) -> [u8; 4] {
        if x >= self.width || y >= self.height {
            return [0, 0, 0, 0];
        }
        let i = ((y * self.width + x) * 4) as usize;
        [self.rgba[i], self.rgba[i + 1], self.rgba[i + 2], self.rgba[i + 3]]
    }
}

fn set_base(
    node: &mut rustflash_flex::core::Node,
    w: &Widget,
    parent_x: f32,
    parent_y: f32,
) {
    node.explicit = Size::new(w.width, w.height);
    node.pos = (w.x - parent_x, w.y - parent_y);
    node.visible = w.visible;
    node.selected = w.selected;
    node.style_overrides
        .insert("fontSize".into(), StyleValue::Number(w.font_size));
    if !w.enabled {
        node.style_overrides
            .insert("enabled".into(), StyleValue::Bool(false));
    }
}

fn instantiate(w: &Widget, parent_x: f32, parent_y: f32) -> Option<Box<dyn Component>> {
    let entry = find(&w.tag)?;
    let fs = w.font_size;
    let comp: Box<dyn Component> = match entry.tag {
        "flexlib:CanvasButton" => {
            let mut c = CanvasButton::new().with_label(w.text.clone());
            c.font_size = fs;
            Box::new(c)
        }
        "flexlib:PromptingTextInput" => {
            let mut c = PromptingTextInput::new().with_prompt(w.prompt.clone());
            c.text = w.text.clone();
            c.font_size = fs;
            Box::new(c)
        }
        "flexlib:PromptingTextArea" => {
            let mut c = PromptingTextArea::new().with_prompt(w.prompt.clone());
            c.text = w.text.clone();
            c.font_size = fs;
            Box::new(c)
        }
        "flexlib:HSlider" | "flexlib:VSlider" => {
            let mut base = SliderBase::new(
                w.minimum as f32,
                w.maximum as f32,
                w.value as f32,
            );
            base.snap_interval = if w.step_size > 0.0 { w.step_size as f32 } else { 0.0 };
            if entry.tag == "flexlib:HSlider" {
                let mut c = HSlider::new();
                c.inner.base = base;
                Box::new(c)
            } else {
                let mut c = VSlider::new();
                c.inner.base = base;
                Box::new(c)
            }
        }
        "flexlib:Highlighter" => {
            let mut c = Highlighter::new_for(w.text.clone(), 0xFFFFCC00, 0.0, 0.0);
            c.font_size = fs;
            c.search_text = w.prompt.clone();
            c.recompute();
            Box::new(c)
        }
        "flexlib:WindowShade" => {
            let mut c = WindowShade::new(w.text.clone());
            c.opened = true;
            Box::new(c)
        }
        "flexlib:VAccordion" => {
            let mut c = VAccordion::new();
            let n = w.items.len().max(1) as f32;
            let header = c.base.header_height;
            let content_h = (w.height - header * n - 4.0).max(8.0);
            let content_w = (w.width - 8.0).max(40.0);
            if w.items.is_empty() {
                c.add_panel("Section 1", content_w, content_h);
            } else {
                for item in &w.items {
                    c.add_panel(item.clone(), content_w, content_h);
                }
            }
            let count = c.base.num_panels();
            if count > 0 {
                let idx = w.selected_index.clamp(0, (count - 1) as i32) as usize;
                c.select(idx);
            }
            Box::new(c)
        }
        "flexlib:SuperTabNavigator" => {
            let mut c = SuperTabNavigator::new().with_tabs(w.items.clone());
            c.content_height = (w.height - c.tab_height - 2.0).max(0.0);
            let count = c.tabs.len();
            if count > 0 {
                let idx = w.selected_index.clamp(0, (count - 1) as i32) as usize;
                c.select(idx);
            }
            Box::new(c)
        }
        "flexlib:Docker" => {
            let mut c = Docker::new().with_items(w.items.clone());
            let count = c.items.len();
            if count > 0 {
                c.active_index = w.selected_index.clamp(0, (count - 1) as i32) as usize;
            }
            Box::new(c)
        }
        "flexlib:MDIWindow" => {
            let mut c = MDIWindow::new(w.text.clone());
            c.x = w.x - parent_x;
            c.y = w.y - parent_y;
            c.width = w.width;
            c.height = w.height;
            Box::new(c)
        }
        "mx:Button" => {
            let mut c = Button::new(w.text.clone());
            c.font_size = fs;
            Box::new(c)
        }
        "mx:Label" => Box::new(Label::new(w.text.clone()).font_size(fs)),
        "mx:Text" => {
            let mut c = Text::new(w.text.clone());
            c.font_size = fs;
            Box::new(c)
        }
        "mx:TextInput" => {
            let mut c = TextInput::new(false);
            c.text = w.text.clone();
            c.prompt = w.prompt.clone();
            c.font_size = fs;
            Box::new(c)
        }
        "mx:TextArea" => {
            let mut c = TextInput::new(true);
            c.text = w.text.clone();
            c.prompt = w.prompt.clone();
            c.font_size = fs;
            Box::new(c)
        }
        "mx:CheckBox" => {
            let mut c = CheckBox::new(w.text.clone());
            c.selected = w.selected;
            c.font_size = fs;
            Box::new(c)
        }
        "mx:RadioButton" => {
            let mut c = RadioButton::new(w.text.clone());
            c.selected = w.selected;
            c.font_size = fs;
            Box::new(c)
        }
        "mx:ComboBox" => {
            let mut c = ComboBox::new();
            c.items = w.items.clone();
            let count = c.items.len();
            if count > 0 {
                c.selected_index = w.selected_index.clamp(0, (count - 1) as i32) as usize;
            } else {
                c.selected_index = 0;
            }
            c.font_size = fs;
            Box::new(c)
        }
        "mx:List" => {
            let mut c = List::new();
            c.items = w.items.clone();
            let count = c.items.len();
            c.selected_index = if w.selected_index >= 0 && count > 0 {
                Some((w.selected_index as usize).min(count - 1))
            } else {
                None
            };
            c.font_size = fs;
            Box::new(c)
        }
        "mx:ToggleButtonBar" => {
            let mut c = ToggleButtonBar::new();
            c.items = w.items.clone();
            let count = c.items.len();
            c.selected_index = if w.selected_index >= 0 && count > 0 {
                Some((w.selected_index as usize).min(count - 1))
            } else {
                None
            };
            c.font_size = fs;
            Box::new(c)
        }
        "mx:NumericStepper" => {
            let mut c = NumericStepper::default();
            c.minimum = w.minimum;
            c.maximum = w.maximum.max(w.minimum);
            c.step_size = if w.step_size > 0.0 { w.step_size } else { 1.0 };
            c.value = w.value.clamp(c.minimum, c.maximum);
            Box::new(c)
        }
        "mx:ColorPicker" => {
            let mut c = ColorPicker::default();
            c.selected_color = Color(color_argb(&w.color).unwrap_or(0xFF000000));
            Box::new(c)
        }
        "mx:Panel" => Box::new(Panel::new(w.text.clone())),
        "mx:TitleWindow" => {
            let mut c = TitleWindow::new();
            c.title = w.text.clone();
            Box::new(c)
        }
        "flexlib:TreeGrid" => {
            let mut c = TreeGrid::new();
            c.columns = vec!["Name".to_string(), "Value".to_string()];
            c.rows = vec![
                vec!["Root".to_string(), "10".to_string()],
                vec!["Child".to_string(), "5".to_string()],
            ];
            c.depths = vec![0, 1];
            c.selected_row = Some(0);
            c.open_item_at(0);
            Box::new(c)
        }
        "flexlib:DataGrid" => {
            let mut c = FlexDataGrid::new().with_columns(vec![
                DataGridColumn::new("Name", "name").with_width(140.0),
                DataGridColumn::new("Value", "value").with_width(100.0),
            ]);
            c.rows.push(row_of(&[("name", "Alpha"), ("value", "10")]));
            c.rows.push(row_of(&[("name", "Beta"), ("value", "25")]));
            c.rows.push(row_of(&[("name", "Gamma"), ("value", "40")]));
            c.selected_row = Some(0);
            Box::new(c)
        }
        "flexlib:IconLoader" => {
            let mut c = IconLoader::new().with_source(w.text.clone());
            c.default_size = w.width.min(w.height).max(16.0);
            Box::new(c)
        }
        "flexlib:Fire" => {
            let mut c = Fire::new();
            c.initialize();
            c.start_burning();
            Box::new(c)
        }
        "flexlib:Base64Image" => {
            let c = Base64Image::new();
            Box::new(c)
        }
        "flexlib:HAccordion" => {
            let mut c = HAccordion::new();
            let n = w.items.len().max(1) as f32;
            let header = c.base.header_height;
            let content_w = (w.width - header * n - 4.0).max(8.0);
            let content_h = (w.height - 8.0).max(20.0);
            if w.items.is_empty() {
                c.add_panel("Section 1", content_w, content_h);
            } else {
                for item in &w.items {
                    c.add_panel(item.clone(), content_w, content_h);
                }
            }
            let count = c.base.num_panels();
            if count > 0 {
                let idx = w.selected_index.clamp(0, (count - 1) as i32) as usize;
                c.select(idx);
            }
            Box::new(c)
        }
        "flexlib:MDICanvas" => {
            let mut c = MDICanvas::new().with_windows(w.items.clone());
            let count = c.windows.len();
            if count > 0 {
                let idx = w.selected_index.clamp(0, (count - 1) as i32) as usize;
                c.select(idx);
            }
            Box::new(c)
        }
        "flexlib:FlowBox" => Box::new(FlowBox::new()),
        "flexlib:FlowContainer" => Box::new(FlowContainer::new()),
        "flexlib:PopUpToolBar" => {
            let mut c = PopUpToolBar::new().with_items(w.items.clone());
            c.open = true;
            let count = c.items.len();
            if count > 0 {
                let idx = w.selected_index.clamp(0, (count - 1) as i32) as usize;
                c.selected = Some(idx);
            }
            Box::new(c)
        }
        "flexlib:ConvertibleTreeList" => {
            let mut c = ConvertibleTreeList::new().with_items(w.items.clone());
            let count = c.items.len();
            if count > 0 {
                let idx = w.selected_index.clamp(0, (count - 1) as i32) as usize;
                c.select(idx);
            }
            c.expanded = true;
            Box::new(c)
        }
        "mx:DataGrid" => {
            let mut c = MxDataGrid::new();
            c.columns = vec!["Name".to_string(), "Value".to_string()];
            c.rows = vec![
                vec!["Alpha".to_string(), "10".to_string()],
                vec!["Beta".to_string(), "25".to_string()],
                vec!["Gamma".to_string(), "40".to_string()],
            ];
            c.selected_row = Some(0);
            Box::new(c)
        }
        "mx:Image" => {
            let mut c = Image::new();
            c.source = w.text.clone();
            c.width = w.width;
            c.height = w.height;
            Box::new(c)
        }
        "mx:Chart" => {
            let mut c = Chart::new("mx.charts.Chart");
            c.title = w.text.clone();
            Box::new(c)
        }
        "mx:Legend" => {
            let mut c = Legend::default();
            c.label = w.text.clone();
            Box::new(c)
        }
        "mx:VRule" => Box::new(VRule),
        "mx:Spacer" => Box::new(Spacer),
        "mx:VBox" => Box::new(VBox::new()),
        "mx:HBox" => Box::new(HBox::new()),
        "mx:Canvas" => Box::new(Canvas::new()),
        "mx:Form" => Box::new(Form),
        "mx:FormItem" => {
            let mut c = FormItem::new();
            c.label = w.text.clone();
            Box::new(c)
        }
        "mx:Tile" => Box::new(Tile::new()),
        "mx:ViewStack" => Box::new(ViewStack { selected_index: 0 }),
        "mx:ApplicationControlBar" => Box::new(ApplicationControlBar::new()),
        "mx:Box" => Box::new(FlexBox { direction: BoxDirection::Vertical }),
        _ => return rustflash_flex::mx::create_mx(entry.class_name),
    };
    Some(comp)
}

fn build_tree(doc: &DesignerDoc) -> (UiRoot, rustflash_flex::core::NodeId) {
    fn mount_widget(
        root: &mut UiRoot,
        parent: rustflash_flex::core::NodeId,
        w: &Widget,
        parent_x: f32,
        parent_y: f32,
    ) {
        if !w.visible {
            return;
        }
        let Some(comp) = instantiate(w, parent_x, parent_y) else {
            return;
        };
        let id = root.mount(Some(comp), Some(parent));
        let show_label = w.children.is_empty();
        let n = root.tree.node_mut(id);
        set_base(n, w, parent_x, parent_y);
        if is_design_placeholder(&w.tag) {
            decorate_placeholder(n, w, show_label);
        }
        for child in &w.children {
            mount_widget(root, id, child, w.x, w.y);
        }
    }

    let mut root = UiRoot::new(doc.width, doc.height);
    let stage = if let Some(root_widget) = doc.root_container() {
        let comp: Box<dyn Component> = match instantiate(&root_widget, 0.0, 0.0) {
            Some(comp) => comp,
            None => Box::new(Canvas::new()),
        };
        let id = root.mount(Some(comp), None);
        {
            let n = root.tree.node_mut(id);
            set_base(n, &root_widget, 0.0, 0.0);
            if is_design_placeholder(&root_widget.tag) {
                decorate_placeholder(n, &root_widget, root_widget.children.is_empty());
            }
        }
        for child in &root_widget.children {
            mount_widget(&mut root, id, child, root_widget.x, root_widget.y);
        }
        id
    } else {
        let stage = root.mount(Some(Box::new(Canvas::new())), None);
        {
            let n = root.tree.node_mut(stage);
            n.explicit = Size::new(doc.width, doc.height);
            n.pos = (0.0, 0.0);
        }
        for w in &doc.widgets {
            mount_widget(&mut root, stage, w, 0.0, 0.0);
        }
        stage
    };
    (root, stage)
}

/// 空布局容器在预览中需要可见的浅色占位框，方便拖放和调整大小。
fn is_design_placeholder(tag: &str) -> bool {
    matches!(
        tag,
        "mx:VBox"
            | "mx:HBox"
            | "mx:Canvas"
            | "mx:Form"
            | "mx:FormItem"
            | "mx:Tile"
            | "mx:ViewStack"
            | "mx:Box"
            | "mx:Spacer"
            | "flexlib:FlowBox"
            | "flexlib:FlowContainer"
    )
}

fn decorate_placeholder(node: &mut rustflash_flex::core::Node, w: &Widget, show_label: bool) {
    node.background_color = Some(Color(0xFFF4_F7FB));
    node.background_alpha = 1.0;
    node.border_style = Some("solid".into());
    node.corner_radius = 2.0;
    if show_label && node.text.is_empty() {
        if let Some(entry) = find(&w.tag) {
            node.text = entry.label.to_string();
        }
    }
}

fn inside_any_widget(doc: &DesignerDoc, x: f32, y: f32) -> bool {
    doc.flat_widgets().iter().any(|w| {
        w.visible && x >= w.x && x < w.right() && y >= w.y && y < w.bottom()
    })
}

fn blend_pixel(rgba: &mut [u8], width: u32, x: u32, y: u32, r: u8, g: u8, b: u8, alpha: f32) {
    let i = ((y * width + x) * 4) as usize;
    if i + 3 >= rgba.len() {
        return;
    }
    let a = alpha.clamp(0.0, 1.0);
    let inv = 1.0 - a;
    rgba[i] = (rgba[i] as f32 * inv + r as f32 * a).round().clamp(0.0, 255.0) as u8;
    rgba[i + 1] = (rgba[i + 1] as f32 * inv + g as f32 * a).round().clamp(0.0, 255.0) as u8;
    rgba[i + 2] = (rgba[i + 2] as f32 * inv + b as f32 * a).round().clamp(0.0, 255.0) as u8;
}

fn draw_grid(doc: &DesignerDoc, width: u32, height: u32, rgba: &mut [u8]) {
    if !doc.show_grid || doc.grid_size < 2.0 {
        return;
    }
    let g = doc.grid_size.max(2.0);
    // 细网格 + 每 4 格深一点的“主网格”，颜色在浅色/深色背景上都保持克制。
    let nx = (width as f32 / g).floor() as i32;
    let ny = (height as f32 / g).floor() as i32;
    for i in 1..=nx {
        let fx = (i as f32 * g).round();
        if fx <= 0.0 || fx >= width as f32 {
            continue;
        }
        let x = fx as u32;
        let major = i % 4 == 0;
        let a = if major { 0.30 } else { 0.16 };
        for y in 0..height {
            if inside_any_widget(doc, fx + 0.25, y as f32 + 0.5) {
                continue;
            }
            blend_pixel(rgba, width, x, y, 96, 122, 162, a);
        }
    }
    for j in 1..=ny {
        let fy = (j as f32 * g).round();
        if fy <= 0.0 || fy >= height as f32 {
            continue;
        }
        let y = fy as u32;
        let major = j % 4 == 0;
        let a = if major { 0.30 } else { 0.16 };
        for x in 0..width {
            if inside_any_widget(doc, x as f32 + 0.5, fy + 0.25) {
                continue;
            }
            blend_pixel(rgba, width, x, y, 96, 122, 162, a);
        }
    }
}

/// 渲染设计舞台（1:1 像素）。返回 RGBA 缓冲及尺寸。
pub fn render_preview(doc: &DesignerDoc) -> PreviewFrame {
    let width = doc.width.max(1.0).round() as u32;
    let height = doc.height.max(1.0).round() as u32;
    let (mut root, stage) = build_tree(doc);
    root.validate();
    let mut target = CpuTarget::new(width as usize, height as usize);
    target.background = color_argb(&doc.background).unwrap_or(0xFFFF_FFFF);
    let mut rgba = paint_cpu_rgba(&root.tree, stage, &target);
    if rgba.len() != (width * height * 4) as usize {
        rgba.resize((width * height * 4) as usize, 0);
    }
    draw_grid(doc, width, height, &mut rgba);
    PreviewFrame {
        width,
        height,
        rgba,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn demo_document_renders_with_visible_widgets_and_grid() {
        let doc = DesignerDoc::new_demo();
        let frame = render_preview(&doc);
        assert_eq!(frame.width, 800);
        assert_eq!(frame.height, 600);
        assert_eq!(frame.rgba.len(), 800 * 600 * 4);
        // 背景色
        let bg = frame.pixel(2, 2);
        assert_eq!(&bg[..3], &[0xf7, 0xf9, 0xfc]);
        // 某条网格线（x=8*? 且不在组件内）应与背景不同
        let line = frame.pixel(8, 2);
        assert_ne!(line, bg);
        // 组件区域存在明显非背景像素
        let mut non_bg = 0;
        let mut painted = 0usize;
        for w in &doc.widgets {
            for y in (w.y.max(0.0) as u32)..(w.bottom().min(doc.height) as u32) {
                for x in (w.x.max(0.0) as u32)..(w.right().min(doc.width) as u32) {
                    painted += 1;
                    let p = frame.pixel(x, y);
                    if p[..3] != bg[..3] {
                        non_bg += 1;
                    }
                }
            }
        }
        assert!(painted > 0);
        assert!(non_bg > painted / 20, "widgets should visibly paint: {non_bg}/{painted}");
    }

    #[test]
    fn non_application_root_is_rendered_and_lays_out_children() {
        let mut doc = DesignerDoc::new_empty();
        doc.root_tag = "mx:Panel".into();
        doc.root_attrs.push(("title".into(), "Settings".into()));
        doc.add_from_catalog("mx:Button", 100.0, 100.0).unwrap();
        doc.reflow_all();
        assert_eq!(doc.widgets[0].y, 24.0, "Panel root header offset");
        let (root, stage) = build_tree(&doc);
        let node = root.tree.node(stage);
        assert_eq!(node.class_name, "mx.containers.Panel");
        assert_eq!(node.text, "Settings");
        assert!(!node.children.is_empty());
        let frame = render_preview(&doc);
        assert_eq!(frame.rgba.len(), 800 * 600 * 4);
    }

    #[test]
    fn every_catalog_component_instantiates_and_paints() {
        let mut doc = DesignerDoc::new_empty();
        let mut x = 16.0f32;
        let mut y = 16.0f32;
        for entry in crate::catalog::CATALOG {
            let mut w = Widget::from_catalog(entry, format!("probe{}", doc.widgets.len()));
            w.x = x;
            w.y = y;
            w.width = entry.default_width.min(240.0).max(entry.min_width);
            w.height = entry.default_height.min(150.0).max(entry.min_height);
            doc.widgets.push(w);
            x += 260.0;
            if x > 560.0 {
                x = 16.0;
                y += 170.0;
            }
            if y > doc.height - 100.0 {
                doc.height += 170.0;
            }
        }
        let frame = render_preview(&doc);
        assert!(frame.rgba.len() >= 800 * 600 * 4);
        let (root, _) = build_tree(&doc);
        assert!(root.tree.ids().len() > doc.widgets.len());
    }

    #[test]
    fn nested_container_children_are_mounted_under_parent_at_relative_positions() {
        let mut doc = DesignerDoc::new_empty();
        doc.show_grid = false;
        let ci = doc.add_from_catalog("mx:Canvas", 200.0, 200.0).unwrap();
        doc.widgets[ci].x = 100.0;
        doc.widgets[ci].y = 80.0;
        doc.widgets[ci].width = 300.0;
        doc.widgets[ci].height = 220.0;
        let bi = doc
            .add_in_container("mx:Button", Some(&[ci]), 160.0, 140.0)
            .unwrap();
        assert_eq!(bi, 1);
        let parent = doc.widgets[ci].clone();
        let child = parent.children[0].clone();
        let frame = render_preview(&doc);
        assert_eq!(frame.width, 800);
        assert_eq!(frame.height, 600);
        let (mut root, stage) = build_tree(&doc);
        root.validate();
        let parent_node = root.tree.node(stage).children[0];
        assert_eq!(root.tree.node(parent_node).pos, (100.0, 80.0));
        let child_node = root.tree.node(root.tree.node(stage).children[0]).children[0];
        assert_eq!(
            root.tree.node(child_node).pos,
            (child.x - parent.x, child.y - parent.y)
        );
        assert!(root.tree.node(child_node).actual.w > 0.0);
    }

    #[test]
    fn hidden_widgets_are_not_painted_and_grid_can_be_disabled() {
        let mut doc = DesignerDoc::new_empty();
        let idx = doc
            .add_from_catalog("flexlib:CanvasButton", 200.0, 200.0)
            .unwrap();
        doc.widgets[idx].visible = false;
        doc.show_grid = false;
        let frame = render_preview(&doc);
        assert_eq!(&frame.pixel(200, 200)[..3], &[0xf7, 0xf9, 0xfc]);
    }
}
