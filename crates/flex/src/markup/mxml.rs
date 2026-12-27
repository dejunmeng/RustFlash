//! MXML document builder: maps `<mx:*>` tags and attributes onto Rust MX components.

use super::css::parse_css_into;
use super::xml::{parse_xml, XmlNode};
use std::collections::HashMap;
use crate::core::{
    BoxDirection, Color, HAlign, NodeId, StyleValue, UiRoot, VAlign,
};
use crate::mx::containers::{Canvas, FlexBox, FormItem, HBox, Panel, Tile, TitleWindow, VBox, ViewStack};
use crate::mx::core::{Application, Container, UIComponent};
use crate::mx::controls::{Button, Chart, CheckBox, ColorPicker, ComboBox, DataGrid, Image, Label, Legend, List, NumericStepper, RadioButton, Text, TextInput, ToggleButtonBar};

pub struct MxmlApp {
    pub root: UiRoot,
    pub root_id: NodeId,
    pub script: String,
    pub warnings: Vec<String>,
}

const STYLE_KEYS: &[&str] = &[
    "paddingLeft",
    "paddingTop",
    "paddingRight",
    "paddingBottom",
    "horizontalGap",
    "verticalGap",
    "textAlign",
    "fontFamily",
    "fontSize",
    "fontWeight",
    "fontStyle",
    "backgroundAlpha",
    "cornerRadius",
    "borderStyle",
    "borderColor",
    "horizontalScrollPolicy",
    "verticalScrollPolicy",
    "horizontalAlign",
    "verticalAlign",
];

fn map_tag(tag: &str) -> Option<String> {
    let local = tag.rsplit(':').next().unwrap_or(tag);
    let prefix = tag.split_once(':').map(|(p, _)| p).unwrap_or("mx");
    if !tag.contains(':') {
        match local {
            "CanvasButtonAccordionHeader" => return Some("flexlib.controls.CanvasButtonAccordionHeader".into()),
            "ImageMap" => return Some("flexlib.controls.ImageMap".into()),
            _ => {}
        }
    }
    match (prefix, local) {
        ("mx", "Application") => Some("mx.core.Application".into()),
        ("mx", "UIComponent") => Some("mx.core.UIComponent".into()),
        ("mx", "Container") => Some("mx.core.Container".into()),
        ("mx", "Label") => Some("mx.controls.Label".into()),
        ("mx", "Button") => Some("mx.controls.Button".into()),
        ("mx", "Canvas") => Some("mx.containers.Canvas".into()),
        ("mx", "VBox") => Some("mx.containers.VBox".into()),
        ("mx", "HBox") => Some("mx.containers.HBox".into()),
        ("mx", "Panel") => Some("mx.containers.Panel".into()),
        ("mx", "Form") => Some("mx.containers.Form".into()),
        ("mx", "FormItem") => Some("mx.containers.FormItem".into()),
        ("mx", "Box") => Some("mx.containers.Box".into()),
        ("mx", "TitleWindow") => Some("mx.containers.TitleWindow".into()),
        ("mx", "ControlBar") => Some("mx.containers.ControlBar".into()),
        ("mx", "ApplicationControlBar") => Some("mx.containers.ApplicationControlBar".into()),
        ("mx", "ViewStack") => Some("mx.containers.ViewStack".into()),
        ("mx", "TextInput") => Some("mx.controls.TextInput".into()),
        ("mx", "TextArea") => Some("mx.controls.TextArea".into()),
        ("mx", "Image") => Some("mx.controls.Image".into()),
        ("mx", "Spacer") => Some("mx.controls.Spacer".into()),
        ("mx", "CheckBox") => Some("mx.controls.CheckBox".into()),
        ("mx", "RadioButton") => Some("mx.controls.RadioButton".into()),
        ("mx", "NumericStepper") => Some("mx.controls.NumericStepper".into()),
        ("mx", "ComboBox") => Some("mx.controls.ComboBox".into()),
        ("mx", "ColorPicker") => Some("mx.controls.ColorPicker".into()),
        ("mx", "ToggleButtonBar") => Some("mx.controls.ToggleButtonBar".into()),
        ("mx", "Text") => Some("mx.controls.Text".into()),
        ("mx", "VRule") => Some("mx.controls.VRule".into()),
        ("mx", "Tile") => Some("mx.containers.Tile".into()),
        ("mx", "List") => Some("mx.controls.List".into()),
        ("mx", "DataGrid") => Some("mx.controls.DataGrid".into()),
        ("mx", "LineChart") => Some("mx.charts.LineChart".into()),
        ("mx", "ColumnChart") => Some("mx.charts.ColumnChart".into()),
        ("mx", "PieChart") => Some("mx.charts.PieChart".into()),
        ("mx", "CartesianChart") => Some("mx.charts.CartesianChart".into()),
        ("mx", "Legend") => Some("mx.charts.Legend".into()),
        ("flexlib", "TreeGrid") => Some("flexlib.controls.TreeGrid".into()),
        ("flexlib", "TreeGridColumn") => Some("flexlib.controls.TreeGridColumn".into()),
        ("flexlib", "ConvertibleTreeList") => Some("flexlib.containers.ConvertibleTreeList".into()),
        ("flexlib", "SuperTabNavigator") => Some("flexlib.containers.SuperTabNavigator".into()),
        ("flexlib", "SuperTabBar") => Some("flexlib.controls.SuperTabBar".into()),
        ("flexlib", "SuperTab") => Some("flexlib.containers.SuperTab".into()),
        ("flexlib", "MDIWindow") => Some("flexlib.containers.MDIWindow".into()),
        ("flexlib", "MDICanvas") => Some("flexlib.containers.MDICanvas".into()),
        ("flexlib", "Fire") => Some("flexlib.controls.Fire".into()),
        ("flexlib", "PopUpToolBar") => Some("flexlib.containers.PopUpToolBar".into()),
        ("flexlib", "HorizontalAxisDataSelector") => Some("flexlib.charts.HorizontalAxisDataSelector".into()),
        ("iconloader", "IconLoader") => Some("flexlib.controls.IconLoader".into()),
        ("ui", _) | ("ac", _) | ("local", _) => Some("mx.core.UIComponent".into()),
        ("flexlib", "ScheduleViewer") => Some("flexlib.scheduling.ScheduleViewer".into()),
        ("flexlib", "Timeline") => Some("flexlib.scheduling.Timeline".into()),
        ("flexlib", "SimpleScheduleEntry") => Some("flexlib.scheduling.scheduleClasses.SimpleScheduleEntry".into()),

        ("flexlib", "CanvasButton") => Some("flexlib.controls.CanvasButton".into()),
        ("flexlib", "WindowShade") => Some("flexlib.containers.WindowShade".into()),
        ("flexlib", "FlowBox") => Some("flexlib.containers.FlowBox".into()),
        ("flexlib", "FlowContainer") => Some("flexlib.containers.FlowContainer".into()),
        ("flexlib", "PromptingTextInput") => Some("flexlib.controls.PromptingTextInput".into()),
        ("flexlib", "PromptingTextArea") => Some("flexlib.controls.PromptingTextArea".into()),
        ("flexlib", "Base64Image") => Some("flexlib.controls.Base64Image".into()),
        ("flexlib", "ImageMap") => Some("flexlib.controls.ImageMap".into()),
        ("flexlib", "AdvancedForm") => Some("flexlib.containers.AdvancedForm".into()),
        ("flexlib", "Highlighter") => Some("flexlib.controls.Highlighter".into()),
        ("flexlib", "VerticalMenuBar") => Some("flexlib.controls.VerticalMenuBar".into()),
        ("flexlib", "HSlider") => Some("flexlib.controls.HSlider".into()),
        ("flexlib", "VSlider") => Some("flexlib.controls.VSlider".into()),
        ("mx", "HSlider") => Some("flexlib.controls.HSlider".into()),
        ("mx", "VSlider") => Some("flexlib.controls.VSlider".into()),
        ("mx", "MenuBar") => Some("flexlib.controls.ScrollableMenuBar".into()),
        ("mx", "PopUpMenuButton") => Some("flexlib.controls.ScrollablePopUpMenuButton".into()),
        ("flexlib", "ScrollableMenu") => Some("flexlib.controls.ScrollableMenu".into()),
        ("flexlib", "ScrollableArrowMenu") => Some("flexlib.controls.ScrollableArrowMenu".into()),
        ("flexlib", "ScrollablePopUpMenuButton") => Some("flexlib.controls.ScrollablePopUpMenuButton".into()),
        ("flexlib", "ScrollableMenuBar") => Some("flexlib.controls.ScrollableMenuBar".into()),
        ("flexlib", "PopUpMenuButtonBase") => Some("flexlib.baseClasses.PopUpMenuButtonBase".into()),
        ("mx", "Accordion") => Some("flexlib.containers.VAccordion".into()),
        ("flexlib", "HAccordion") => Some("flexlib.containers.HAccordion".into()),
        ("flexlib", "VAccordion") => Some("flexlib.containers.VAccordion".into()),
        ("flexlib", "AccordionHeader") => Some("flexlib.controls.AccordionHeader".into()),
        ("flexlib", "CanvasButtonAccordionHeader") => Some("flexlib.controls.CanvasButtonAccordionHeader".into()),
        ("flexlib", "Docker") => Some("flexlib.containers.Docker".into()),
        ("flexlib", "DockableToolBar") => Some("flexlib.controls.DockableToolBar".into()),
        ("flexlib", "DragScrollingCanvas") => Some("flexlib.controls.DragScrollingCanvas".into()),
        ("flexlib", "ButtonScrollingCanvas") => Some("flexlib.controls.ButtonScrollingCanvas".into()),


        _ => None,
    }
}

