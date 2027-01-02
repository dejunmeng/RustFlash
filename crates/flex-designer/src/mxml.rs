//! 设计模型与 MXML 文本之间的双向转换。
//!
//! 序列化输出标准 Flex MXML：顶层组件直接作为 `mx:Application` 的子元素，
//! 默认不插入 `mx:Canvas#designSurface` 包裹层。解析器同时兼容直接子元素和旧版
//! wrapper，并把嵌套的 MXML 容器/子组件还原为带父子层级的绝对坐标设计模型。
//! 组件属性名与 `rustflash-flex::markup::mxml` 运行时解析器保持一致。
//! `<mx:Rust>`（兼容 `<mx:Script>`）裸 Rust 原文与组件事件属性（如 `click="on_click"`）
//! 会保留在模型里，以便 MXML 往返和 Rust 代码生成的脚本函数—事件接线不丢失。

use crate::catalog::{find, CatalogEntry};
use crate::json;
use crate::model::{
    canonical_root_tag, container_kind, is_valid_id, normalize_color_hex, DesignerDoc, ScriptBlock,
    Widget,
};
use rustflash_flex::markup::xml::{parse_xml, XmlNode};

fn xml_escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            c => out.push(c),
        }
    }
    out
}

fn num(v: f32) -> String {
    if !v.is_finite() {
        return "0".into();
    }
    let r = v.round();
    if (v - r).abs() < 0.0005 {
        format!("{}", r as i64)
    } else {
        let s = format!("{:.3}", v);
        s.trim_end_matches('0').trim_end_matches('.').to_string()
    }
}

fn num64(v: f64) -> String {
    json::number_f64(v)
}

fn push_attrs(out: &mut String, attrs: &[(String, String)]) {
    for (k, v) in attrs {
        out.push(' ');
        out.push_str(k);
        out.push_str("=\"");
        out.push_str(&xml_escape(v));
        out.push('"');
    }
}

fn base_attrs(
    w: &Widget,
    entry: &CatalogEntry,
    parent_x: f32,
    parent_y: f32,
) -> Vec<(String, String)> {
    let mut attrs: Vec<(String, String)> = Vec::new();
    let mut add = |k: &str, v: String| attrs.push((k.to_string(), v));
    add("id", w.id.clone());
    add("x", num(w.x - parent_x));
    add("y", num(w.y - parent_y));
    add(
        "width",
        w.width_percent
            .map(|percent| format!("{}%", num(percent)))
            .unwrap_or_else(|| num(w.width)),
    );
    add(
        "height",
        w.height_percent
            .map(|percent| format!("{}%", num(percent)))
            .unwrap_or_else(|| num(w.height)),
    );
    if !w.visible {
        add("visible", "false".into());
    }
    if !w.enabled {
        add("enabled", "false".into());
    }
    if entry.supports_text {
        add(entry.text_prop, w.text.clone());
    }
    if entry.supports_prompt {
        add(entry.prompt_prop, w.prompt.clone());
    }
    if entry.supports_font_size {
        add("fontSize", num(w.font_size));
    }
    if entry.supports_selected {
        add("selected", if w.selected { "true".into() } else { "false".into() });
    }
    if entry.supports_range {
        add("minimum", num64(w.minimum));
        add("maximum", num64(w.maximum));
        add("value", num64(w.value));
        if entry.tag == "mx:NumericStepper" {
            add("stepSize", num64(w.step_size));
        } else {
            add("snapInterval", num64(w.step_size));
        }
    }
    if entry.supports_color {
        add("selectedColor", w.color.clone());
    }
    if entry.supports_items {
        add("selectedIndex", w.selected_index.to_string());
    }
    for (k, v) in &w.events {
        add(k, v.clone());
    }
    attrs
}

fn is_event_attr(name: &str) -> bool {
    const EVENT_ATTRS: &[&str] = &[
        "click",
        "change",
        "input",
        "select",
        "itemClick",
        "doubleClick",
        "mouseDown",
        "mouseUp",
        "mouseOver",
        "mouseOut",
        "rollOver",
        "rollOut",
        "creationComplete",
        "initialize",
        "close",
        "focusIn",
        "focusOut",
        "resize",
        "show",
        "hide",
    ];
    EVENT_ATTRS.contains(&name)
        || name.ends_with("Click")
        || name.ends_with("Change")
        || name.ends_with("Complete")
}

fn child_items(entry: &CatalogEntry, w: &Widget) -> Option<(&'static str, &'static str, &'static str)> {
    match entry.tag {
        "mx:ComboBox" | "mx:List" | "mx:ToggleButtonBar" | "mx:ButtonBar" | "mx:Menu"
        | "mx:Tree" | "mx:TileList" | "s:List" | "s:DropDownList" | "s:ComboBox" => {
            Some(("mx:dataProvider", "mx:String", ""))
        }
        "flexlib:VAccordion" | "flexlib:HAccordion" | "flexlib:ConvertibleTreeList" => {
            Some(("", "mx:Object", "label"))
        }
        "flexlib:SuperTabNavigator" => Some(("", "flexlib:SuperTab", "title")),
        "flexlib:Docker" => Some(("", "flexlib:DockableToolBar", "label")),
        "flexlib:MDICanvas" => Some(("", "flexlib:MDIWindow", "title")),
        "flexlib:PopUpToolBar" => Some(("", "flexlib:DockableToolBar", "label")),
        _ => {
            let _ = w;
            None
        }
    }
}

