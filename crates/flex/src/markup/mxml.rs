//! MXML document builder: maps `<mx:*>` tags and attributes onto Rust MX components.

use super::css::parse_css_into;
use super::xml::{parse_xml, XmlNode};
use std::collections::HashMap;
use crate::core::{
    BoxDirection, Color, HAlign, NodeId, StyleValue, UiRoot, VAlign,
};
use crate::mx::containers::{ApplicationControlBar, Canvas, FlexBox, FormItem, HBox, Panel, Tile, TitleWindow, VBox, ViewStack};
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
    "headerHeight",
    "showCloseButton",
    "icon",
    "borderStyle",
    "borderColor",
    "horizontalScrollPolicy",
    "verticalScrollPolicy",
    "horizontalAlign",
    "verticalAlign",
];

/// Spark（Flex 4）标签本地名 → 类名（`s:` / `spark:` 前缀）。
fn map_spark_tag(local: &str) -> Option<String> {
    let class = match local {
        "Group" | "HGroup" | "VGroup" | "SkinnableContainer" | "SkinnableDataContainer"
        | "BorderContainer" | "Panel" | "TitleWindow" | "NavigatorContent" | "DataGroup"
        | "TileGroup" | "Form" | "FormItem" | "FormHeading" | "Application" | "Scroller"
        | "ButtonBar" | "Label" | "RichText" | "RichEditableText" | "TextInput" | "TextArea"
        | "Button" | "ToggleButton" | "ButtonBarButton" | "CheckBox" | "RadioButton"
        | "CalloutButton" | "NumericStepper" | "Spinner" | "List" | "DropDownList"
        | "ComboBox" | "HSlider" | "VSlider" => format!("spark.components.{local}"),
        "Rect" | "Ellipse" | "Line" | "Path" | "Graphic" => {
            format!("spark.primitives.{local}")
        }
        "BasicLayout" | "VerticalLayout" | "HorizontalLayout" | "TileLayout" | "FormLayout"
        | "ConstraintLayout" => format!("spark.layouts.{local}"),
        "Fade" | "Move" | "Move3D" | "Resize" | "Scale" | "Scale3D" | "Rotate" | "Rotate3D"
        | "Wipe" | "CrossFade" | "Animate" | "AnimateColor" | "AnimateProperty" | "SetAction"
        | "AddAction" | "RemoveAction" | "Parallel" | "Sequence" => {
            format!("spark.effects.{local}")
        }
        _ => return None,
    };
    Some(class)
}

fn parse_hex_color(s: &str) -> Option<u32> {
    let t = s.trim().trim_start_matches('#').trim_start_matches("0x");
    if t.is_empty() {
        return None;
    }
    let v = u32::from_str_radix(t, 16).ok()?;
    if t.len() <= 6 {
        Some(0xFF00_0000 | v)
    } else {
        Some(v)
    }
}