fn collect_vars(node: &XmlNode, vars: &mut HashMap<String, String>) {
    if let Some(id) = node.attr("id") {
        let val = if node.local_name() == "String" {
            node.text.trim().to_string()
        } else {
            node.attr("text").unwrap_or("").to_string()
        };
        if !val.is_empty() {
            vars.insert(id.to_string(), val);
        }
    }
    for c in &node.children {
        collect_vars(c, vars);
    }
}

fn resolve_value(raw: &str, vars: &HashMap<String, String>) -> String {
    if !raw.contains('{') {
        return raw.to_string();
    }
    let mut cur = raw.to_string();
    for _ in 0..6 {
        let t = cur.trim();
        let Some(expr) = t.strip_prefix('{').and_then(|x| x.strip_suffix('}')) else {
            return cur;
        };
        let mut e = expr.trim();
        if let Some(inner) = e.strip_prefix("StringUtil.trim(").and_then(|x| x.strip_suffix(')')) {
            e = inner.trim();
        }
        let next = if let Some((name, prop)) = e.split_once('.') {
            if matches!(prop.trim(), "text" | "label") {
                vars.get(name.trim()).cloned()
            } else {
                None
            }
        } else {
            vars.get(e).cloned()
        };
        match next {
            Some(v) => cur = v,
            None => return String::new(),
        }
    }
    cur
}

fn is_meta_tag(tag: &str) -> bool {
    let local = tag.rsplit(':').next().unwrap_or(tag);
    matches!(local, "Script" | "Style" | "Metadata" | "Declarations")
}

fn is_inline_decl(tag: &str) -> bool {
    let local = tag.rsplit(':').next().unwrap_or(tag);
    matches!(
        local,
        "String" | "Number" | "int" | "uint" | "Boolean" | "Object" | "Array" | "ArrayCollection"
            | "XML" | "XMLList" | "dataProvider" | "columns" | "source" | "items" | "fill" | "htmlText" | "area" | "map" | "series" | "LineSeries" | "ColumnSeries" | "PieSeries" | "horizontalAxis" | "verticalAxis" | "horizontalAxisRenderers" | "verticalAxisRenderers" | "AxisRenderer" | "CategoryAxis" | "LinearAxis" | "DateTimeAxis" | "annotationElements" | "backgroundElements" | "calloutStroke" | "radialStroke" | "stroke" | "GridLines" | "verticalStroke" | "horizontalFill" | "horizontalAlternateFill"
            | "filters" | "states" | "transitions" | "effect" | "effectStart" | "effectEnd"
            | "layout" | "Move" | "Fade" | "Resize" | "Parallel" | "Tween" | "WipeDown" | "SolidColor"
            | "Stroke" | "DataGridColumn" | "TreeGridColumn" | "RadioButtonGroup" | "Validator"
            | "DateFormatter" | "HTTPService" | "Repeater" | "Script" | "Style" | "Metadata" | "Declarations"
    )
}