fn write_widget(
    out: &mut String,
    w: &Widget,
    entry: &CatalogEntry,
    depth: usize,
    parent_x: f32,
    parent_y: f32,
) {
    let indent = "    ".repeat(depth);
    let attrs = base_attrs(w, entry, parent_x, parent_y);
    let has_items = entry.supports_items && !w.items.is_empty();
    let has_children = !w.children.is_empty();
    if !has_items && !has_children {
        out.push_str(&indent);
        out.push('<');
        out.push_str(entry.tag);
        push_attrs(out, &attrs);
        out.push_str("/>\n");
        return;
    }
    out.push_str(&indent);
    out.push('<');
    out.push_str(entry.tag);
    push_attrs(out, &attrs);
    out.push_str(">\n");
    let child_indent = "    ".repeat(depth + 1);
    let inner_indent = "    ".repeat(depth + 2);
    if has_items {
        if let Some((wrapper, tag, attr)) = child_items(entry, w) {
            if !wrapper.is_empty() {
                out.push_str(&child_indent);
                out.push('<');
                out.push_str(wrapper);
                out.push_str(">\n");
            }
            for item in &w.items {
                out.push_str(&inner_indent);
                out.push('<');
                out.push_str(tag);
                if !attr.is_empty() {
                    out.push(' ');
                    out.push_str(attr);
                    out.push_str("=\"");
                    out.push_str(&xml_escape(item));
                    out.push('"');
                }
                out.push('>');
                if attr.is_empty() {
                    out.push_str(&xml_escape(item));
                }
                out.push_str("</");
                out.push_str(tag);
                out.push_str(">\n");
            }
            if !wrapper.is_empty() {
                out.push_str(&child_indent);
                out.push_str("</");
                out.push_str(wrapper);
                out.push_str(">\n");
            }
        }
    }
    for child in &w.children {
        if let Some(child_entry) = find(&child.tag) {
            write_widget(out, child, child_entry, depth + 1, w.x, w.y);
        }
    }
    out.push_str(&indent);
    out.push_str("</");
    out.push_str(entry.tag);
    out.push_str(">\n");
}

/// 将设计文档序列化为 MXML 文本。
pub fn serialize(doc: &DesignerDoc) -> String {
    let mut out = String::new();
    out.push_str("<?xml version=\"1.0\" encoding=\"utf-8\"?>\n");
    out.push_str("<!-- Generated by RustFlash FlexUI Designer -->\n");
    let root_tag = if doc.root_tag.is_empty() {
        "mx:Application"
    } else {
        doc.root_tag.as_str()
    };
    out.push('<');
    out.push_str(root_tag);
    out.push_str(" xmlns:mx=\"http://www.adobe.com/2006/mxml\" ");
    out.push_str("xmlns:flexlib=\"http://flexlib.googlecode.com/2009/mxml\"\n");
    out.push_str(&format!(
        "    width=\"{}\" height=\"{}\" backgroundColor=\"{}\"",
        num(doc.width),
        num(doc.height),
        xml_escape(&doc.background)
    ));
    push_attrs(&mut out, &doc.root_attrs);
    out.push_str(">\n");
    for script in &doc.scripts {
        let tag = if script.tag.trim().is_empty() {
            "mx:Rust"
        } else {
            script.tag.as_str()
        };
        out.push_str("    <");
        out.push_str(tag);
        out.push_str("><![CDATA[");
        out.push_str(&script.text);
        out.push_str("]]></");
        out.push_str(tag);
        out.push_str(">\n");
    }
    for w in &doc.widgets {
        if let Some(entry) = find(&w.tag) {
            write_widget(&mut out, w, entry, 1, 0.0, 0.0);
        }
    }
    out.push_str("</");
    out.push_str(root_tag);
    out.push_str(">\n");
    out
}

// ----------------------------------------------------------------------
// Parsing
// ----------------------------------------------------------------------

fn is_ignored_tag(local: &str) -> bool {
    matches!(
        local,
        "Rust" | "Script" | "Style" | "Metadata" | "Declarations" | "XML" | "XMLList" | "dataProvider"
    )
}

fn attr<'a>(node: &'a XmlNode, name: &str) -> Option<&'a str> {
    node.attr(name)
}

fn parse_f32_attr(node: &XmlNode, name: &str, default: f32) -> Result<f32, String> {
    match attr(node, name) {
        None => Ok(default),
        Some(raw) => {
            let t = raw.trim();
            if t.ends_with('%') {
                return Err(format!(
                    "Attribute {name}=\"{raw}\" on <{}> uses a percentage; the visual designer requires pixel values",
                    node.name
                ));
            }
            let v: f32 = t.parse().map_err(|_| {
                format!("Attribute {name}=\"{raw}\" on <{}> must be a number", node.name)
            })?;
            if !v.is_finite() {
                return Err(format!("Attribute {name}=\"{raw}\" on <{}> is not finite", node.name));
            }
            Ok(v)
        }
    }
}