fn map_tag(tag: &str) -> Option<String> {
    let local = tag.rsplit(':').next().unwrap_or(tag);
    let prefix = tag.split_once(':').map(|(p, _)| p).unwrap_or("mx");
    if let Some(entry) = super::catalog::find_exact(tag) {
        return Some(entry.class_name.to_string());
    }
    if !tag.contains(':') {
        match local {
            "CanvasButtonAccordionHeader" => return Some("flexlib.controls.CanvasButtonAccordionHeader".into()),
            "ImageMap" => return Some("flexlib.controls.ImageMap".into()),
            _ => {}
        }
    }
    match (prefix, local) {
        ("s", local) | ("spark", local) => return map_spark_tag(local),
        ("mx", "Application") => Some("mx.core.Application".into()),
        ("mx", "UIComponent") => Some("mx.core.UIComponent".into()),
        ("mx", "Container") => Some("mx.core.Container".into()),
        ("mx", "ControlBar") => Some("mx.containers.ControlBar".into()),
        ("mx", "ApplicationControlBar") => Some("mx.containers.ApplicationControlBar".into()),
        ("mx", "LineChart") => Some("mx.charts.LineChart".into()),
        ("mx", "ColumnChart") => Some("mx.charts.ColumnChart".into()),
        ("mx", "PieChart") => Some("mx.charts.PieChart".into()),
        ("mx", "CartesianChart") => Some("mx.charts.CartesianChart".into()),
        ("flexlib", "TreeGridColumn") => Some("flexlib.controls.TreeGridColumn".into()),
        ("flexlib", "SuperTabBar") => Some("flexlib.controls.SuperTabBar".into()),
        ("flexlib", "SuperTab") => Some("flexlib.containers.SuperTab".into()),
        ("flexlib", "HorizontalAxisDataSelector") => Some("flexlib.charts.HorizontalAxisDataSelector".into()),
        ("iconloader", "IconLoader") => Some("flexlib.controls.IconLoader".into()),
        ("ui", _) | ("ac", _) | ("local", _) => Some("mx.core.UIComponent".into()),
        ("flexlib", "ScheduleViewer") => Some("flexlib.scheduling.ScheduleViewer".into()),
        ("flexlib", "Timeline") => Some("flexlib.scheduling.Timeline".into()),
        ("flexlib", "SimpleScheduleEntry") => Some("flexlib.scheduling.scheduleClasses.SimpleScheduleEntry".into()),

        ("flexlib", "ImageMap") => Some("flexlib.controls.ImageMap".into()),
        ("flexlib", "AdvancedForm") => Some("flexlib.containers.AdvancedForm".into()),
        ("flexlib", "VerticalMenuBar") => Some("flexlib.controls.VerticalMenuBar".into()),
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
        ("flexlib", "AccordionHeader") => Some("flexlib.controls.AccordionHeader".into()),
        ("flexlib", "CanvasButtonAccordionHeader") => Some("flexlib.controls.CanvasButtonAccordionHeader".into()),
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
    matches!(local, "Rust" | "Script" | "Style" | "Metadata" | "Declarations")
}

fn is_inline_decl(tag: &str) -> bool {
    let local = tag.rsplit(':').next().unwrap_or(tag);
    matches!(
        local,
        "String" | "Number" | "int" | "uint" | "Boolean" | "Object" | "Array" | "ArrayCollection"
            | "XML" | "XMLList" | "dataProvider" | "columns" | "source" | "items" | "fill" | "htmlText" | "area" | "map" | "series" | "LineSeries" | "ColumnSeries" | "PieSeries" | "horizontalAxis" | "verticalAxis" | "horizontalAxisRenderers" | "verticalAxisRenderers" | "AxisRenderer" | "CategoryAxis" | "LinearAxis" | "DateTimeAxis" | "annotationElements" | "backgroundElements" | "calloutStroke" | "radialStroke" | "stroke" | "GridLines" | "verticalStroke" | "horizontalFill" | "horizontalAlternateFill"
            | "filters" | "states" | "transitions" | "effect" | "effectStart" | "effectEnd"
            | "layout" | "Move" | "Fade" | "Resize" | "Parallel" | "Tween" | "WipeDown" | "SolidColor"
            | "Stroke" | "DataGridColumn" | "TreeGridColumn" | "Validator"
            | "DateFormatter" | "request" | "operation" | "arguments" | "Rust" | "Script" | "Style" | "Metadata" | "Declarations"
    )
}

fn collect_meta(node: &XmlNode, scripts: &mut String, styles_css: &mut String) {
    let local = node.local_name();
    if local == "Rust" || local == "Script" {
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

fn trim_list(v: &str) -> &str {
    let t = v.trim();
    let t = t.strip_prefix('[').unwrap_or(t);
    t.strip_suffix(']').unwrap_or(t).trim()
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


fn chart_cells(node: &XmlNode) -> Vec<String> {
    let mut cells = Vec::new();
    for c in &node.children {
        let v = c
            .attr("value")
            .or_else(|| c.attr("label"))
            .map(|s| s.to_string())
            .unwrap_or_else(|| c.text.trim().to_string());
        if !v.is_empty() {
            cells.push(v);
        }
    }
    if cells.is_empty() {
        if let Some(v) = node.attr("value").or_else(|| node.attr("label")) {
            if !v.trim().is_empty() {
                cells.push(v.trim().to_string());
            }
        }
    }
    if cells.is_empty() && !node.text.trim().is_empty() {
        cells.push(node.text.trim().to_string());
    }
    cells
}

fn collect_chart_rows(xml: &XmlNode, data_provider: Option<&str>, vars: &HashMap<String, String>) -> Vec<Vec<String>> {
    // 1) <mx:dataProvider><mx:Object>...</mx:Object>...</mx:dataProvider>
    if let Some(dp) = xml.children.iter().find(|c| c.local_name() == "dataProvider") {
        let mut rows = Vec::new();
        for item in &dp.children {
            let cells = chart_cells(item);
            if !cells.is_empty() {
                rows.push(cells);
            }
        }
        if !rows.is_empty() {
            return rows;
        }
    }
    // 2) dataProvider="[10,20,30]" / "{arr}" / 变量
    if let Some(dp) = data_provider {
        let mut t = resolve_value(dp, vars);
        t = t.trim().to_string();
        if t.starts_with('{') && t.ends_with('}') {
            let key = t[1..t.len() - 1].trim().to_string();
            if let Some(v) = vars.get(&key) {
                t = v.clone();
            }
        }
        if t.starts_with('[') && t.ends_with(']') {
            let inner = t.trim_start_matches('[').trim_end_matches(']');
            let mut rows = Vec::new();
            for item in inner.split(',') {
                let cell = item.trim().trim_matches(|ch| ch == '\'' || ch == '"').to_string();
                if !cell.is_empty() {
                    rows.push(vec![cell]);
                }
            }
            if !rows.is_empty() {
                return rows;
            }
        }
        // 纯变量/CSV：按逗号切分为单列行
        let items: Vec<Vec<String>> = t
            .split(',')
            .map(|x| x.trim().trim_matches(|ch| ch == '\'' || ch == '"').to_string())
            .filter(|x| !x.is_empty())
            .map(|x| vec![x])
            .collect();
        if !items.is_empty() {
            return items;
        }
    }
    Vec::new()
}

fn collect_chart_series(xml: &XmlNode) -> Vec<crate::mx::controls::ChartSeriesSpec> {
    let mut specs = Vec::new();
    let mut visit = |node: &XmlNode| {
        let local = node.local_name();
        if local.ends_with("Series") || local == "series" {
            if local == "series" {
                return;
            }
            let field = node
                .attr("yField")
                .or_else(|| node.attr("field"))
                .or_else(|| node.attr("xField"))
                .unwrap_or("")
                .to_string();
            let name = node
                .attr("name")
                .or_else(|| node.attr("yField"))
                .or_else(|| node.attr("field"))
                .unwrap_or("Series")
                .to_string();
            let color = node.attr("color").and_then(Color::parse).map(|c| c.to_argb() & 0x00FF_FFFF);
            specs.push(crate::mx::controls::ChartSeriesSpec { name, field, color });
        }
    };
    for child in &xml.children {
        if child.local_name() == "series" {
            for s in &child.children {
                visit(s);
            }
        } else if child.local_name().ends_with("Series") {
            visit(child);
        }
    }
    specs
}

fn apply_slider_props(base: &mut crate::flexlib::SliderBase, xml: &XmlNode, vars: &HashMap<String, String>) {
    let get = |name: &str| xml.attr(name).map(|v| resolve_value(v, vars));
    if let Some(v) = get("minimum").and_then(|v| v.parse::<f32>().ok()) { base.minimum = v; }
    if let Some(v) = get("maximum").and_then(|v| v.parse::<f32>().ok()) { base.maximum = v; }
    if let Some(v) = get("value").and_then(|v| v.parse::<f32>().ok()) { base.value = v; }
    if let Some(v) = get("snapInterval").and_then(|v| v.parse::<f32>().ok()) { base.snap_interval = v; }
    if let Some(v) = get("enabled") { base.enabled = v != "false"; }
}



/// 解析 `<mx:states>` / `<s:states>` 下的状态与覆盖。
fn collect_states(xml: &XmlNode) -> Vec<crate::mx::states::State> {
    let mut out = Vec::new();
    for container in xml
        .children
        .iter()
        .filter(|c| c.local_name() == "states")
    {
        for st in &container.children {
            let name = st.attr("name").unwrap_or("default");
            let mut state = crate::mx::states::State::new(name);
            if let Some(b) = st.attr("basedOn") {
                state.based_on = Some(b.to_string());
            }
            for ov in &st.children {
                let target = ov.attr("target").map(|s| s.to_string());
                let name_attr = ov.attr("name").unwrap_or("").to_string();
                let value = ov.attr("value").unwrap_or("").to_string();
                let kind = match ov.local_name() {
                    "SetProperty" => crate::mx::states::OverrideKind::SetProperty {
                        name: name_attr,
                        value,
                    },
                    "SetStyle" => crate::mx::states::OverrideKind::SetStyle {
                        name: name_attr,
                        value,
                    },
                    "SetEventHandler" => crate::mx::states::OverrideKind::SetEventHandler {
                        name: name_attr,
                        handler: ov.attr("handler").unwrap_or("").to_string(),
                    },
                    "AddChild" => crate::mx::states::OverrideKind::AddChild {
                        position: ov.attr("position").and_then(|v| v.parse::<usize>().ok()),
                        relative_to: ov.attr("relativeTo").map(|s| s.to_string()),
                    },
                    "RemoveChild" => crate::mx::states::OverrideKind::RemoveChild,
                    "AddItems" => crate::mx::states::OverrideKind::AddItems {
                        items: ov
                            .children
                            .iter()
                            .map(|c| c.attr("value").or_else(|| c.attr("label")).unwrap_or(c.text.trim()).to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    },
                    "RemoveItems" => crate::mx::states::OverrideKind::RemoveItems {
                        items: ov
                            .children
                            .iter()
                            .map(|c| c.attr("value").or_else(|| c.attr("label")).unwrap_or(c.text.trim()).to_string())
                            .filter(|s| !s.is_empty())
                            .collect(),
                    },
                    _ => continue,
                };
                let mut o = crate::mx::states::StateOverride::new(kind);
                if let Some(t) = target {
                    o.target_name = Some(t);
                }
                state.overrides.push(o);
            }
            out.push(state);
        }
    }
    out
}

fn apply_state_props(
    states: &mut crate::mx::states::StateHost,
    xml: &XmlNode,
    attrs: &[(String, String)],
) {
    let defs = collect_states(xml);
    for st in defs {
        states.list.add_state(st);
    }
    if let Some(cs) = attrs
        .iter()
        .find(|(k, _)| k == "currentState")
        .map(|(_, v)| v.as_str())
    {
        states.set_state(cs);
    }
}

/// 新增 MX 组件（v3 批次）的 MXML 属性映射。
fn apply_mx_new_props(
    any: &mut dyn std::any::Any,
    xml: &XmlNode,
    attrs: &[(String, String)],
    vars: &HashMap<String, String>,
) {
    let get = |name: &str| -> Option<&str> {
        attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    };
    apply_states_to_host(any, xml, attrs);
    if let Some(sl) = any.downcast_mut::<crate::mx::controls::Slider>() {
        if let Some(v) = get("minimum").and_then(|v| v.parse::<f32>().ok()) {
            sl.minimum = v;
        }
        if let Some(v) = get("maximum").and_then(|v| v.parse::<f32>().ok()) {
            sl.maximum = v;
        }
        if let Some(v) = get("value").and_then(|v| v.parse::<f32>().ok()) {
            sl.value = v;
        }
        if let Some(v) = get("snapInterval").and_then(|v| v.parse::<f32>().ok()) {
            sl.snap_interval = v;
        }
        if let Some(v) = get("tickInterval").and_then(|v| v.parse::<f32>().ok()) {
            sl.tick_interval = v;
        }
        if let Some(v) = get("labels") {
            sl.labels = v
                .split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect();
        }
    }
    if let Some(pb) = any.downcast_mut::<crate::mx::controls::ProgressBar>() {
        if let Some(v) = get("minimum").and_then(|v| v.parse::<f32>().ok()) {
            pb.minimum = v;
        }
        if let Some(v) = get("maximum").and_then(|v| v.parse::<f32>().ok()) {
            pb.maximum = v;
        }
        if let Some(v) = get("value").and_then(|v| v.parse::<f32>().ok()) {
            pb.value = v;
        }
        if let Some(v) = get("indeterminate") {
            pb.indeterminate = v == "true";
            pb.mode = if pb.indeterminate {
                crate::mx::controls::ProgressBarMode::Manual
            } else {
                crate::mx::controls::ProgressBarMode::Event
            };
        }
        if let Some(v) = get("label") {
            pb.label = Some(v.to_string());
        }
        if let Some(v) = get("mode") {
            pb.mode = match v {
                "poll" => crate::mx::controls::ProgressBarMode::Poll,
                "manual" => crate::mx::controls::ProgressBarMode::Manual,
                _ => crate::mx::controls::ProgressBarMode::Event,
            };
        }
        if let Some(v) = get("labelPlacement") {
            pb.label_placement = match v {
                "top" => crate::mx::controls::ProgressLabelPlacement::Top,
                "center" => crate::mx::controls::ProgressLabelPlacement::Center,
                "left" => crate::mx::controls::ProgressLabelPlacement::Left,
                "right" => crate::mx::controls::ProgressLabelPlacement::Right,
                _ => crate::mx::controls::ProgressLabelPlacement::Bottom,
            };
        }
    }
    if let Some(bb) = any.downcast_mut::<crate::mx::controls::ButtonBar>() {
        let items = collect_menu_items(xml, get("dataProvider"), vars);
        if !items.is_empty() {
            bb.items = items;
        }
        if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) {
            bb.selected_index = Some(i);
        }
        if let Some(v) = get("toggleOnClick") {
            bb.toggle_on_click = v == "true";
        }
    }
    if let Some(lb) = any.downcast_mut::<crate::mx::controls::LinkButton>() {
        if let Some(l) = get("label") {
            lb.label = l.to_string();
        }
        if let Some(h) = get("href") {
            lb.href = h.to_string();
        }
        if let Some(t) = get("target") {
            lb.target = t.to_string();
        }
    }
    if let Some(rule) = any.downcast_mut::<crate::mx::controls::HRule>() {
        if let Some(w) = get("strokeWidth").and_then(|v| v.parse::<f32>().ok()) {
            rule.stroke_width = w;
        }
        if let Some(c) = get("strokeColor").and_then(Color::parse) {
            rule.stroke_color = c.0;
        }
        if let Some(c) = get("shadowColor").and_then(Color::parse) {
            rule.shadow_color = Some(c.0);
        }
    }
    if let Some(tree) = any.downcast_mut::<crate::mx::controls::Tree>() {
        let labels = collect_menu_items(xml, get("dataProvider"), vars);
        if !labels.is_empty() {
            tree.items = labels
                .into_iter()
                .map(|l| crate::mx::controls::TreeItem::new(l))
                .collect();
        }
        if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) {
            tree.selected_index = Some(i);
        }
        if let Some(v) = get("rowHeight").and_then(|v| v.parse::<f32>().ok()) {
            tree.row_height = v;
        }
        if let Some(v) = get("showRoot") {
            tree.show_root = v == "true";
        }
    }
    if let Some(tl) = any.downcast_mut::<crate::mx::controls::TileList>() {
        let items = collect_menu_items(xml, get("dataProvider"), vars);
        if !items.is_empty() {
            tl.items = items;
        }
        if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) {
            tl.selected_index = Some(i);
        }
        if let Some(v) = get("columnWidth").and_then(|v| v.parse::<f32>().ok()) {
            tl.column_width = v;
        }
        if let Some(v) = get("rowHeight").and_then(|v| v.parse::<f32>().ok()) {
            tl.row_height = v;
        }
        if let Some(v) = get("direction") {
            tl.direction = if v == "vertical" {
                crate::mx::controls::TileDirection::Vertical
            } else {
                crate::mx::controls::TileDirection::Horizontal
            };
        }
    }
    if let Some(dc) = any.downcast_mut::<crate::mx::controls::DateChooser>() {
        if let Some(d) = get("selectedDate").and_then(crate::mx::controls::CalendarDate::parse) {
            dc.selected_date = Some(d);
        }
        if let Some(m) = get("displayedMonth").and_then(|v| v.parse::<usize>().ok()) {
            dc.displayed_month = m.min(11);
        }
        if let Some(y) = get("displayedYear").and_then(|v| v.parse::<i32>().ok()) {
            dc.displayed_year = y;
        }
    }
    if let Some(df) = any.downcast_mut::<crate::mx::controls::DateField>() {
        if let Some(d) = get("selectedDate").and_then(crate::mx::controls::CalendarDate::parse) {
            df.selected_date = Some(d);
        }
        if let Some(t) = get("text") {
            df.text = t.to_string();
        }
        if let Some(f) = get("formatString") {
            df.format_string = f.to_string();
        }
        if let Some(v) = get("editable") {
            df.editable = v == "true";
        }
    }
    if let Some(rte) = any.downcast_mut::<crate::mx::controls::RichTextEditor>() {
        if let Some(t) = get("text").or_else(|| get("htmlText")) {
            rte.set_html_text(t);
        }
        if let Some(v) = get("showControlBar") {
            rte.show_control_bar = v == "true";
        }
        if let Some(v) = get("showToolTips") {
            rte.show_tool_tips = v == "true";
        }
    }
    if let Some(ld) = any.downcast_mut::<crate::mx::controls::SWFLoader>() {
        if let Some(s) = get("source") {
            ld.source = s.to_string();
        }
        if let Some(v) = get("autoLoad") {
            ld.auto_load = v == "true";
        }
        if let Some(v) = get("scaleContent") {
            ld.scale_content = v == "true";
        }
        if let Some(v) = get("maintainAspectRatio") {
            ld.maintain_aspect_ratio = v == "true";
        }
    }
    if let Some(vd) = any.downcast_mut::<crate::mx::controls::VideoDisplay>() {
        if let Some(s) = get("source") {
            vd.source = s.to_string();
        }
        if let Some(v) = get("autoPlay") {
            vd.auto_play = v == "true";
        }
        if let Some(v) = get("volume").and_then(|v| v.parse::<f64>().ok()) {
            vd.volume = v.clamp(0.0, 1.0);
        }
    }
    if let Some(mb) = any.downcast_mut::<crate::mx::controls::MenuBar>() {
        let labels: Vec<String> = xml
            .children
            .iter()
            .filter(|c| !is_meta_tag(&c.name) && !is_inline_decl(&c.name))
            .filter_map(|c| c.attr("label").or_else(|| c.attr("dataProvider")))
            .map(|s| s.to_string())
            .chain(collect_menu_items(xml, get("dataProvider"), vars))
            .collect();
        if !labels.is_empty() {
            mb.labels = labels.clone();
            mb.menus = labels
                .iter()
                .map(|l| {
                    vec![
                        crate::mx::controls::MenuItem::new(format!("{l} Item")),
                        crate::mx::controls::MenuItem::separator(),
                    ]
                })
                .collect();
        }
    }
    if let Some(acc) = any.downcast_mut::<crate::mx::containers::Accordion>() {
        if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) {
            acc.select(i);
        }
        if let Some(h) = get("headerHeight").and_then(|v| v.parse::<f32>().ok()) {
            acc.header_height = h;
        }
        if acc.labels.is_empty() {
            let labels: Vec<String> = xml
                .children
                .iter()
                .filter(|c| !is_meta_tag(&c.name) && !is_inline_decl(&c.name))
                .map(|c| c.attr("label").or_else(|| c.attr("title")).unwrap_or("").to_string())
                .collect();
            if !labels.is_empty() {
                acc.labels = labels;
            }
        }
    }
    if let Some(tn) = any.downcast_mut::<crate::mx::containers::TabNavigator>() {
        if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) {
            tn.select(i);
        }
        if let Some(h) = get("tabHeight").and_then(|v| v.parse::<f32>().ok()) {
            tn.tab_height = h;
        }
        if tn.tabs.is_empty() {
            let labels: Vec<String> = xml
                .children
                .iter()
                .filter(|c| !is_meta_tag(&c.name) && !is_inline_decl(&c.name))
                .map(|c| c.attr("label").or_else(|| c.attr("title")).unwrap_or("").to_string())
                .collect();
            if !labels.is_empty() {
                tn.tabs = labels;
            }
        }
    }
    if let Some(db) = any.downcast_mut::<crate::mx::containers::DividedBox>() {
        if let Some(v) = get("dividerThickness").and_then(|v| v.parse::<f32>().ok()) {
            db.divider_thickness = v;
        }
        if let Some(v) = get("liveDragging") {
            db.live_dragging = v == "true";
        }
    }
    if let Some(grid) = any.downcast_mut::<crate::mx::containers::Grid>() {
        if let Some(v) = get("horizontalGap").and_then(|v| v.parse::<f32>().ok()) {
            grid.horizontal_gap = v;
        }
        if let Some(v) = get("verticalGap").and_then(|v| v.parse::<f32>().ok()) {
            grid.vertical_gap = v;
        }
    }
    if let Some(rep) = any.downcast_mut::<crate::mx::core::Repeater>() {
        let items = collect_menu_items(xml, get("dataProvider"), vars);
        if !items.is_empty() {
            rep.data = items;
        }
        if let Some(c) = get("count").and_then(|v| v.parse::<usize>().ok()) {
            rep.count = Some(c);
        }
        if let Some(i) = get("startingIndex").and_then(|v| v.parse::<usize>().ok()) {
            rep.starting_index = i;
        }
        if let Some(v) = get("recycleChildren") {
            rep.recycle_children = v == "true";
        }
    }
    if let Some(sc) = any.downcast_mut::<crate::mx::core::ScrollControlBase>() {
        if let Some(v) = get("horizontalScrollPolicy") {
            sc.horizontal_scroll_policy = match v {
                "on" => crate::core::ScrollPolicy::On,
                "auto" => crate::core::ScrollPolicy::Auto,
                _ => crate::core::ScrollPolicy::Off,
            };
        }
        if let Some(v) = get("verticalScrollPolicy") {
            sc.vertical_scroll_policy = match v {
                "on" => crate::core::ScrollPolicy::On,
                "auto" => crate::core::ScrollPolicy::Auto,
                _ => crate::core::ScrollPolicy::Off,
            };
        }
        if let Some(v) = get("liveScrolling") {
            sc.live_scrolling = v == "true";
        }
    }
    if let Some(rb) = any.downcast_mut::<crate::mx::controls::RadioButton>() {
        if let Some(g) = get("groupName") {
            rb.group_name = g.to_string();
        }
        if let Some(v) = get("value") {
            rb.value = v.to_string();
        }
    }
    if let Some(fh) = any.downcast_mut::<crate::mx::containers::FormHeading>() {
        if let Some(l) = get("label") {
            fh.label = l.to_string();
        }
    }
    if let Some(fi) = any.downcast_mut::<crate::mx::containers::FormItem>() {
        if let Some(l) = get("label") {
            fi.label = l.to_string();
        }
    }
    if let Some(ml) = any.downcast_mut::<crate::mx::modules::ModuleLoader>() {
        if let Some(u) = get("url") {
            ml.url = u.to_string();
        }
        if let Some(v) = get("loadForCompatibility") {
            ml.load_for_compatibility = v == "true";
        }
        if let Some(v) = get("trustContent") {
            ml.trust_content = v == "true";
        }
    }
    if let Some(http) = any.downcast_mut::<crate::mx::rpc::HTTPService>() {
        if let Some(i) = get("id") {
            http.id = i.to_string();
        }
        if let Some(u) = get("url") {
            http.url = u.to_string();
        }
        if let Some(m) = get("method") {
            http.method = crate::mx::rpc::HttpMethod::parse(m);
        }
        if let Some(f) = get("resultFormat") {
            http.result_format = f.to_string();
        }
        if let Some(v) = get("useProxy") {
            http.use_proxy = v == "true";
        }
        if let Some(v) = get("showBusyCursor") {
            http.show_busy_cursor = v == "true";
        }
        if let Some(c) = get("concurrency") {
            http.concurrency = c.to_string();
        }
        for c in &xml.children {
            if c.local_name() == "request" {
                for p in &c.children {
                    if let (Some(k), Some(v)) = (p.attr("name"), p.attr("value")) {
                        http.parameters.push((k.to_string(), v.to_string()));
                    }
                }
            }
        }
    }
    if let Some(ws) = any.downcast_mut::<crate::mx::rpc::WebService>() {
        if let Some(w) = get("wsdl") {
            ws.wsdl = w.to_string();
        }
        if let Some(d) = get("destination") {
            ws.destination = d.to_string();
        }
        for c in &xml.children {
            if let Some(op) = c.attr("name").or_else(|| c.attr("operation")) {
                ws.add_operation(op.to_string());
            }
        }
    }
    if let Some(ro) = any.downcast_mut::<crate::mx::rpc::RemoteObject>() {
        if let Some(d) = get("destination") {
            ro.destination = d.to_string();
        }
        if let Some(s) = get("source") {
            ro.source = s.to_string();
        }
    }
    if let Some(pb) = any.downcast_mut::<crate::mx::preloaders::DownloadProgressBar>() {
        if let Some(v) = get("visible") {
            pb.visible = v == "true";
        }
    }
}