fn collect_meta(node: &XmlNode, scripts: &mut String, styles_css: &mut String) {
    let local = node.local_name();
    if local == "Script" {
        scripts.push_str(&node.text);
        scripts.push('\n');
        return;
    }
    if local == "Style" {
        styles_css.push_str(&node.text);
        styles_css.push('\n');
        return;
    }
    for c in &node.children {
        collect_meta(c, scripts, styles_css);
    }
}

fn parse_percent(v: &str) -> Option<f32> {
    v.trim().strip_suffix('%').and_then(|n| n.trim().parse::<f32>().ok())
}

fn parse_number(v: &str) -> Option<f32> {
    v.trim().parse::<f32>().ok()
}

fn mount_component(root: &mut UiRoot, class_name: &str, parent: Option<NodeId>) -> NodeId {
    let comp = root.classes.create(class_name);
    root.mount(comp, parent)
}

fn collect_menu_items(xml: &XmlNode, data_provider: Option<&str>, vars: &HashMap<String, String>) -> Vec<String> {
    for c in &xml.children {
        if c.local_name() == "dataProvider" {
            let labels: Vec<String> = c.children.iter().filter_map(|n| n.attr("label").map(|s| s.to_string())).collect();
            if !labels.is_empty() { return labels; }
            let items: Vec<String> = c.children.iter().map(|n| n.text.trim().to_string()).filter(|s| !s.is_empty()).collect();
            if !items.is_empty() { return items; }
        }
    }
    if let Some(dp) = data_provider {
        let t = dp.trim();
        if (t.starts_with('[') && t.ends_with(']')) || (t.starts_with('"') && t.ends_with('"')) {
            let inner = t.trim_start_matches('[').trim_end_matches(']');
            let items: Vec<String> = inner.split(',').map(|x| x.trim().trim_matches(|ch| ch == '\'' || ch == '"').to_string()).filter(|x| !x.is_empty()).collect();
            if !items.is_empty() { return items; }
        }
        if let Some(label) = vars.get(t.trim_matches(|ch| ch == '{' || ch == '}').trim()) {
            return label.split(',').map(|x| x.trim().to_string()).filter(|x| !x.is_empty()).collect();
        }
    }
    Vec::new()
}

fn apply_slider_props(base: &mut crate::flexlib::SliderBase, xml: &XmlNode, vars: &HashMap<String, String>) {
    let get = |name: &str| xml.attr(name).map(|v| resolve_value(v, vars));
    if let Some(v) = get("minimum").and_then(|v| v.parse::<f32>().ok()) { base.minimum = v; }
    if let Some(v) = get("maximum").and_then(|v| v.parse::<f32>().ok()) { base.maximum = v; }
    if let Some(v) = get("value").and_then(|v| v.parse::<f32>().ok()) { base.value = v; }
    if let Some(v) = get("snapInterval").and_then(|v| v.parse::<f32>().ok()) { base.snap_interval = v; }
    if let Some(v) = get("enabled") { base.enabled = v != "false"; }
}