/// 宽高属性：支持像素值，也支持相对父容器的百分比（如 `100%`、`50%`）。
/// 返回解析后的像素值和原始百分比，后者用于 MXML 往返与属性面板。
fn parse_size_attr(
    node: &XmlNode,
    name: &str,
    default: f32,
    parent: f32,
) -> Result<(f32, Option<f32>), String> {
    match attr(node, name) {
        None => Ok((default, None)),
        Some(raw) => {
            let t = raw.trim();
            if let Some(pct) = t.strip_suffix('%') {
                let v: f32 = pct.trim().parse().map_err(|_| {
                    format!("Attribute {name}=\"{raw}\" on <{}> must be a number or percentage", node.name)
                })?;
                if !v.is_finite() {
                    return Err(format!("Attribute {name}=\"{raw}\" on <{}> is not finite", node.name));
                }
                if v <= 0.0 {
                    return Err(format!("Attribute {name}=\"{raw}\" on <{}> must be greater than zero", node.name));
                }
                return Ok(((parent * v / 100.0).max(0.0), Some(v)));
            }
            Ok((parse_f32_attr(node, name, default)?, None))
        }
    }
}

fn parse_f64_attr(node: &XmlNode, name: &str, default: f64) -> Result<f64, String> {
    match attr(node, name) {
        None => Ok(default),
        Some(raw) => {
            let v: f64 = raw.trim().parse().map_err(|_| {
                format!("Attribute {name}=\"{raw}\" on <{}> must be a number", node.name)
            })?;
            if !v.is_finite() {
                return Err(format!("Attribute {name}=\"{raw}\" on <{}> is not finite", node.name));
            }
            Ok(v)
        }
    }
}

fn parse_i32_attr(node: &XmlNode, name: &str, default: i32) -> Result<i32, String> {
    match attr(node, name) {
        None => Ok(default),
        Some(raw) => raw.trim().parse::<i32>().map_err(|_| {
            format!("Attribute {name}=\"{raw}\" on <{}> must be an integer", node.name)
        }),
    }
}

fn parse_bool_attr(node: &XmlNode, name: &str, default: bool) -> Result<bool, String> {
    match attr(node, name) {
        None => Ok(default),
        Some(raw) => match raw.trim().to_ascii_lowercase().as_str() {
            "true" | "1" => Ok(true),
            "false" | "0" => Ok(false),
            _ => Err(format!(
                "Attribute {name}=\"{raw}\" on <{}> must be true or false",
                node.name
            )),
        },
    }
}

fn parse_data_provider_attr(raw: &str) -> Vec<String> {
    let t = raw.trim();
    let inner = t
        .strip_prefix('[')
        .and_then(|s| s.strip_suffix(']'))
        .unwrap_or(t);
    inner
        .split(',')
        .map(|s| s.trim().trim_matches(|c| c == '\'' || c == '"').trim().to_string())
        .filter(|s| !s.is_empty())
        .collect()
}

fn node_item_text(child: &XmlNode) -> Option<String> {
    let local = child.local_name();
    if is_ignored_tag(local) {
        return None;
    }
    let text = if !child.text.trim().is_empty() {
        child.text.trim().to_string()
    } else if let Some(v) = child.attr("label").or_else(|| child.attr("title")) {
        v.trim().to_string()
    } else if let Some(v) = child.attr("value") {
        v.trim().to_string()
    } else {
        String::new()
    };
    if text.is_empty() {
        None
    } else {
        Some(text)
    }
}

fn collect_items(node: &XmlNode, entry: &CatalogEntry, doc: &DesignerDoc) -> Result<Vec<String>, String> {
    let mut items = Vec::new();
    match entry.tag {
        "mx:ComboBox" | "mx:List" | "mx:ToggleButtonBar" | "mx:ButtonBar" | "mx:Menu"
        | "mx:Tree" | "mx:TileList" | "s:List" | "s:DropDownList" | "s:ComboBox" => {
            if let Some(raw) = attr(node, "dataProvider") {
                items = parse_data_provider_attr(raw);
            }
            if let Some(dp) = node.children.iter().find(|c| c.local_name() == "dataProvider") {
                items.clear();
                for c in &dp.children {
                    if let Some(t) = node_item_text(c) {
                        items.push(t);
                    }
                }
            }
            // 允许直接写 <mx:String> 子元素（缺 dataProvider 包装）。
            if items.is_empty() {
                for c in &node.children {
                    if c.local_name() == "String" {
                        if let Some(t) = node_item_text(c) {
                            items.push(t);
                        }
                    }
                }
            }
        }
        "flexlib:VAccordion" | "flexlib:HAccordion" | "flexlib:SuperTabNavigator" | "flexlib:Docker"
        | "flexlib:MDICanvas" | "flexlib:PopUpToolBar" | "flexlib:ConvertibleTreeList" => {
            for c in &node.children {
                if is_ignored_tag(c.local_name()) || c.local_name() == "String" {
                    continue;
                }
                if let Some(t) = node_item_text(c) {
                    items.push(t);
                }
            }
            // Docker 也允许 dataProvider="[...]"
            if items.is_empty() {
                if let Some(raw) = attr(node, "dataProvider") {
                    items = parse_data_provider_attr(raw);
                }
            }
        }
        _ => {}
    }
    let _ = doc;
    Ok(items)
}