/// 状态宿主的 MXML 属性映射（Application / Container 共用）。
fn apply_states_to_host(any: &mut dyn std::any::Any, xml: &XmlNode, attrs: &[(String, String)]) {
    if let Some(app) = any.downcast_mut::<crate::mx::core::Application>() {
        apply_state_props(&mut app.states, xml, attrs);
    }
    if let Some(c) = any.downcast_mut::<crate::mx::core::Container>() {
        apply_state_props(&mut c.states, xml, attrs);
    }
}

/// Spark 组件属性映射（`s:` 标签）。
fn apply_spark_props(
    any: &mut dyn std::any::Any,
    xml: &XmlNode,
    attrs: &[(String, String)],
    vars: &HashMap<String, String>,
) {
    let get = |name: &str| -> Option<&str> {
        attrs.iter().find(|(k, _)| k == name).map(|(_, v)| v.as_str())
    };
    if let Some(c) = any.downcast_mut::<crate::spark::SparkContainer>() {
        if let Some(v) = get("title").or_else(|| get("label")) {
            c.title = v.to_string();
        }
        if let Some(v) = get("gap").and_then(parse_number) {
            c.layout.gap = v;
            c.layout.h_gap = v;
            c.layout.v_gap = v;
        }
        if let Some(v) = get("horizontalGap").and_then(parse_number) {
            c.layout.h_gap = v;
        }
        if let Some(v) = get("verticalGap").and_then(parse_number) {
            c.layout.v_gap = v;
        }
        for (attr, field) in [
            ("paddingLeft", 0usize),
            ("paddingTop", 1),
            ("paddingRight", 2),
            ("paddingBottom", 3),
        ] {
            if let Some(v) = get(attr).and_then(parse_number) {
                match field {
                    0 => c.layout.padding.left = v,
                    1 => c.layout.padding.top = v,
                    2 => c.layout.padding.right = v,
                    _ => c.layout.padding.bottom = v,
                }
            }
        }
        if let Some(v) = get("backgroundColor").and_then(parse_hex_color) {
            c.background_color = Some(v);
        }
        if let Some(v) = get("cornerRadius").and_then(parse_number) {
            c.corner_radius = v;
        }
        // `<s:layout><s:VerticalLayout .../></s:layout>`
        if let Some(layout_node) = xml.children.iter().find(|n| n.local_name() == "layout") {
            if let Some(child) = layout_node.children.iter().find(|n| !n.name.is_empty()) {
                let local = child.local_name();
                c.layout.kind = match local {
                    "VerticalLayout" => crate::spark::LayoutKind::Vertical,
                    "HorizontalLayout" => crate::spark::LayoutKind::Horizontal,
                    "TileLayout" => crate::spark::LayoutKind::Tile,
                    "FormLayout" => crate::spark::LayoutKind::Form,
                    "ConstraintLayout" => crate::spark::LayoutKind::Constraint,
                    "BasicLayout" => crate::spark::LayoutKind::Basic,
                    _ => c.layout.kind,
                };
                if let Some(v) = child.attr("gap").and_then(parse_number) {
                    c.layout.gap = v;
                    c.layout.h_gap = v;
                    c.layout.v_gap = v;
                }
                if let Some(v) = child.attr("horizontalGap").and_then(parse_number) {
                    c.layout.h_gap = v;
                }
                if let Some(v) = child.attr("verticalGap").and_then(parse_number) {
                    c.layout.v_gap = v;
                }
                if let Some(v) = child.attr("requestedColumnCount").and_then(parse_number) {
                    c.layout.requested_column_count = v.max(0.0) as usize;
                    c.layout.columns = c.layout.requested_column_count;
                }
                if let Some(v) = child.attr("columnWidth").and_then(parse_number) {
                    c.layout.column_width = v;
                }
                if let Some(v) = child.attr("rowHeight").and_then(parse_number) {
                    c.layout.row_height = v;
                }
                if let Some(v) = child.attr("horizontalAlign") {
                    c.layout.h_align = crate::core::HAlign::parse(v);
                }
                if let Some(v) = child.attr("verticalAlign") {
                    c.layout.v_align = crate::core::VAlign::parse(v);
                }
                if let Some(v) = child.attr("orientation") {
                    c.layout.orientation = if v == "columns" {
                        crate::spark::TileOrientation::Columns
                    } else {
                        crate::spark::TileOrientation::Rows
                    };
                }
                for (attr, field) in [
                    ("paddingLeft", 0usize),
                    ("paddingTop", 1),
                    ("paddingRight", 2),
                    ("paddingBottom", 3),
                ] {
                    if let Some(v) = child.attr(attr).and_then(parse_number) {
                        match field {
                            0 => c.layout.padding.left = v,
                            1 => c.layout.padding.top = v,
                            2 => c.layout.padding.right = v,
                            _ => c.layout.padding.bottom = v,
                        }
                    }
                }
            }
        }
    }
    if let Some(t) = any.downcast_mut::<crate::spark::SparkText>() {
        if let Some(v) = get("text") {
            t.text = v.to_string();
        }
        if let Some(v) = get("prompt") {
            t.prompt = v.to_string();
        }
        if let Some(v) = get("fontSize").and_then(parse_number) {
            t.font_size = v;
        }
        if let Some(v) = get("color").and_then(parse_hex_color) {
            t.color = v;
        }
    }
    if let Some(b) = any.downcast_mut::<crate::spark::SparkButton>() {
        if let Some(v) = get("label") {
            b.label = v.to_string();
        }
        if let Some(v) = get("selected") {
            b.selected = v == "true";
        }
        if let Some(v) = get("enabled") {
            b.enabled = v != "false";
        }
        if let Some(v) = get("groupName") {
            b.group_name = v.to_string();
        }
        if let Some(v) = get("value") {
            b.value = v.to_string();
        }
    }
    if let Some(n) = any.downcast_mut::<crate::spark::SparkNumericStepper>() {
        if let Some(v) = get("minimum").and_then(|v| v.parse::<f64>().ok()) {
            n.minimum = v;
        }
        if let Some(v) = get("maximum").and_then(|v| v.parse::<f64>().ok()) {
            n.maximum = v;
        }
        if let Some(v) = get("stepSize").and_then(|v| v.parse::<f64>().ok()) {
            n.step_size = v;
        }
        if let Some(v) = get("value").and_then(|v| v.parse::<f64>().ok()) {
            n.value = v.clamp(n.minimum, n.maximum);
        }
        if let Some(v) = get("enabled") {
            n.enabled = v != "false";
        }
    }
    if let Some(l) = any.downcast_mut::<crate::spark::SparkList>() {
        let items = collect_menu_items(xml, get("dataProvider"), vars);
        if !items.is_empty() {
            l.items = items;
        } else if let Some(v) = get("items") {
            l.items = v
                .split(',')
                .map(|x| x.trim().to_string())
                .filter(|x| !x.is_empty())
                .collect();
        }
        if let Some(i) = get("selectedIndex").and_then(|v| v.parse::<usize>().ok()) {
            l.selected_index = if i < l.items.len() { Some(i) } else { None };
        }
        if let Some(v) = get("prompt") {
            l.prompt = v.to_string();
        }
        if let Some(v) = get("rowHeight").and_then(parse_number) {
            l.row_height = v;
        }
        if let Some(v) = get("enabled") {
            l.enabled = v != "false";
        }
    }
    if let Some(r) = any.downcast_mut::<crate::spark::Rect>() {
        if let Some(v) = get("width").and_then(parse_number) {
            r.width = v;
        }
        if let Some(v) = get("height").and_then(parse_number) {
            r.height = v;
        }
        if let Some(v) = get("radius").and_then(parse_number) {
            r.radius = v;
        }
        if let Some(v) = get("fill").and_then(parse_hex_color) {
            r.style.fill = Some(v);
        }
    }
    if let Some(e) = any.downcast_mut::<crate::spark::Ellipse>() {
        if let Some(v) = get("width").and_then(parse_number) {
            e.width = v;
        }
        if let Some(v) = get("height").and_then(parse_number) {
            e.height = v;
        }
        if let Some(v) = get("fill").and_then(parse_hex_color) {
            e.style.fill = Some(v);
        }
    }
    if let Some(l) = any.downcast_mut::<crate::spark::Line>() {
        if let Some(v) = get("xFrom").and_then(parse_number) {
            l.x_from = v;
        }
        if let Some(v) = get("yFrom").and_then(parse_number) {
            l.y_from = v;
        }
        if let Some(v) = get("xTo").and_then(parse_number) {
            l.x_to = v;
        }
        if let Some(v) = get("yTo").and_then(parse_number) {
            l.y_to = v;
        }
        if let Some(v) = get("stroke.color").or_else(|| get("strokeColor")).and_then(parse_hex_color) {
            l.stroke_color = v;
        }
        if let Some(v) = get("stroke.width").or_else(|| get("strokeWidth")).and_then(parse_number) {
            l.stroke_width = v;
        }
    }
    if let Some(p) = any.downcast_mut::<crate::spark::Path>() {
        if let Some(v) = get("data") {
            p.data = v.to_string();
        }
        if let Some(v) = get("fill").and_then(parse_hex_color) {
            p.style.fill = Some(v);
        }
    }
    if let Some(g) = any.downcast_mut::<crate::spark::Graphic>() {
        if let Some(v) = get("width").and_then(parse_number) {
            g.width = v;
        }
        if let Some(v) = get("height").and_then(parse_number) {
            g.height = v;
        }
    }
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
            if let Some(bar) = any.downcast_mut::<ApplicationControlBar>() {
                if let Some(d) = get("dock") { bar.dock = d != "false"; }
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
                let rows = collect_chart_rows(xml, get("dataProvider"), vars);
                if !rows.is_empty() { ch.rows = rows; }
                let specs = collect_chart_series(xml);
                if !specs.is_empty() { ch.series_specs = specs; }
            }
            apply_mx_new_props(any, xml, &attrs, vars);
            apply_spark_props(any, xml, &attrs, vars);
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
            "fillColors" => {
                let colors: Vec<f32> = trim_list(v)
                    .split(',')
                    .filter_map(|part| Color::parse(part.trim()))
                    .map(|c| (c.to_argb() & 0x00FF_FFFF) as f32)
                    .collect();
                if !colors.is_empty() {
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Numbers(colors));
                }
            }
            "fillAlphas" | "fillColorRatios" => {
                let nums: Vec<f32> = trim_list(v)
                    .split(',')
                    .filter_map(|part| parse_number(part.trim()))
                    .collect();
                if !nums.is_empty() {
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Numbers(nums));
                }
            }
            "borderColor" => {
                if let Some(c) = Color::parse(v) {
                    root.tree.node_mut(id).style_overrides.insert(k.clone(), StyleValue::Color(c));
                } else if let Some(n) = parse_number(v) {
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
    if let Some(elem_id) = xml.attr("id") {
        if !elem_id.trim().is_empty() {
            root.tree.node_mut(id).key = Some(elem_id.trim().to_string());
        }
    }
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
  <mx:Rust><![CDATA[ pub fn do_click() {} ]]></mx:Rust>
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
        assert!(app.script.contains("do_click"));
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
    fn application_control_bar_is_horizontal_with_gradient_fill() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="400" height="200" layout="vertical">
  <mx:ApplicationControlBar width="100%" height="34" fillAlphas="[1.0, 1.0]" fillColors="[#F3F8F9, #B5ECF1]" dock="false">
    <mx:Label text="A"/>
    <mx:Spacer width="100%"/>
    <mx:Button label="B" width="50"/>
  </mx:ApplicationControlBar>
</mx:Application>"##;
        let mut app = load_mxml(src, 400.0, 200.0).unwrap();
        app.root.validate();
        let bar_id = app
            .root
            .tree
            .ids()
            .into_iter()
            .find(|id| app.root.tree.node(*id).class_name == "mx.containers.ApplicationControlBar")
            .expect("ApplicationControlBar node");
        let bar = app
            .root
            .component(bar_id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<ApplicationControlBar>())
            .expect("ApplicationControlBar component");
        assert!(!bar.dock);
        match app.root.tree.node(bar_id).style_overrides.get("fillColors") {
            Some(StyleValue::Numbers(v)) => {
                assert_eq!(v.len(), 2);
                assert_eq!(v[0] as u32, 0xF3F8F9);
                assert_eq!(v[1] as u32, 0xB5ECF1);
            }
            other => panic!("fillColors not parsed: {other:?}"),
        }
        let kids = app.root.tree.node(bar_id).children.clone();
        let label = app.root.tree.node(kids[0]);
        let button = app.root.tree.node(kids[kids.len() - 1]);
        assert!(
            label.pos.1 >= 0.0 && label.pos.1 < 34.0 && button.pos.1 >= 0.0 && button.pos.1 < 34.0,
            "single row expected: label={:?}, button={:?}",
            label.pos,
            button.pos
        );
        assert!(button.pos.0 > 300.0, "spacer should push button right: x={}", button.pos.0);
        let rgba = paint_cpu_rgba(&app.root.tree, app.root_id, &CpuTarget::new(400, 200));
        let px = |x: usize, y: usize| {
            let i = (y * 400 + x) * 4;
            [rgba[i], rgba[i + 1], rgba[i + 2]]
        };
        let top = px(200, 2);
        let bottom = px(200, 31);
        assert!(
            top[0] > bottom[0] + 20 && top[1] > bottom[1] + 4,
            "expected vertical gradient: top={top:?} bottom={bottom:?}"
        );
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

    #[test]
    fn charts_parse_data_and_draw_series() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="300" height="200" layout="vertical">
  <mx:ColumnChart title="Sales" width="240" height="140">
    <mx:dataProvider>
      <mx:Object><mx:String>Jan</mx:String><mx:Number>10</mx:Number></mx:Object>
      <mx:Object><mx:String>Feb</mx:String><mx:Number>30</mx:Number></mx:Object>
      <mx:Object><mx:String>Mar</mx:String><mx:Number>20</mx:Number></mx:Object>
    </mx:dataProvider>
    <mx:series><mx:ColumnSeries yField="0" name="Qty"/></mx:series>
  </mx:ColumnChart>
  <mx:PieChart title="Share" width="240" height="140">
    <mx:dataProvider>
      <mx:Object><mx:String>A</mx:String><mx:Number>60</mx:Number></mx:Object>
      <mx:Object><mx:String>B</mx:String><mx:Number>40</mx:Number></mx:Object>
    </mx:dataProvider>
    <mx:series><mx:PieSeries field="0"/></mx:series>
  </mx:PieChart>
  <mx:LineChart width="240" height="140" dataProvider="[5,15,10]"/>
</mx:Application>"##;
        let mut app = load_mxml(src, 300.0, 400.0).unwrap();
        app.root.validate();
        let mut charts = Vec::new();
        for id in app.root.tree.ids() {
            if let Some(ch) = app.root.component(id).and_then(|c| c.as_any()).and_then(|a| a.downcast_ref::<Chart>()) {
                charts.push((ch.class, ch.rows.clone(), ch.series_specs.len(), id));
                assert!(app.root.tree.node(id).custom_draw.is_some(), "chart custom draw missing");
            }
        }
        assert_eq!(charts.len(), 3, "warnings={:?}", app.warnings);
        assert_eq!(charts[0].0, "mx.charts.ColumnChart");
        assert_eq!(charts[0].1.len(), 3);
        assert_eq!(charts[0].2, 1);
        assert_eq!(charts[1].0, "mx.charts.PieChart");
        assert_eq!(charts[1].1.len(), 2);
        assert_eq!(charts[2].0, "mx.charts.LineChart");
        assert_eq!(charts[2].1.len(), 3);
        let target = CpuTarget::new(300, 400);
        let rgba = paint_cpu_rgba(&app.root.tree, app.root_id, &target);
        let has_blue = rgba.chunks_exact(4).any(|p| p[2] > p[0].saturating_add(40) && p[2] > 140);
        let has_green = rgba.chunks_exact(4).any(|p| p[1] > p[0].saturating_add(30) && p[1] > 120);
        assert!(has_blue && has_green, "expected chart bar/pie series colors");
    }

    #[test]
    fn mxml_states_apply_overrides_on_application() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="300" height="200" currentState="detail">
  <mx:states>
    <mx:State name="detail">
      <mx:SetProperty target="btn" name="text" value="Details"/>
      <mx:SetProperty target="btn" name="width" value="150"/>
      <mx:RemoveChild target="note"/>
    </mx:State>
  </mx:states>
  <mx:Button id="btn" label="Open" width="80"/>
  <mx:Label id="note" text="note"/>
</mx:Application>"##;
        let mut app = load_mxml(src, 300.0, 200.0).unwrap();
        app.root.validate();
        let btn = app
            .root
            .tree
            .ids()
            .into_iter()
            .find(|id| app.root.tree.node(*id).key.as_deref() == Some("btn"))
            .expect("btn node");
        let note = app
            .root
            .tree
            .ids()
            .into_iter()
            .find(|id| app.root.tree.node(*id).key.as_deref() == Some("note"))
            .expect("note node");
        assert_eq!(app.root.tree.node(btn).text, "Details");
        assert_eq!(app.root.tree.node(btn).explicit.w, 150.0);
        assert!(!app.root.tree.node(note).visible);
        let root_comp = app
            .root
            .component(app.root_id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<crate::mx::Application>())
            .unwrap();
        assert_eq!(root_comp.current_state(), "detail");
        assert_eq!(root_comp.states.changes, 1);
    }

    #[test]
    fn mxml_rpc_and_module_loader_components() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="300" height="200">
  <mx:HTTPService id="svc" url="http://example.com/data" method="POST" resultFormat="text">
    <mx:request>
      <mx:String name="q" value="rust"/>
    </mx:request>
  </mx:HTTPService>
  <mx:WebService id="ws" wsdl="http://example.com/svc?wsdl" destination="svc"/>
  <mx:RemoteObject id="ro" destination="echo" source="com.example.Echo"/>
  <mx:ModuleLoader url="modules/App.swf"/>