fn apply_props(root: &mut UiRoot, id: NodeId, xml: &XmlNode, warnings: &mut Vec<String>, vars: &HashMap<String, String>) {
    let attrs: Vec<(String, String)> = xml.attrs.iter().map(|(k, v)| (k.clone(), resolve_value(v, vars))).collect();
    let get = |name: &str| -> Option<&str> { attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str()) };
    // Node geometry first.
    for (k, v) in &attrs {
        match k.as_str() {
            "width" => {
                if let Some(p) = parse_percent(v) {
                    root.tree.node_mut(id).percent.w = p;
                } else if let Some(n) = parse_number(v) {
                    root.tree.node_mut(id).explicit.w = n;
                    root.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::MEASURE);
                }
            }
            "height" => {
                if let Some(p) = parse_percent(v) {
                    root.tree.node_mut(id).percent.h = p;
                } else if let Some(n) = parse_number(v) {
                    root.tree.node_mut(id).explicit.h = n;
                    root.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::MEASURE);
                }
            }
            "x" => {
                if let Some(n) = parse_number(v) {
                    root.tree.node_mut(id).pos.0 = n;
                }
            }
            "y" => {
                if let Some(n) = parse_number(v) {
                    root.tree.node_mut(id).pos.1 = n;
                }
            }
            "visible" => root.tree.node_mut(id).visible = v != "false",
            "styleName" => root.tree.node_mut(id).style_name = Some(v.clone()),
            _ => {}
        }
    }

    // Component-level fields.
    if let Some(comp) = root.component_mut(id) {
        let any = comp.as_any_mut();
        if let Some(any) = any {
            if let Some(label) = any.downcast_mut::<Label>() {
                if let Some(t) = get("text") {
                    label.text = t.to_string();
                }
            }
            if let Some(btn) = any.downcast_mut::<Button>() {
                if let Some(t) = get("label") {
                    btn.label = t.to_string();
                }
                if let Some(t) = get("click") {
                    let name = t.trim().trim_end_matches(';').trim_end_matches("()").trim();
                    btn.action = Some(name.to_string());
                }
            }
            if let Some(ti) = any.downcast_mut::<TextInput>() {
                if let Some(t) = get("text") { ti.text = t.to_string(); }
                if let Some(t) = get("prompt") { ti.prompt = t.to_string(); }
            }
            if let Some(img) = any.downcast_mut::<Image>() {
                if let Some(s) = get("source") { img.source = s.to_string(); }
                if let Some(w) = get("width").and_then(parse_number) { img.width = w; }
                if let Some(h) = get("height").and_then(parse_number) { img.height = h; }
            }
            if let Some(fi) = any.downcast_mut::<FormItem>() {
                if let Some(l) = get("label") { fi.label = l.to_string(); }
            }
            if let Some(tw) = any.downcast_mut::<TitleWindow>() {
                if let Some(t) = get("title") { tw.title = t.to_string(); }
            }
            if let Some(vs) = any.downcast_mut::<ViewStack>() {
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { vs.selected_index = i; }
            }
            if let Some(b) = any.downcast_mut::<FlexBox>() {
                if let Some("horizontal") = get("direction") { b.direction = BoxDirection::Horizontal; }
                if let Some("vertical") = get("direction") { b.direction = BoxDirection::Vertical; }
            }
            if let Some(ws) = any.downcast_mut::<crate::flexlib::WindowShade>() {
                if let Some(l) = get("label") { ws.label = l.to_string(); }
                if let Some(o) = get("opened") { ws.opened = o != "false"; }
            }
            if let Some(cb) = any.downcast_mut::<crate::flexlib::CanvasButton>() {
                if let Some(l) = get("label") { cb.label = l.to_string(); }
            }
            if let Some(ti) = any.downcast_mut::<crate::flexlib::PromptingTextInput>() {
                if let Some(p) = get("prompt") { ti.prompt = p.to_string(); }
                if let Some(t) = get("text") { ti.text = t.to_string(); }
                if let Some(p) = get("displayAsPassword") { ti.display_as_password = p == "true"; }
            }
            if let Some(ta) = any.downcast_mut::<crate::flexlib::PromptingTextArea>() {
                if let Some(p) = get("prompt") { ta.prompt = p.to_string(); }
                if let Some(t) = get("text") { ta.text = t.to_string(); }
            }
            if let Some(hs) = any.downcast_mut::<crate::flexlib::HSlider>() {
                apply_slider_props(&mut hs.inner.base, xml, vars);
            }
            if let Some(vs) = any.downcast_mut::<crate::flexlib::VSlider>() {
                apply_slider_props(&mut vs.inner.base, xml, vars);
            }
            if let Some(b64) = any.downcast_mut::<crate::flexlib::Base64Image>() {
                if let Some(src) = get("source") { b64.set_source(src.to_string()); }
            }
            if let Some(h) = any.downcast_mut::<crate::flexlib::Highlighter>() {
                if let Some(t) = get("text") { h.text = t.to_string(); h.recompute(); }
                if let Some(t) = get("searchText") { h.search_text = t.to_string(); h.recompute(); }
            }
            if let Some(bar) = any.downcast_mut::<crate::flexlib::ScrollableMenuBar>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { bar.items = items; }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { bar.select(i); }
            }
            if let Some(menu) = any.downcast_mut::<crate::flexlib::ScrollableMenu>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { menu.base.items = items; }
            }
            if let Some(menu) = any.downcast_mut::<crate::flexlib::ScrollableArrowMenu>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { menu.menu.base.items = items; menu.update_arrows(); }
            }
            if let Some(pop) = any.downcast_mut::<crate::flexlib::ScrollablePopUpMenuButton>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { pop.base.items = items; }
                if let Some(l) = get("label") { pop.label = l.to_string(); }
            }
            if let Some(btn) = any.downcast_mut::<crate::flexlib::PopUpMenuButtonBase>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { btn.items = items; }
            }
            if let Some(d) = any.downcast_mut::<crate::flexlib::Docker>() {
                if let Some(h) = get("horizontal") { d.horizontal = h == "true"; }
                if let Some(i) = get("selectedIndex").or_else(|| get("activeIndex")).and_then(|v| v.parse::<usize>().ok()) { d.select(i); }
                if d.items.is_empty() {
                    for c in &xml.children {
                        if is_meta_tag(&c.name) || is_inline_decl(&c.name) { continue; }
                        if let Some(l) = c.attr("label").or_else(|| c.attr("title")) { d.add_item(l); }
                    }
                }
            }
            if let Some(tb) = any.downcast_mut::<crate::flexlib::DockableToolBar>() {
                if let Some(l) = get("label").or_else(|| get("title")) { tb.label = l.to_string(); }
                if let Some(v) = get("docked") { tb.docked = v == "true"; }
            }
            if let Some(sc) = any.downcast_mut::<crate::flexlib::DragScrollingCanvas>() {
                if let Some(w) = get("contentWidth").or_else(|| get("measuredWidth")).and_then(parse_number) { sc.state.content_width = w; }
                if let Some(h) = get("contentHeight").or_else(|| get("measuredHeight")).and_then(parse_number) { sc.state.content_height = h; }
            }
            if let Some(sc) = any.downcast_mut::<crate::flexlib::ButtonScrollingCanvas>() {
                if let Some(w) = get("contentWidth").or_else(|| get("measuredWidth")).and_then(parse_number) { sc.state.content_width = w; }
                if let Some(h) = get("contentHeight").or_else(|| get("measuredHeight")).and_then(parse_number) { sc.state.content_height = h; }
            }
            if let Some(acc) = any.downcast_mut::<crate::flexlib::VAccordion>() {
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { acc.base.select(i); }
                if acc.base.panels.is_empty() {
                    for c in &xml.children {
                        if is_meta_tag(&c.name) || is_inline_decl(&c.name) { continue; }
                        let label = c.attr("label").or_else(|| c.attr("title")).unwrap_or("");
                        acc.base.add_panel(label, 200.0, 120.0);
                    }
                }
            }
            if let Some(acc) = any.downcast_mut::<crate::flexlib::HAccordion>() {
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { acc.base.select(i); }
                if acc.base.panels.is_empty() {
                    for c in &xml.children {
                        if is_meta_tag(&c.name) || is_inline_decl(&c.name) { continue; }
                        let label = c.attr("label").or_else(|| c.attr("title")).unwrap_or("");
                        acc.base.add_panel(label, 200.0, 120.0);
                    }
                }
            }
            if let Some(h) = any.downcast_mut::<crate::flexlib::AccordionHeader>() {
                if let Some(l) = get("label") { h.label = l.to_string(); }
                if let Some(v) = get("selected") { h.selected = v == "true"; }
            }
            if let Some(h) = any.downcast_mut::<crate::flexlib::CanvasButtonAccordionHeader>() {
                if let Some(l) = get("label") { h.label = l.to_string(); }
                if let Some(v) = get("selected") { h.selected = v == "true"; }
            }
            if let Some(sv) = any.downcast_mut::<crate::flexlib::ScheduleViewer>() {
                if let Some(v) = get("startHour").and_then(parse_number) { sv.start_hour = v; }
                if let Some(v) = get("endHour").and_then(parse_number) { sv.end_hour = v; }
            }
            if let Some(tl) = any.downcast_mut::<crate::flexlib::Timeline>() {
                if let Some(v) = get("startTime").and_then(parse_number) { tl.start_time = v; }
                if let Some(v) = get("endTime").and_then(parse_number) { tl.end_time = v; }
                if let Some(v) = get("currentTime").and_then(parse_number) { tl.current_time = v; }
            }
            if let Some(en) = any.downcast_mut::<crate::flexlib::SimpleScheduleEntry>() {
                if let Some(v) = get("label") { en.label = v.to_string(); }
                if let Some(v) = get("start").and_then(parse_number) { en.start = v; }
                if let Some(v) = get("end").and_then(parse_number) { en.end = v; }
                if let Some(c) = get("color").and_then(Color::parse) { en.color = c; }
            }
            if let Some(il) = any.downcast_mut::<crate::flexlib::IconLoader>() {
                if let Some(src) = get("source") { il.set_source(src.to_string()); }
                if let Some(v) = get("scaleContent") { il.scale_content = v == "true"; }
            }
            if let Some(fire) = any.downcast_mut::<crate::flexlib::Fire>() {
                if let Some(v) = get("intensity").and_then(parse_number) { fire.intensity = v; }
                if let Some(v) = get("heat").and_then(parse_number) { fire.heat = v; }
            }
            if let Some(tb) = any.downcast_mut::<crate::flexlib::PopUpToolBar>() {
                if let Some(v) = get("open") { tb.open = v == "true"; }
            }
            if let Some(ax) = any.downcast_mut::<crate::flexlib::HorizontalAxisDataSelector>() {
                if let Some(vals) = get("values") {
                    ax.values = vals.split(',').filter_map(|x| x.trim().parse::<f32>().ok()).collect();
                }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { ax.select(i); }
            }
            if let Some(nav) = any.downcast_mut::<crate::flexlib::SuperTabNavigator>() {
                if nav.tabs.is_empty() {
                    for c in &xml.children {
                        if is_meta_tag(&c.name) || is_inline_decl(&c.name) { continue; }
                        if let Some(l) = c.attr("label").or_else(|| c.attr("title")) { nav.add_tab(l); }
                    }
                }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { nav.select(i); }
            }
            if let Some(bar) = any.downcast_mut::<crate::flexlib::SuperTabBar>() {
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { bar.select(i); }
            }
            if let Some(tab) = any.downcast_mut::<crate::flexlib::SuperTab>() {
                if let Some(t) = get("title").or_else(|| get("label")) { tab.title = t.to_string(); }
                if let Some(v) = get("closable") { tab.closable = v == "true"; }
            }
            if let Some(win) = any.downcast_mut::<crate::flexlib::MDIWindow>() {
                if let Some(t) = get("title").or_else(|| get("label")) { win.title = t.to_string(); }
                if let Some(v) = get("x").and_then(parse_number) { win.x = v; }
                if let Some(v) = get("y").and_then(parse_number) { win.y = v; }
                if let Some(v) = get("width").and_then(parse_number) { win.width = v; }
                if let Some(v) = get("height").and_then(parse_number) { win.height = v; }
            }
            if let Some(canvas) = any.downcast_mut::<crate::flexlib::MDICanvas>() {
                if canvas.windows.is_empty() {
                    for c in &xml.children {
                        if is_meta_tag(&c.name) || is_inline_decl(&c.name) { continue; }
                        if let Some(l) = c.attr("title").or_else(|| c.attr("label")) { canvas.add_window(l); }
                    }
                }
                if let Some(i) = get("activeIndex").or_else(|| get("selectedIndex")).and_then(|v| v.parse::<usize>().ok()) { canvas.select(i); }
            }
            if let Some(tg) = any.downcast_mut::<crate::flexlib::TreeGrid>() {
                for c in &xml.children {
                    if c.local_name() == "columns" {
                        for col in &c.children {
                            if let Some(t) = col.attr("headerText").or_else(|| col.attr("dataField")) {
                                tg.columns.push(t.to_string());
                                if let Some(w) = col.attr("width").and_then(parse_number) { tg.column_widths.push(w); }
                            }
                        }
                    }
                }
                if let Some(dp) = xml.children.iter().find(|c| c.local_name() == "dataProvider") {
                    for r in &dp.children {
                        let vals: Vec<String> = r.children.iter().filter_map(|v| {
                            let t = v.attr("value").or_else(|| v.attr("label")).unwrap_or(v.text.trim());
                            if t.is_empty() { None } else { Some(t.to_string()) }
                        }).collect();
                        if !vals.is_empty() { tg.rows.push(vals); }
                        else if !r.text.trim().is_empty() { tg.rows.push(vec![r.text.trim().to_string()]); }
                    }
                }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { tg.select(i); }
            }
            if let Some(col) = any.downcast_mut::<crate::flexlib::TreeGridColumn>() {
                if let Some(t) = get("headerText") { col.header_text = t.to_string(); }
                if let Some(t) = get("dataField") { col.data_field = t.to_string(); }
                if let Some(w) = get("width").and_then(parse_number) { col.width = w; }
            }
            if let Some(ct) = any.downcast_mut::<crate::flexlib::ConvertibleTreeList>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { ct.items = items; }
                if let Some(v) = get("expanded") { ct.expanded = v == "true"; }
            }
            if let Some(ch) = any.downcast_mut::<Chart>() {
                if let Some(t) = get("title") { ch.title = t.to_string(); }
            }
            if let Some(lg) = any.downcast_mut::<Legend>() {
                if let Some(t) = get("label").or_else(|| get("title")) { lg.label = t.to_string(); }
            }
            if let Some(list) = any.downcast_mut::<List>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { list.items = items; }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { list.selected_index = Some(i); }
            }
            if let Some(grid) = any.downcast_mut::<DataGrid>() {
                for c in &xml.children {
                    if c.local_name() == "columns" {
                        for col in &c.children {
                            if let Some(t) = col.attr("headerText").or_else(|| col.attr("dataField")) {
                                grid.columns.push(t.to_string());
                            }
                        }
                    }
                }
                if let Some(dp) = xml.children.iter().find(|c| c.local_name() == "dataProvider") {
                    for r in &dp.children {
                        let vals: Vec<String> = r.children.iter().filter_map(|v| {
                            let t = v.attr("value").or_else(|| v.attr("label")).unwrap_or(v.text.trim());
                            if t.is_empty() { None } else { Some(t.to_string()) }
                        }).collect();
                        if !vals.is_empty() { grid.rows.push(vals); }
                        else if !r.text.trim().is_empty() { grid.rows.push(vec![r.text.trim().to_string()]); }
                    }
                }
            }
            if let Some(cb) = any.downcast_mut::<CheckBox>() {
                if let Some(l) = get("label") { cb.label = l.to_string(); }
                if let Some(v) = get("selected") { cb.selected = v == "true"; }
            }
            if let Some(rb) = any.downcast_mut::<RadioButton>() {
                if let Some(l) = get("label") { rb.label = l.to_string(); }
                if let Some(v) = get("selected") { rb.selected = v == "true"; }
            }
            if let Some(ns) = any.downcast_mut::<NumericStepper>() {
                if let Some(v) = get("value").and_then(|v| v.parse::<f64>().ok()) { ns.value = v; }
                if let Some(v) = get("minimum").and_then(|v| v.parse::<f64>().ok()) { ns.minimum = v; }
                if let Some(v) = get("maximum").and_then(|v| v.parse::<f64>().ok()) { ns.maximum = v; }
                if let Some(v) = get("stepSize").and_then(|v| v.parse::<f64>().ok()) { ns.step_size = v; }
            }
            if let Some(combo) = any.downcast_mut::<ComboBox>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { combo.items = items; }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { combo.selected_index = i; }
            }
            if let Some(cp) = any.downcast_mut::<ColorPicker>() {
                if let Some(c) = get("selectedColor").and_then(Color::parse) { cp.selected_color = c; }
            }
            if let Some(tb) = any.downcast_mut::<ToggleButtonBar>() {
                let items = collect_menu_items(xml, get("dataProvider"), vars);
                if !items.is_empty() { tb.items = items; }
                if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) { tb.selected_index = Some(i); }
            }
            if let Some(t) = any.downcast_mut::<Text>() {
                if let Some(v) = get("text") { t.text = v.to_string(); }
                if let Some(v) = get("htmlText") { t.text = v.to_string(); }
                if t.text.is_empty() {
                    if let Some(c) = xml.children.iter().find(|c| c.local_name() == "htmlText") { t.text = c.text.clone(); }
                }
            }
            if let Some(tile) = any.downcast_mut::<Tile>() {
                if let Some(n) = get("columns").or_else(|| get("columnCount")).and_then(|v| v.parse::<usize>().ok()) { tile.columns = n.max(1); }
            }
            if let Some(panel) = any.downcast_mut::<Panel>() {
                if let Some(t) = get("title") {
                    panel.title = t.to_string();
                }
            }
            if let Some(app) = any.downcast_mut::<Application>() {
                if let Some("horizontal" | "hbox") = get("layout") {
                    app.direction = BoxDirection::Horizontal;
                } else if let Some("vertical" | "vbox") = get("layout") {
                    app.direction = BoxDirection::Vertical;
                }
            }
            if let Some(container) = any.downcast_mut::<Container>() {
                if let Some(layout) = get("layout") {
                    container.direction = if layout == "horizontal" { BoxDirection::Horizontal } else { BoxDirection::Vertical };
                }
            }
            if let Some(vb) = any.downcast_mut::<VBox>() {
                if let Some(a) = get("horizontalAlign") {
                    vb.h_align = HAlign::parse(a);
                }
            }
            if let Some(hb) = any.downcast_mut::<HBox>() {
                if let Some(a) = get("verticalAlign") {
                    hb.v_align = match a {
                        "middle" => VAlign::Middle,
                        "bottom" => VAlign::Bottom,
                        _ => VAlign::Top,
                    };
                }
            }
        }
    }
    let _ = UIComponent::new; // keep the base type linked for future tags
    let _ = Canvas::new;

    // Styles and inline property overrides.
    let mut font_size: Option<f32> = None;
    for (k, v) in &xml.attrs {
        match k.as_str() {
            "textAlign" => {
                root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Str(v.clone()));
            }
            "fontFamily" => {
                root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Str(v.clone()));
            }
            "fontSize" => {
                if let Some(n) = parse_number(v) {
                    font_size = Some(n);
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Number(n));
                }
            }
            "color" => {
                if let Some(c) = Color::parse(v) {
                    root.tree.node_mut(id).color = c;
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Color(c));
                }
            }
            "backgroundColor" => {
                if let Some(c) = Color::parse(v) {
                    root.tree.node_mut(id).background_color = Some(c);
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Color(c));
                }
            }
            "backgroundAlpha" => {
                if let Some(n) = parse_number(v) {
                    root.tree.node_mut(id).background_alpha = n;
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Number(n));
                }
            }
            "cornerRadius" => {
                if let Some(n) = parse_number(v) {
                    root.tree.node_mut(id).corner_radius = n;
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Number(n));
                }
            }
            "borderStyle" => {
                root.tree.node_mut(id).border_style = Some(v.clone());
                root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Str(v.clone()));
            }
            _ if STYLE_KEYS.contains(&k.as_str()) => {
                let val = if let Some(c) = Color::parse(v) {
                    StyleValue::Color(c)
                } else {
                    crate::core::styles::parse_style_value(v)
                };
                root.tree.node_mut(id).style_overrides.insert(k.clone(), val);
            }
            _ => {
                // Unknown attributes are tolerated for now (events, id, ...).
                let _ = v;
            }
        }
    }
    if let Some(fs) = font_size {
        if let Some(comp) = root.component_mut(id) {
            if let Some(any) = comp.as_any_mut() {
                if let Some(l) = any.downcast_mut::<Label>() {
                    l.font_size = fs;
                }
                if let Some(b) = any.downcast_mut::<Button>() {
                    b.font_size = fs;
                }
            }
        }
    }
    if (xml.name.starts_with("mx:") || xml.name.starts_with("flexlib:")) && map_tag(&xml.name).is_none() && !is_meta_tag(&xml.name) {
        warnings.push(format!("unsupported MXML tag <{}>", xml.name));
    }
}