fn make_parse_id(entry: &CatalogEntry, doc: &DesignerDoc, used: &[String]) -> String {
    for n in 1..100_000 {
        let id = format!("{}{}", entry.id_prefix, n);
        if !doc.id_exists(&id) && !used.iter().any(|u| u == &id) {
            return id;
        }
    }
    format!("item{}", doc.flat_count() + used.len() + 1)
}

fn parse_widget_node(
    node: &XmlNode,
    doc: &mut DesignerDoc,
    used: &mut Vec<String>,
    parent_x: f32,
    parent_y: f32,
    parent_w: f32,
    parent_h: f32,
) -> Result<Widget, String> {
    let entry = find(&node.name).ok_or_else(|| {
        format!(
            "Unsupported component <{}>: it is not part of the designer catalog",
            node.name
        )
    })?;
    let id = match attr(node, "id") {
        Some(raw) if !raw.trim().is_empty() => raw.trim().to_string(),
        _ => make_parse_id(entry, doc, used),
    };
    if !is_valid_id(&id) {
        return Err(format!(
            "Invalid id \"{id}\" on <{}>: use letters, digits, '_' or '-' (must not start with a digit)",
            node.name
        ));
    }
    if doc.id_exists(&id) || used.iter().any(|u| u == &id) {
        return Err(format!("Duplicate component id \"{id}\""));
    }
    used.push(id.clone());

    let mut w = Widget::from_catalog(entry, id);
    for (k, v) in &node.attrs {
        if is_event_attr(k) && !v.trim().is_empty() {
            w.events.push((k.clone(), v.clone()));
        }
    }
    w.x = parent_x + parse_f32_attr(node, "x", 0.0)?;
    w.y = parent_y + parse_f32_attr(node, "y", 0.0)?;
    let (width, width_percent) = parse_size_attr(node, "width", entry.default_width, parent_w)?;
    let (height, height_percent) = parse_size_attr(node, "height", entry.default_height, parent_h)?;
    w.width = width;
    w.height = height;
    w.width_percent = width_percent;
    w.height_percent = height_percent;
    if w.width <= 0.0 || w.height <= 0.0 {
        return Err(format!("Component \"{}\" must have positive width and height", w.id));
    }
    if entry.supports_text {
        if let Some(v) = attr(node, entry.text_prop) {
            w.text = v.to_string();
        }
    }
    if entry.supports_prompt {
        if let Some(v) = attr(node, entry.prompt_prop) {
            w.prompt = v.to_string();
        }
    }
    if entry.supports_font_size {
        w.font_size = parse_f32_attr(node, "fontSize", 12.0)?;
        if w.font_size < 6.0 || w.font_size > 96.0 {
            return Err(format!("fontSize on \"{}\" must be between 6 and 96", w.id));
        }
    }
    w.visible = parse_bool_attr(node, "visible", true)?;
    w.enabled = parse_bool_attr(node, "enabled", true)?;
    if entry.supports_selected {
        w.selected = parse_bool_attr(node, "selected", entry.default_selected)?;
    }
    if entry.supports_range {
        w.minimum = parse_f64_attr(node, "minimum", entry.default_min)?;
        w.maximum = parse_f64_attr(node, "maximum", entry.default_max)?;
        if w.maximum < w.minimum {
            return Err(format!(
                "Component \"{}\" has maximum < minimum ({})",
                w.id, w.maximum
            ));
        }
        let step_name = if entry.tag == "mx:NumericStepper" { "stepSize" } else { "snapInterval" };
        w.step_size = parse_f64_attr(node, step_name, entry.default_step)?;
        if w.step_size <= 0.0 {
            return Err(format!("{step_name} on \"{}\" must be greater than zero", w.id));
        }
        w.value = parse_f64_attr(node, "value", entry.default_value)?;
        w.value = w.value.clamp(w.minimum, w.maximum);
    }
    if entry.supports_color {
        if let Some(raw) = attr(node, "selectedColor") {
            w.color = normalize_color_hex(raw)
                .ok_or_else(|| format!("Invalid selectedColor \"{raw}\" on \"{}\"", w.id))?;
        }
    }
    if entry.supports_items {
        w.items = collect_items(node, entry, doc)?;
        w.selected_index = parse_i32_attr(node, "selectedIndex", entry.default_selected_index)?;
        if w.items.is_empty() {
            w.selected_index = 0;
        } else {
            w.selected_index = w.selected_index.clamp(-1, (w.items.len() - 1) as i32);
        }
    }

    if w.is_container() {
        // 容器子组件递归解析：MXML 中的 x/y 相对父容器，模型内转为舞台绝对坐标。
        let child_x = w.x;
        let child_y = w.y;
        let child_w = w.width;
        let child_h = w.height;
        for c in &node.children {
            let local = c.local_name();
            if matches!(local, "Rust" | "Script" | "Style" | "Metadata" | "Declarations" | "dataProvider") {
                continue;
            }
            let child = parse_widget_node(c, doc, used, child_x, child_y, child_w, child_h)?;
            w.children.push(child);
        }
    } else if !entry.supports_items {
        // 叶组件仅忽略 Rust/Script/Style 等 meta 节点；容器才允许嵌套子组件。
        for c in &node.children {
            let local = c.local_name();
            if matches!(local, "Rust" | "Script" | "Style" | "Metadata" | "Declarations") {
                continue;
            }
            return Err(format!(
                "Nested child <{}> inside <{}> is not supported by the visual designer; place it inside a container component such as <mx:Canvas>, <mx:VBox> or <mx:Panel>",
                c.name, node.name
            ));
        }
    }
    Ok(w)
}