</mx:Application>"##;
        let mut app = load_mxml(src, 300.0, 200.0).unwrap();
        app.root.validate();
        assert_eq!(app.root.tree.node(app.root_id).key.as_deref(), None);
        let mut http = 0;
        let mut ws = 0;
        let mut ro = 0;
        let mut ml = 0;
        for id in app.root.tree.ids() {
            let Some(any) = app.root.component(id).and_then(|c| c.as_any()) else { continue };
            if let Some(h) = any.downcast_ref::<crate::mx::rpc::HTTPService>() {
                http += 1;
                assert_eq!(h.url, "http://example.com/data");
                assert_eq!(h.method, crate::mx::rpc::HttpMethod::Post);
                assert_eq!(h.result_format, "text");
                assert_eq!(h.parameters, vec![("q".to_string(), "rust".to_string())]);
            }
            if let Some(w) = any.downcast_ref::<crate::mx::rpc::WebService>() {
                ws += 1;
                assert_eq!(w.wsdl, "http://example.com/svc?wsdl");
                assert_eq!(w.destination, "svc");
            }
            if let Some(r) = any.downcast_ref::<crate::mx::rpc::RemoteObject>() {
                ro += 1;
                assert_eq!(r.destination, "echo");
                assert_eq!(r.source, "com.example.Echo");
            }
            if let Some(m) = any.downcast_ref::<crate::mx::modules::ModuleLoader>() {
                ml += 1;
                assert_eq!(m.url, "modules/App.swf");
                assert_eq!(m.state, crate::mx::modules::ModuleState::Loading);
            }
        }
        assert_eq!((http, ws, ro, ml), (1, 1, 1, 1), "warnings={:?}", app.warnings);
    }

    #[test]
    fn mxml_spark_components_layout_and_props() {
        let src = r##"<s:Application xmlns:s="library://ns.adobe.com/flex/spark" xmlns:fx="http://ns.adobe.com/mxml/2009" width="400" height="300">
  <s:VGroup id="vg" gap="8" paddingLeft="4">
    <s:Label id="lbl" text="Hello"/>
    <s:Button id="btn" label="Click"/>
    <s:TextInput id="ti" prompt="Name"/>
    <s:CheckBox id="cb" label="Agree" selected="true"/>
    <s:List id="lst" selectedIndex="1">
      <s:dataProvider>
        <s:String>One</s:String>
        <s:String>Two</s:String>
        <s:String>Three</s:String>
      </s:dataProvider>
    </s:List>
    <s:NumericStepper id="ns" minimum="0" maximum="5" value="2" stepSize="1"/>
  </s:VGroup>
  <s:Panel id="pnl" title="Info">
    <s:layout>
      <s:VerticalLayout gap="2" paddingLeft="6"/>
    </s:layout>
    <s:Rect id="r" width="40" height="20" fill="#ff0000"/>
  </s:Panel>
</s:Application>"##;
        let mut app = load_mxml(src, 400.0, 300.0).unwrap();
        app.root.validate();
        assert!(app.warnings.is_empty(), "warnings={:?}", app.warnings);
        assert_eq!(app.root.tree.node(app.root_id).class_name, "spark.components.Application");
        let find_key = |key: &str| -> NodeId {
            app.root
                .tree
                .ids()
                .into_iter()
                .find(|id| app.root.tree.node(*id).key.as_deref() == Some(key))
                .unwrap_or_else(|| panic!("missing {key}"))
        };
        let vg = find_key("vg");
        let lbl = find_key("lbl");
        let btn = find_key("btn");
        let ti = find_key("ti");
        let cb = find_key("cb");
        let lst = find_key("lst");
        let ns = find_key("ns");
        let pnl = find_key("pnl");
        let r = find_key("r");
        assert_eq!(app.root.tree.node(vg).class_name, "spark.components.VGroup");
        {
            let c = app
                .root
                .component(vg)
                .unwrap()
                .as_any()
                .unwrap()
                .downcast_ref::<crate::spark::SparkContainer>()
                .unwrap();
            assert_eq!(c.layout.kind, crate::spark::LayoutKind::Vertical);
            assert_eq!(c.layout.gap, 8.0);
            assert_eq!(c.layout.padding.left, 4.0);
        }
        // 竖向排列：标签在前，按钮在其下方。
        let label_pos = app.root.tree.node(lbl).pos;
        let btn_pos = app.root.tree.node(btn).pos;
        assert!(label_pos.1 >= 0.0);
        assert!(btn_pos.1 > label_pos.1);
        assert_eq!(label_pos.0, 4.0);
        assert_eq!(app.root.tree.node(lbl).text, "Hello");
        assert_eq!(app.root.tree.node(btn).text, "Click");
        {
            let c = app
                .root
                .component(ti)
                .unwrap()
                .as_any()
                .unwrap()
                .downcast_ref::<crate::spark::SparkText>()
                .unwrap();
            assert_eq!(c.prompt, "Name");
            assert_eq!(app.root.tree.node(ti).text, "Name");
        }
        assert!(app.root.tree.node(cb).selected);
        {
            let c = app
                .root
                .component(lst)
                .unwrap()
                .as_any()
                .unwrap()
                .downcast_ref::<crate::spark::SparkList>()
                .unwrap();
            assert_eq!(c.items, vec!["One".to_string(), "Two".to_string(), "Three".to_string()]);
            assert_eq!(c.selected_index, Some(1));
        }
        {
            let c = app
                .root
                .component(ns)
                .unwrap()
                .as_any()
                .unwrap()
                .downcast_ref::<crate::spark::SparkNumericStepper>()
                .unwrap();
            assert_eq!(c.value, 2.0);
            assert_eq!(c.maximum, 5.0);
        }
        {
            let c = app
                .root
                .component(pnl)
                .unwrap()
                .as_any()
                .unwrap()
                .downcast_ref::<crate::spark::SparkContainer>()
                .unwrap();
            assert_eq!(c.title, "Info");
            assert_eq!(c.layout.kind, crate::spark::LayoutKind::Vertical);
            assert_eq!(c.layout.gap, 2.0);
            assert_eq!(c.layout.padding.left, 6.0);
        }
        assert_eq!(app.root.tree.node(r).actual, crate::core::Size::new(40.0, 20.0));
        // 面板内容区从标题栏下方开始。
        assert_eq!(app.root.tree.node(r).pos.1, crate::spark::TITLE_BAR_HEIGHT);
        let ops = app.root.tree.node(r).custom_draw.as_ref().unwrap().ops.clone();
        match &ops[0] {
            crate::core::DrawOp::Rect { fill, .. } => assert_eq!(*fill, Some(0xFFFF_0000)),
            other => panic!("unexpected op {other:?}"),
        }
    }
}