fn build_node(
    root: &mut UiRoot,
    xml: &XmlNode,
    parent: Option<NodeId>,
    warnings: &mut Vec<String>,
    vars: &HashMap<String, String>,
) -> NodeId {
    let class_name = map_tag(&xml.name).unwrap_or_else(|| "mx.core.UIComponent".to_string());
    if map_tag(&xml.name).is_none() && !xml.name.starts_with("mx:") {
        warnings.push(format!("unsupported component <{}>", xml.name));
    }
    let id = mount_component(root, &class_name, parent);
    apply_props(root, id, xml, warnings, vars);
    for child in &xml.children {
        if is_meta_tag(&child.name) || is_inline_decl(&child.name) {
            continue;
        }
        build_node(root, child, Some(id), warnings, vars);
    }
    id
}

/// Build a runnable `UiRoot` from an MXML document.
pub fn load_mxml(src: &str, width: f32, height: f32) -> Result<MxmlApp, String> {
    let doc = parse_xml(src)?;
    let mut root = UiRoot::new(width, height);
    crate::mx::register_mx(&mut root.classes);
    crate::flexlib::register_flexlib(&mut root.classes);
    let mut script = String::new();
    let mut css = String::new();
    collect_meta(&doc, &mut script, &mut css);
    if !css.trim().is_empty() {
        parse_css_into(&css, &mut root.styles);
    }
    let mut warnings = Vec::new();
    let mut vars = HashMap::new();
    collect_vars(&doc, &mut vars);
    let root_id = build_node(&mut root, &doc, None, &mut warnings, &vars);
    Ok(MxmlApp { root, root_id, script, warnings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::display::cpu::{paint_cpu_rgba, CpuTarget};

    #[test]
    fn builds_vertical_mxml_and_paints() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="200" height="120" layout="vertical" backgroundColor="#00FF00">
  <mx:Script><![CDATA[ private function doClick():void {} ]]></mx:Script>
  <mx:Label text="Hello" fontSize="16" color="#FF0000"/>
  <mx:Button label="Click" width="80" height="30"/>
  <mx:VBox width="100%" height="100%" horizontalAlign="center">
    <mx:Canvas width="40" height="40" backgroundColor="#0000FF" borderStyle="solid">
      <mx:Label text="in"/>
    </mx:Canvas>
  </mx:VBox>
</mx:Application>"##;
        let mut app = load_mxml(src, 200.0, 120.0).unwrap();
        app.root.validate();
        assert!(app.script.contains("doClick"));
        assert_eq!(app.root.tree.node(app.root_id).class_name, "mx.core.Application");
        let kids = app.root.tree.node(app.root_id).children.clone();
        assert_eq!(kids.len(), 3);
        assert_eq!(app.root.tree.node(kids[0]).text, "Hello");
        assert_eq!(app.root.tree.node(kids[1]).text, "Click");
        // Button sits below the label in vertical layout.
        assert!(app.root.tree.node(kids[1]).pos.1 >= app.root.tree.node(kids[0]).actual.h);
        let target = CpuTarget::new(200, 120);
        let rgba = paint_cpu_rgba(&app.root.tree, app.root_id, &target);
        assert_eq!(rgba.len(), 200 * 120 * 4);
        // Application background is green.
        assert_eq!(&rgba[0..4], &[0, 255, 0, 255]);
    }

    #[test]
    fn reports_unknown_tags() {
        let src = r#"<mx:Application width="100" height="50"><flexlib:Missing/></mx:Application>"#;
        let app = load_mxml(src, 100.0, 50.0).unwrap();
        assert!(app.warnings.iter().any(|w| w.contains("Missing")));
    }

    #[test]
    fn loads_real_flexlib_examples() {
        for (path, w, h) in [
            ("assets/flexlib/examples/CanvasButton/CanvasButton_Sample.mxml", 550.0, 400.0),
            ("assets/flexlib/examples/WindowShade/WindowShade_Sample.mxml", 550.0, 400.0),
            ("assets/flexlib/examples/FlowBox/FlowBox_Sample.mxml", 550.0, 400.0),
        ] {
            let full = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").join(path);
            let src = std::fs::read_to_string(&full).unwrap_or_else(|e| panic!("{}: {e}", full.display()));
            let mut app = load_mxml(&src, w, h).unwrap_or_else(|e| panic!("{path}: {e}"));
            app.root.validate();
            let target = CpuTarget::new(w as usize, h as usize);
            let rgba = paint_cpu_rgba(&app.root.tree, app.root_id, &target);
            assert_eq!(rgba.len(), (w as usize) * (h as usize) * 4);
            assert!(app.warnings.iter().all(|x| !x.contains("unsupported component")), "{path}: {:?}", app.warnings);
        }
    }

    #[test]
    fn parses_all_flexlib_example_mxml() {
        fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
            if let Ok(rd) = std::fs::read_dir(dir) {
                for e in rd.flatten() {
                    let p = e.path();
                    if p.is_dir() {
                        if p.file_name().and_then(|n| n.to_str()) != Some(".svn") { walk(&p, out); }
                    } else if p.extension().and_then(|x| x.to_str()) == Some("mxml") {
                        out.push(p);
                    }
                }
            }
        }
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let dir = base.join("assets/flexlib/examples");
        let mut files = Vec::new();
        walk(&dir, &mut files);
        files.sort();
        assert!(!files.is_empty(), "no bundled MXML fixtures found in {}", dir.display());
        let mut failed = Vec::new();
        let mut unsupported = Vec::new();
        for f in &files {
            let src = std::fs::read_to_string(f).unwrap();
            match load_mxml(&src, 550.0, 400.0) {
                Ok(mut app) => {
                    app.root.validate();
                    for w in &app.warnings {
                        if w.contains("unsupported") { unsupported.push(format!("{}: {w}", f.strip_prefix(&dir).unwrap_or(f).display())); }
                    }
                    let target = CpuTarget::new(550, 400);
                    let _ = paint_cpu_rgba(&app.root.tree, app.root_id, &target);
                }
                Err(e) => failed.push(format!("{}: {e}", f.strip_prefix(&dir).unwrap_or(f).display())),
            }
        }
        assert!(failed.is_empty(), "MXML parse failures ({}): {:#?}", failed.len(), failed);
        assert!(unsupported.is_empty(), "unsupported MXML tags ({})", unsupported.len());
    }

    #[test]
    fn base64_example_binding_decodes_image() {
        let base = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let path = base.join("assets/flexlib/examples/Base64Image/Base64Image_Sample.mxml");
        let src = std::fs::read_to_string(&path).unwrap();
        let app = load_mxml(&src, 550.0, 400.0).unwrap();
        let mut found = false;
        for id in app.root.tree.ids() {
            if let Some(c) = app.root.component(id).and_then(|c| c.as_any()).and_then(|a| a.downcast_ref::<crate::flexlib::Base64Image>()) {
                found = true;
                assert!(c.byte_len() > 100, "decoded bytes={}", c.byte_len());
                assert_eq!(c.mime, "image/gif");
            }
        }
        assert!(found);
    }
    #[test]
    fn wires_rich_mx_and_flexlib_tags() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" xmlns:flexlib="http://flexlib.googlecode.com" width="300" height="200">
  <mx:CheckBox label="Check" selected="true"/>
  <mx:ComboBox><mx:dataProvider><mx:String>One</mx:String><mx:String>Two</mx:String></mx:dataProvider></mx:ComboBox>
  <mx:List><mx:dataProvider><mx:String>Alpha</mx:String><mx:String>Beta</mx:String></mx:dataProvider></mx:List>
  <mx:DataGrid>
    <mx:columns><mx:DataGridColumn headerText="Name"/><mx:DataGridColumn headerText="Age"/></mx:columns>
    <mx:dataProvider><mx:Object><mx:String>Ann</mx:String><mx:String>30</mx:String></mx:Object></mx:dataProvider>
  </mx:DataGrid>
  <mx:Tile columns="2"><mx:Label text="a"/><mx:Label text="b"/><mx:Label text="c"/></mx:Tile>
  <mx:MenuBar dataProvider="['File','Edit']"/>
  <flexlib:ScrollableMenu dataProvider="['Open','Close']"/>
  <flexlib:HAccordion><mx:VBox label="A"/><mx:VBox label="B"/></flexlib:HAccordion>
  <flexlib:Docker><flexlib:DockableToolBar label="Tools"/></flexlib:Docker>
  <flexlib:DragScrollingCanvas contentWidth="500" contentHeight="300"/>
</mx:Application>"##;
        let mut app = load_mxml(src, 300.0, 200.0).unwrap();
        app.root.validate();
        let mut checkbox = 0; let mut combo = 0; let mut list = 0; let mut grid = 0; let mut tile = 0;
        let mut bar = 0; let mut menu = 0; let mut acc = 0; let mut docker = 0; let mut drag = 0;
        for id in app.root.tree.ids() {
            if let Some(any) = app.root.component(id).and_then(|c| c.as_any()) {
                if any.downcast_ref::<CheckBox>().is_some() { checkbox += 1; }
                if let Some(c) = any.downcast_ref::<ComboBox>() { combo += 1; assert_eq!(c.items, vec!["One", "Two"]); }
                if let Some(l) = any.downcast_ref::<List>() { list += 1; assert_eq!(l.items.len(), 2); }
                if let Some(g) = any.downcast_ref::<DataGrid>() { grid += 1; assert_eq!(g.columns.len(), 2); }
                if any.downcast_ref::<Tile>().is_some() { tile += 1; }
                if let Some(b) = any.downcast_ref::<crate::flexlib::ScrollableMenuBar>() { bar += 1; assert_eq!(b.items, vec!["File", "Edit"]); }
                if let Some(m) = any.downcast_ref::<crate::flexlib::ScrollableMenu>() { menu += 1; assert_eq!(m.base.items.len(), 2); }
                if let Some(a) = any.downcast_ref::<crate::flexlib::HAccordion>() { acc += 1; assert_eq!(a.base.num_panels(), 2); }
                if let Some(d) = any.downcast_ref::<crate::flexlib::Docker>() { docker += 1; assert_eq!(d.items, vec!["Tools"]); }
                if let Some(s) = any.downcast_ref::<crate::flexlib::DragScrollingCanvas>() { drag += 1; assert_eq!(s.state.content_width, 500.0); }
            }
        }
        assert_eq!((checkbox, combo, list, grid, tile, bar, menu, acc, docker, drag), (1, 1, 1, 1, 1, 1, 1, 1, 1, 1), "warnings={:?}", app.warnings);
        assert!(app.warnings.is_empty(), "warnings={:?}", app.warnings);
    }
}