fn collect_widget_nodes<'a>(node: &'a XmlNode, out: &mut Vec<&'a XmlNode>) {
    let local = node.local_name();
    if matches!(local, "Rust" | "Script" | "Style" | "Metadata" | "Declarations") {
        return;
    }
    if local == "Canvas" {
        // 旧版 `designSurface` 画布只是根容器，不进入组件模型；组件级的
        // `<mx:Canvas>` 本身也是一个可放置的容器组件（通常带 id/x/y 或为自闭合空元素）。
        // 支持 id="designSurface"，以及无 id、无 x/y、宽高省略或 100% 且含子元素的
        // 满尺寸匿名 Canvas 包裹层。Application 的其他直接子元素按普通 UI 组件解析。
        let full_size = |name: &str| match attr(node, name) {
            None => true,
            Some(v) => v.trim() == "100%",
        };
        let is_wrapper = attr(node, "id") == Some("designSurface")
            || (attr(node, "id").is_none()
                && attr(node, "x").is_none()
                && attr(node, "y").is_none()
                && full_size("width")
                && full_size("height")
                && !node.children.is_empty());
        if is_wrapper {
            for c in &node.children {
                collect_widget_nodes(c, out);
            }
            return;
        }
    }
    out.push(node);
}

/// 解析 MXML 文本为设计文档；`prefs` 提供网格/吸附偏好（解析失败时不修改外部模型）。
pub fn parse(src: &str, prefs: &DesignerDoc) -> Result<DesignerDoc, String> {
    if src.trim().is_empty() {
        return Err("MXML is empty".into());
    }
    let root = parse_xml(src).map_err(|e| format!("XML syntax error: {e}"))?;
    let root_tag = canonical_root_tag(&root.name).ok_or_else(|| {
        format!(
            "Unsupported root element <{}>: use mx:Application or a catalog component",
            root.name
        )
    })?;
    let root_attrs = root
        .attrs
        .iter()
        .filter(|(name, _)| {
            !matches!(name.as_str(), "width" | "height" | "backgroundColor")
                && name.as_str() != "xmlns"
                && !name.starts_with("xmlns:")
        })
        .cloned()
        .collect();
    let mut doc = DesignerDoc {
        width: prefs.width,
        height: prefs.height,
        background: prefs.background.clone(),
        root_tag,
        root_attrs,
        grid_size: prefs.grid_size,
        show_grid: prefs.show_grid,
        snap_to_grid: prefs.snap_to_grid,
        widgets: Vec::new(),
        scripts: Vec::new(),
    };
    // Application 的宽高若写成百分比（常见于 width="100%" height="100%"），保留偏好尺寸。
    let root_percent = |name: &str| {
        attr(&root, name)
            .map(|v| v.trim().ends_with('%'))
            .unwrap_or(false)
    };
    if attr(&root, "width").is_some() && !root_percent("width") {
        let w = parse_f32_attr(&root, "width", doc.width)?;
        if w <= 0.0 {
            return Err("Root width must be positive".into());
        }
        doc.width = w.clamp(320.0, 1400.0).round();
    }
    if attr(&root, "height").is_some() && !root_percent("height") {
        let h = parse_f32_attr(&root, "height", doc.height)?;
        if h <= 0.0 {
            return Err("Root height must be positive".into());
        }
        doc.height = h.clamp(240.0, 1000.0).round();
    }
    if let Some(raw) = attr(&root, "backgroundColor") {
        doc.background = normalize_color_hex(raw)
            .ok_or_else(|| format!("Invalid backgroundColor \"{raw}\""))?;
    }

    let mut nodes = Vec::new();
    for c in &root.children {
        if matches!(c.local_name(), "Rust" | "Script") {
            doc.scripts.push(ScriptBlock {
                tag: c.name.clone(),
                text: c.text.clone(),
            });
            continue;
        }
        collect_widget_nodes(c, &mut nodes);
    }
    if root.local_name() != "Application" && container_kind(&root.name).is_none() && !nodes.is_empty() {
        return Err(format!("Root <{}> does not support child components", root.name));
    }
    let mut used_ids = Vec::new();
    let (stage_w, stage_h) = (doc.width, doc.height);
    for node in nodes {
        let w = parse_widget_node(node, &mut doc, &mut used_ids, 0.0, 0.0, stage_w, stage_h)?;
        doc.widgets.push(w);
    }
    doc.reflow_all();
    doc.clamp_all();
    doc.reflow_all();
    Ok(doc)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mixed_doc_subset(entries: &[&CatalogEntry], offset: usize) -> DesignerDoc {
        let mut doc = DesignerDoc::new_empty();
        doc.width = 720.0;
        doc.height = 1000.0;
        doc.background = "#eef2f8".into();
        for (j, entry) in entries.iter().enumerate() {
            let i = offset + j;
            let id = format!("{}{}", entry.id_prefix, i + 1);
            let mut w = Widget::from_catalog(entry, id);
            w.x = 8.0 + (j as f32 % 4.0) * 150.0;
            w.y = 8.0 + (j as f32 / 4.0) * 64.0;
            w.width = entry.default_width.min(140.0).max(entry.min_width);
            w.height = entry.default_height.min(60.0).max(entry.min_height);
            if entry.supports_text {
                w.text = format!("Label <{}> & \"{}`", i, entry.label);
            }
            if entry.supports_prompt {
                w.prompt = "Type here...".into();
            }
            if entry.supports_font_size {
                w.font_size = 12.0 + (i % 3) as f32;
            }
            w.visible = i % 7 != 0;
            w.enabled = i % 5 != 0;
            if entry.supports_selected {
                w.selected = i % 2 == 0;
            }
            if entry.supports_items {
                w.items = vec![format!("Item <{}>", i), "Second & Last".into()];
                w.selected_index = (i % 2) as i32;
            }
            if entry.supports_range {
                w.minimum = -10.0;
                w.maximum = 90.0;
                w.value = 25.5;
                w.step_size = 2.5;
            }
            if entry.supports_color {
                w.color = "#a1b2c3".into();
            }
            doc.widgets.push(w);
        }
        doc
    }

    #[test]
    fn all_catalog_widgets_roundtrip() {
        // 设计器高度上限 1000，按 60 个组件一块分批验证全部目录项的往返一致。
        let entries: Vec<&CatalogEntry> = crate::catalog::CATALOG.iter().collect();
        for (chunk_idx, chunk) in entries.chunks(60).enumerate() {
            let doc = mixed_doc_subset(chunk, chunk_idx * 60);
            let text = serialize(&doc);
            let parsed = parse(&text, &doc).unwrap();
            assert_eq!(parsed.widgets.len(), doc.widgets.len());
            for (a, b) in parsed.widgets.iter().zip(doc.widgets.iter()) {
                assert_eq!(a, b, "roundtrip mismatch for {}", a.tag);
            }
            assert_eq!(parsed.width, doc.width);
            assert_eq!(parsed.height, doc.height);
            assert_eq!(parsed.background, doc.background);
        }
    }

    #[test]
    fn nested_containers_parse_layout_and_roundtrip() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="480">
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Canvas id="box" x="20" y="30" width="300" height="200">
      <mx:Button id="b1" x="12" y="16" width="100" height="30" label="One"/>
      <mx:VBox id="col" x="140" y="10" width="140" height="150">
        <mx:Label id="l1" x="999" y="888" width="100" height="24" text="A"/>
        <mx:Label id="l2" width="100" height="24" text="B"/>
      </mx:VBox>
    </mx:Canvas>
    <mx:Panel id="p1" x="340" y="20" width="240" height="180" title="Form">
      <mx:TextInput id="ti" x="12" y="40" width="120" height="26"/>
    </mx:Panel>
  </mx:Canvas>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.widgets.len(), 2);
        assert_eq!(doc.flat_count(), 7);
        let canvas = &doc.widgets[0];
        assert_eq!(canvas.id, "box");
        assert_eq!(canvas.children.len(), 2);
        let b1 = &canvas.children[0];
        assert_eq!(b1.id, "b1");
        assert_eq!((b1.x, b1.y), (32.0, 46.0));
        let col = &canvas.children[1];
        assert_eq!(col.id, "col");
        assert_eq!((col.x, col.y), (160.0, 40.0));
        assert_eq!(col.children.len(), 2);
        // VBox 覆盖子组件的 x/y 并按 6px 间距纵向排列。
        assert_eq!((col.children[0].x, col.children[0].y), (160.0, 40.0));
        assert_eq!((col.children[1].x, col.children[1].y), (160.0, 70.0));
        let p1 = &doc.widgets[1];
        assert_eq!(p1.id, "p1");
        assert_eq!(p1.children.len(), 1);
        // Panel 子组件放在 24px 标题栏下方。
        assert_eq!((p1.children[0].x, p1.children[0].y), (340.0, 44.0));

        let text = serialize(&doc);
        let btn_pos = text.find("<mx:Button").unwrap();
        let vbox_pos = text.find("<mx:VBox").unwrap();
        let vbox_close = text.find("</mx:VBox>").unwrap();
        let canvas_close = text.find("</mx:Canvas>").unwrap();
        assert!(btn_pos < vbox_pos && vbox_pos < vbox_close);
        assert!(vbox_close < canvas_close);
        assert!(text.contains("<mx:TextInput"));
        let reparsed = parse(&text, &doc).unwrap();
        assert_eq!(reparsed, doc);
        assert_eq!(serialize(&reparsed), text);
    }

    #[test]
    fn parse_accepts_script_style_and_other_prefixes() {
        let src = r##"<?xml version="1.0"?>
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="400" backgroundColor="#ffffff">
  <mx:Script><![CDATA[ // ignored ]]></mx:Script>
  <mx:Style>Canvas { color: red; }</mx:Style>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="ok" x="10" y="20" width="100" height="30" label="OK" fontSize="14"/>
    <flexlib:VAccordion id="acc" x="30" y="80" width="200" height="160" selectedIndex="1">
      <mx:Object label="First"/>
      <mx:Object label="Second"/>
    </flexlib:VAccordion>
    <mx:ComboBox id="cb" x="250" y="20" width="160" height="28" selectedIndex="1">
      <mx:dataProvider><mx:String>A</mx:String><mx:String>B</mx:String></mx:dataProvider>
    </mx:ComboBox>
  </mx:Canvas>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.width, 640.0);
        assert_eq!(doc.height, 400.0);
        assert_eq!(doc.background, "#ffffff");
        assert_eq!(doc.widgets.len(), 3);
        assert_eq!(doc.widgets[0].id, "ok");
        assert_eq!(doc.widgets[0].text, "OK");
        assert_eq!(doc.widgets[0].font_size, 14.0);
        assert_eq!(doc.widgets[1].items, vec!["First", "Second"]);
        assert_eq!(doc.widgets[1].selected_index, 1);
        assert_eq!(doc.widgets[2].items, vec!["A", "B"]);
        assert_eq!(doc.widgets[2].selected_index, 1);
    }

    #[test]
    fn script_blocks_roundtrip_and_are_preserved() {
        let src = r##"<?xml version="1.0"?>
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Rust><![CDATA[
    pub fn on_click(state: &mut State) { state.count += 1.0; }
  ]]></mx:Rust>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="btn" x="10" y="20" width="100" height="30" label="Go" click="on_click"/>
  </mx:Canvas>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.scripts.len(), 1);
        assert_eq!(doc.scripts[0].tag, "mx:Rust");
        assert!(doc.scripts[0].text.contains("pub fn on_click"));
        assert_eq!(doc.widgets[0].events, vec![("click".to_string(), "on_click".to_string())]);
        let text = serialize(&doc);
        assert!(text.contains("<mx:Rust><![CDATA["));
        let reparsed = parse(&text, &doc).unwrap();
        assert_eq!(reparsed.scripts, doc.scripts);
        assert_eq!(serialize(&reparsed), text);
    }

    #[test]
    fn legacy_mx_script_tag_is_preserved_as_alias_for_rust() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Script><![CDATA[ pub fn on_click(state: &mut State) { state.count += 1.0; } ]]></mx:Script>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="btn" x="10" y="20" width="100" height="30" label="Go" click="on_click"/>
  </mx:Canvas>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.scripts.len(), 1);
        assert_eq!(doc.scripts[0].tag, "mx:Script");
        let text = serialize(&doc);
        assert!(text.contains("<mx:Script><![CDATA["));
        let reparsed = parse(&text, &doc).unwrap();
        assert_eq!(reparsed.scripts, doc.scripts);
    }

    #[test]
    fn parse_reports_errors() {
        let prefs = DesignerDoc::new_empty();
        assert!(parse("", &prefs).unwrap_err().contains("empty"));
        assert!(parse("<mx:Application><mx:Canvas></mx:Application>", &prefs)
            .unwrap_err()
            .contains("XML syntax error"));
        assert!(parse("<mx:Unknown/>", &prefs).unwrap_err().contains("Unsupported root element"));
        let unsupported = "<mx:Application width=\"800\" height=\"600\"><mx:Unknown/></mx:Application>";
        assert!(parse(unsupported, &prefs)
            .unwrap_err()
            .contains("Unsupported component"));
        let dup = "<mx:Application width=\"800\" height=\"600\"><mx:Button id=\"a\"/><mx:Label id=\"a\"/></mx:Application>";
        assert!(parse(dup, &prefs).unwrap_err().contains("Duplicate"));
        let bad_id = "<mx:Application width=\"800\" height=\"600\"><mx:Button id=\"1abc\"/></mx:Application>";
        assert!(parse(bad_id, &prefs).unwrap_err().contains("Invalid id"));
        let pct = "<mx:Application width=\"800\" height=\"600\"><mx:Button x=\"50%\"/></mx:Application>";
        assert!(parse(pct, &prefs).unwrap_err().contains("percentage"));
        let nested = "<mx:Application width=\"800\" height=\"600\"><mx:Label><mx:Button/></mx:Label></mx:Application>";
        assert!(parse(nested, &prefs).unwrap_err().contains("Nested child"));
        let range = "<mx:Application width=\"800\" height=\"600\"><mx:NumericStepper minimum=\"10\" maximum=\"1\"/></mx:Application>";
        assert!(parse(range, &prefs).unwrap_err().contains("maximum < minimum"));
        let leaf = "<mx:Label width=\"100\" height=\"24\"><mx:Button/></mx:Label>";
        assert!(parse(leaf, &prefs).unwrap_err().contains("does not support child"));
    }

    #[test]
    fn non_application_root_roundtrip_preserves_root_attributes() {
        let src = r##"<mx:Panel xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="480" title="Settings">
  <mx:Button id="ok" x="20" y="30" width="100" height="30" label="OK"/>
</mx:Panel>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.root_tag, "mx:Panel");
        assert!(doc.root_attrs.contains(&("title".to_string(), "Settings".to_string())));
        let text = serialize(&doc);
        assert!(text.contains("<mx:Panel"));
        assert!(text.contains("title=\"Settings\""));
        assert!(!text.contains("<mx:Application"));
        let reparsed = parse(&text, &doc).unwrap();
        assert_eq!(reparsed, doc);
        assert_eq!(serialize(&reparsed), text);
    }

    #[test]
    fn application_children_can_be_any_ui_component() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="480">
  <mx:VBox id="main" width="100%" height="100%">
    <mx:Button id="b" x="999" y="888" width="50%" height="30" label="Go"/>
  </mx:VBox>
  <mx:Label id="status" x="10" y="10" width="100" height="24" text="Ready"/>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.widgets.len(), 2);
        assert_eq!(doc.widgets[0].tag, "mx:VBox");
        assert_eq!((doc.widgets[0].x, doc.widgets[0].y), (0.0, 0.0));
        assert_eq!((doc.widgets[0].width, doc.widgets[0].height), (640.0, 480.0));
        assert_eq!(doc.widgets[0].children.len(), 1);
        // 百分比宽高相对父容器解析；VBox 会重排子组件位置。
        assert_eq!(doc.widgets[0].children[0].width, 320.0);
        assert_eq!(doc.widgets[0].width_percent, Some(100.0));
        assert_eq!(doc.widgets[0].children[0].width_percent, Some(50.0));
        assert_eq!(doc.widgets[1].tag, "mx:Label");
        let text = serialize(&doc);
        assert!(!text.contains("designSurface"));
        assert!(!text.contains("<mx:Canvas"));
        // 顶层组件直接作为 mx:Application 的子元素输出，默认不插入 Canvas。
        let app_pos = text.find("<mx:Application").unwrap();
        let vbox_pos = text.find("<mx:VBox").unwrap();
        let label_pos = text.find("<mx:Label").unwrap();
        let app_close = text.find("</mx:Application>").unwrap();
        assert!(app_pos < vbox_pos && vbox_pos < label_pos && label_pos < app_close);
        let reparsed = parse(&text, &doc).unwrap();
        assert_eq!(reparsed, doc);
        assert_eq!(serialize(&reparsed), text);
    }

    #[test]
    fn percentage_sizes_roundtrip_and_resolve_for_parent() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="480">
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:VBox id="main" x="10" y="20" width="50%" height="50%">
      <mx:Button id="b" width="25%" height="100%" label="Go"/>
    </mx:VBox>
  </mx:Canvas>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        let main = &doc.widgets[0];
        assert_eq!((main.width, main.height), (320.0, 240.0));
        assert_eq!((main.width_percent, main.height_percent), (Some(50.0), Some(50.0)));
        let button = &main.children[0];
        assert_eq!((button.width, button.height), (80.0, 240.0));
        assert_eq!((button.width_percent, button.height_percent), (Some(25.0), Some(100.0)));

        let text = serialize(&doc);
        assert!(text.contains("width=\"50%\" height=\"50%\""));
        assert!(text.contains("width=\"25%\" height=\"100%\""));
        let reparsed = parse(&text, &doc).unwrap();
        assert_eq!(reparsed, doc);
        assert_eq!(serialize(&reparsed), text);
    }

    #[test]
    fn legacy_anonymous_full_size_canvas_wrapper_is_unwrapped() {
        let src = r##"<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="480">
  <mx:Canvas width="100%" height="100%">
    <mx:Button id="ok" x="10" y="20" width="100" height="30" label="OK"/>
  </mx:Canvas>
</mx:Application>"##;
        let prefs = DesignerDoc::new_empty();
        let doc = parse(src, &prefs).unwrap();
        assert_eq!(doc.widgets.len(), 1);
        assert_eq!(doc.widgets[0].id, "ok");
    }

    #[test]
    fn empty_items_roundtrip() {
        let mut doc = DesignerDoc::new_empty();
        let i = doc.add_from_catalog("mx:ComboBox", 100.0, 100.0).unwrap();
        doc.widgets[i].items.clear();
        let text = serialize(&doc);
        assert!(!text.contains("dataProvider"));
        let parsed = parse(&text, &doc).unwrap();
        assert_eq!(parsed, doc);
    }
}
