//! MXML AST → IR（中间表示）。
//!
//! 设计目标（与 `rustflash-flex` 的运行时 MXML 解析共用同一份组件目录）：
//! - 标签到 Flex 类名的映射只来自 `rustflash_flex::markup::catalog`；
//! - 保留绝对像素定位与容器布局两种原始信息，由代码生成阶段的
//!   [`LayoutStrategy`](crate::codegen::LayoutStrategy) 决定优先级；
//! - 属性字面量、`{state.x}` / `{x}` / `{model.x}` / `{this.x}` 简单绑定、事件处理器、
//!   dataProvider / `@Embed(...)` / `<mx:XML>` 分别进入明确的 IR 节点；
//! - `<mx:Rust>`（兼容别名 `<mx:Script>`）中的裸 Rust 原文收集到
//!   `DocumentIr::scripts`，由 `codegen` 原样嵌入并接线事件；
//!   复杂绑定、Embed/XML 资源仍只产生警告。

use rustflash_flex::markup::catalog::{self, CatalogEntry, CodegenKind};
use rustflash_flex::markup::xml::{parse_xml, XmlNode};

pub const DEFAULT_WIDTH: f32 = 800.0;
pub const DEFAULT_HEIGHT: f32 = 600.0;

/// 单个方向上的尺寸声明。百分比按父容器计算，`Auto` 表示交给容器/组件测量。
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Dimension {
    Auto,
    Px(f32),
    Percent(f32),
}

impl Dimension {
    /// 按基准尺寸解析成像素；`Auto` 使用组件默认值。
    pub fn resolve(&self, base: f32, default: f32) -> f32 {
        match *self {
            Dimension::Auto => default,
            Dimension::Px(v) => v,
            Dimension::Percent(p) => base * p / 100.0,
        }
    }
}

/// 节点的原始几何信息。`x`/`y` 仅绝对定位容器（Application/Canvas）使用。
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Geometry {
    pub x: Option<f32>,
    pub y: Option<f32>,
    pub width: Dimension,
    pub height: Dimension,
}

impl Geometry {
    pub fn has_xy(&self) -> bool {
        self.x.is_some() || self.y.is_some()
    }
}

/// 简单绑定或复杂的、无法静态翻译的绑定表达式。
#[derive(Clone, Debug, PartialEq)]
pub enum BindingExpr {
    /// 整个属性就是一个 `{state.count}` 路径（`{count}`/`{model.count}`/`{this.count}`
    /// 会在解析时规范化为 `state.count`）。
    State(String),
    /// 字符串中包含一个或多个 `{state.x}` 片段，例如 `"Count: {state.count}"`。
    StateTemplate(Vec<TemplatePart>),
    /// 复杂绑定表达式（非简单 `{state.x}`），只生成骨架并给出警告。
    Unsupported(String),
    /// 组件模式下显式写出的裸 Rust 表达式：`attr="{= expr}"`，按 `format!("{}", (expr))` 使用。
    Raw(String),
}

#[derive(Clone, Debug, PartialEq)]
pub enum TemplatePart {
    Literal(String),
    State(String),
}

#[derive(Clone, Debug, PartialEq)]
pub struct BindingIr {
    pub attr: String,
    pub expr: BindingExpr,
}

/// 事件处理器对应的消息载荷类型。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EventPayload {
    None,
    String,
    Index,
    Number,
    Color,
}

/// MXML 事件属性（`click`、`change`、`creationComplete` 等）。
#[derive(Clone, Debug, PartialEq)]
pub struct EventIr {
    pub attr: String,
    pub raw: String,
    /// 从 `onClick()` / `doSomething` 提取出的处理器名，用于生成 `Message::OnClick`。
    pub handler: String,
    pub payload: EventPayload,
}

/// dataProvider 的来源与形态。
#[derive(Clone, Debug, Default, PartialEq)]
pub enum DataProviderIr {
    #[default]
    None,
    /// `dataProvider="[A, B, C]"` 这类数组字面量。
    InlineArray(Vec<String>),
    /// `<mx:dataProvider><mx:String>...</mx:String>` 等子元素形式。
    ChildValues(Vec<String>),
    /// `<mx:dataProvider><mx:Object .../>` 形式的表格行与列。
    Rows { columns: Vec<String>, rows: Vec<Vec<String>> },
}

/// `source="@Embed('...')"` 或普通资源路径。
#[derive(Clone, Debug, PartialEq)]
pub struct SourceIr {
    pub raw: String,
    pub embed: bool,
    pub path: Option<String>,
}

/// 一个 MXML 元素的 IR 节点。
#[derive(Clone, Debug)]
pub struct NodeIr {
    pub id: String,
    /// 原始 MXML 标签，例如 `mx:Button`。
    pub tag: String,
    /// 共享目录中的规范标签（Application 等目录外节点为空）。
    pub catalog_tag: Option<String>,
    pub class_name: String,
    pub geometry: Geometry,
    /// 原始属性列表，代码生成时用于读取类目录属性与可选的样式。
    pub attrs: Vec<(String, String)>,
    pub bindings: Vec<BindingIr>,
    pub events: Vec<EventIr>,
    pub visible: bool,
    pub enabled: bool,
    pub selected: Option<bool>,
    pub items: Vec<String>,
    pub selected_index: Option<i32>,
    pub minimum: Option<f64>,
    pub maximum: Option<f64>,
    pub value: Option<f64>,
    pub step_size: Option<f64>,
    pub selected_color: Option<String>,
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub data_provider: DataProviderIr,
    pub source: Option<SourceIr>,
    pub xml_data: Option<String>,
    pub children: Vec<NodeIr>,
}

impl NodeIr {
    pub fn attr(&self, name: &str) -> Option<&str> {
        self.attrs
            .iter()
            .find(|(k, _)| k == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn binding(&self, attr: &str) -> Option<&BindingIr> {
        self.bindings.iter().find(|b| b.attr == attr)
    }

    pub fn entry(&self) -> Option<&'static CatalogEntry> {
        self.catalog_tag
            .as_deref()
            .and_then(catalog::find_exact)
    }

    pub fn codegen_kind(&self) -> Option<CodegenKind> {
        self.entry().map(|e| e.codegen_kind())
    }

    pub fn is_container(&self) -> bool {
        matches!(
            self.codegen_kind(),
            Some(
                CodegenKind::Panel
                    | CodegenKind::TitleWindow
                    | CodegenKind::VBox
                    | CodegenKind::HBox
                    | CodegenKind::Canvas
                    | CodegenKind::Form
                    | CodegenKind::FormItem
                    | CodegenKind::Tile
                    | CodegenKind::ViewStack
                    | CodegenKind::Box
            )
        ) || matches!(
            self.tag.rsplit(':').next().unwrap_or(&self.tag),
            "Application" | "ControlBar" | "ApplicationControlBar"
        )
    }

    /// 该节点的子元素是否按绝对坐标定位（Application 根或 Canvas）。
    pub fn is_absolute_parent(&self) -> bool {
        self.codegen_kind() == Some(CodegenKind::Canvas)
            || self
                .tag
                .rsplit(':')
                .next()
                .map(|l| l == "Application")
                .unwrap_or(false)
    }
}

/// 一份 MXML 文档的 IR。
#[derive(Clone, Debug)]
pub struct DocumentIr {
    pub width: f32,
    pub height: f32,
    pub background: Option<String>,
    /// `Application` 的 `layout` 属性：vertical / horizontal / absolute。
    pub layout: Option<String>,
    pub root: NodeIr,
    pub scripts: Vec<String>,
    pub warnings: Vec<String>,
}

impl DocumentIr {
    pub fn root_is_absolute(&self) -> bool {
        if self
            .layout
            .as_deref()
            .map(|l| l.eq_ignore_ascii_case("absolute"))
            .unwrap_or(false)
        {
            return true;
        }
        if self.design_surface().is_some() {
            return true;
        }
        if self.layout.is_none() && self.root.children.iter().any(|c| c.geometry.has_xy()) {
            return true;
        }
        false
    }

    /// 设计器文档的 `<mx:Canvas id="designSurface" width="100%" height="100%">` 包装层。
    pub fn design_surface(&self) -> Option<&NodeIr> {
        if self.layout.is_some() {
            return None;
        }
        if self.root.children.len() != 1 {
            return None;
        }
        let child = &self.root.children[0];
        let local = child.tag.rsplit(':').next().unwrap_or(&child.tag);
        if local != "Canvas" {
            return None;
        }
        let full_size = matches!(child.geometry.width, Dimension::Percent(p) if (p - 100.0).abs() < 0.01)
            && matches!(child.geometry.height, Dimension::Percent(p) if (p - 100.0).abs() < 0.01);
        if child.id == "designSurface" || full_size {
            Some(child)
        } else {
            None
        }
    }
}

/// 解析 MXML 文本为 IR。
pub fn parse_mxml(src: &str) -> Result<DocumentIr, String> {
    parse_mxml_with(src, false)
}

/// 组件模式：允许任意 MXML 根元素（`mx:TitleWindow`/`mx:Panel`/`mx:Canvas` 等），
/// 并把未知非 `mx` 命名空间标签保留为自定义组件占位（由生成代码调用 `__mxml_element_<Local>`）。
pub fn parse_mxml_component(src: &str) -> Result<DocumentIr, String> {
    parse_mxml_with(src, true)
}

fn parse_mxml_with(src: &str, component: bool) -> Result<DocumentIr, String> {
    let xml = parse_xml(src)?;
    if !component && xml.local_name() != "Application" {
        return Err(format!(
            "Root element must be <mx:Application>, found <{}>",
            xml.name
        ));
    }
    let mut scripts = Vec::new();
    let mut warnings = Vec::new();
    let width = parse_root_dimension(&xml, "width", DEFAULT_WIDTH, &mut warnings);
    let height = parse_root_dimension(&xml, "height", DEFAULT_HEIGHT, &mut warnings);
    let background = xml
        .attr("backgroundColor")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let layout = xml
        .attr("layout")
        .map(|v| v.trim().to_string())
        .filter(|v| !v.is_empty());
    let root = parse_node(&xml, true, component, &mut scripts, &mut warnings)
        .ok_or_else(|| format!("Root element <{}> could not be parsed", xml.name))?;
    Ok(DocumentIr {
        width,
        height,
        background,
        layout,
        root,
        scripts,
        warnings,
    })
}

fn parse_node(
    node: &XmlNode,
    is_root: bool,
    allow_custom: bool,
    scripts: &mut Vec<String>,
    warnings: &mut Vec<String>,
) -> Option<NodeIr> {
    let local = node.local_name();
    match local {
        "Rust" | "Script" => {
            scripts.push(node.text.clone());
            return None;
        }
        "Style" => {
            warnings.push(format!(
                "<{}> CSS is not translated by rust-mxmlc; style the generated elements with typed_ui builders",
                node.name
            ));
            return None;
        }
        "Metadata" | "Declarations" => return None,
        _ => {}
    }

    let is_application = is_root && local == "Application";
    let is_control_bar = local == "ControlBar" || local == "ApplicationControlBar";
    let entry: Option<&'static CatalogEntry> = if is_application || is_control_bar {
        None
    } else if node.name.contains(':') {
        catalog::find_exact(&node.name)
    } else {
        catalog::find(&node.name)
    };

    let mut is_custom_tag = false;
    if !is_application && !is_control_bar && entry.is_none() {
        if is_inline_tag(local) {
            return None;
        }
        if allow_custom && node.name.contains(':') && !node.name.starts_with("mx:") {
            is_custom_tag = true;
        } else {
            warnings.push(format!(
                "Unsupported component <{}>: it is not in the shared catalog; skipped by rust-mxmlc",
                node.name
            ));
            return None;
        }
    }

    let (class_name, catalog_tag) = if is_application {
        ("mx.core.Application".to_string(), None)
    } else if is_control_bar {
        (
            format!("mx.containers.{}", local),
            None,
        )
    } else if is_custom_tag {
        (local.to_string(), None)
    } else {
        let e = entry.unwrap();
        (e.class_name.to_string(), Some(e.tag.to_string()))
    };

    let events = collect_events(node, entry);
    let bindings = collect_bindings(node, warnings);
    for b in &bindings {
        let simple_data_provider =
            b.attr == "dataProvider" && matches!(b.expr, BindingExpr::State(_));
        if is_structural_attr(&b.attr) && !simple_data_provider && !matches!(b.expr, BindingExpr::Raw(_)) {
            warnings.push(format!(
                "Binding {} on <{}> is not translated into typed_ui state; codegen uses the literal/default skeleton",
                b.attr, node.name
            ));
        }
    }

    let mut geometry = Geometry {
        x: parse_optional_f32_attr(node, "x", warnings),
        y: parse_optional_f32_attr(node, "y", warnings),
        width: parse_dimension_attr(node, "width", warnings),
        height: parse_dimension_attr(node, "height", warnings),
    };
    if is_root {
        // Application 的尺寸由文档尺寸决定，避免把 100% 之类误当作组件几何。
        geometry.x = None;
        geometry.y = None;
        geometry.width = Dimension::Px(parse_root_dimension(node, "width", DEFAULT_WIDTH, warnings));
        geometry.height =
            Dimension::Px(parse_root_dimension(node, "height", DEFAULT_HEIGHT, warnings));
    }

    let default_visible = true;
    let visible = parse_bool_attr(node, "visible", default_visible, warnings);
    let enabled = parse_bool_attr(node, "enabled", true, warnings);

    let mut selected = None;
    let mut selected_index = None;
    let mut minimum = None;
    let mut maximum = None;
    let mut value = None;
    let mut step_size = None;
    let mut selected_color = None;
    if let Some(e) = entry {
        if e.supports_selected {
            selected = Some(parse_bool_attr(node, "selected", e.default_selected, warnings));
        }
        if e.supports_range {
            minimum = Some(parse_f64_attr(node, "minimum", e.default_min, warnings));
            maximum = Some(parse_f64_attr(node, "maximum", e.default_max, warnings));
            let step_name = if e.tag == "mx:NumericStepper" {
                "stepSize"
            } else {
                "snapInterval"
            };
            let step = node
                .attr(step_name)
                .or_else(|| node.attr("step"))
                .map(|v| v.to_string());
            step_size = Some(if step.is_some() {
                parse_f64_attr(node, step_name, e.default_step, warnings)
            } else {
                e.default_step
            });
            if step.is_some() && node.attr("step").is_some() && node.attr(step_name).is_none() {
                step_size = node.attr("step").and_then(|v| v.trim().parse::<f64>().ok());
            }
            value = Some(parse_f64_attr(node, "value", e.default_value, warnings));
        }
        if e.supports_selected_index {
            selected_index = Some(parse_i32_attr(
                node,
                "selectedIndex",
                e.default_selected_index,
                warnings,
            ));
        }
        if e.supports_color {
            selected_color = node
                .attr("selectedColor")
                .map(|v| v.trim().to_string())
                .filter(|v| !v.is_empty())
                .or_else(|| Some(e.default_color.to_string()));
        }
    }

    let text_attr = entry.map(|e| e.text_prop).unwrap_or("");
    let source = parse_source(node, text_attr, warnings);

    let mut items = Vec::new();
    let mut data_provider = DataProviderIr::None;
    if let Some(e) = entry {
        if e.supports_items {
            let (vals, dp) = collect_items(node, e, warnings);
            items = vals;
            data_provider = dp;
        }
    }

    let mut columns = Vec::new();
    let mut rows = Vec::new();
    collect_columns_and_rows(node, &mut columns, &mut rows, warnings);
    if columns.is_empty() && rows.is_empty() {
        if let Some(raw) = node.attr("dataProvider") {
            let raw = raw.trim();
            if !raw.is_empty() && !raw.starts_with('{') {
                let vals = parse_data_provider_attr(raw);
                if !vals.is_empty() {
                    columns.push("Item".to_string());
                    rows = vals.into_iter().map(|v| vec![v]).collect();
                    data_provider = DataProviderIr::InlineArray(
                        rows.iter().filter_map(|r| r.first().cloned()).collect(),
                    );
                    if entry.map(entry_needs_table).unwrap_or(false) {
                        warnings.push(format!(
                            "dataProvider inline array on <{}> was mapped to a single-column table skeleton",
                            node.name
                        ));
                    }
                }
            }
        } else if !items.is_empty()
            && entry
                .map(entry_needs_table)
                .unwrap_or(false)
        {
            columns.push("Item".to_string());
            rows = items.iter().cloned().map(|v| vec![v]).collect();
        }
    }

    let xml_data = collect_xml_data(node, warnings);

    let supports_items = entry.map(|e| e.supports_items).unwrap_or(false);
    let mut children = Vec::new();
    for child in &node.children {
        let child_local = child.local_name();
        match child_local {
            "Rust" | "Script" => {
                scripts.push(child.text.clone());
                continue;
            }
            "Style" => {
                warnings.push(
                    "<mx:Style> CSS is not translated by rust-mxmlc; use typed_ui style builders"
                        .to_string(),
                );
                continue;
            }
            "Metadata" | "Declarations" | "dataProvider" | "columns" | "XML" | "XMLList" => {
                continue;
            }
            _ => {}
        }
        if is_inline_tag(child_local) {
            continue;
        }
        if supports_items && is_item_child_tag(child_local) {
            continue;
        }
        if let Some(c) = parse_node(child, false, allow_custom, scripts, warnings) {
            children.push(c);
        }
    }

    Some(NodeIr {
        id: node
            .attr("id")
            .map(|v| v.trim().to_string())
            .filter(|v| !v.is_empty())
            .unwrap_or_default(),
        tag: node.name.clone(),
        catalog_tag,
        class_name,
        geometry,
        attrs: node.attrs.clone(),
        bindings,
        events,
        visible,
        enabled,
        selected,
        items,
        selected_index,
        minimum,
        maximum,
        value,
        step_size,
        selected_color,
        columns,
        rows,
        data_provider,
        source,
        xml_data,
        children,
    })
}

/// 是否是表格型组件（用于 dataProvider 数组字面量的降级规则）。
fn entry_needs_table(entry: &CatalogEntry) -> bool {
    entry.class_name.ends_with("DataGrid") || entry.class_name.ends_with("TreeGrid")
}

fn is_inline_tag(local: &str) -> bool {
    matches!(
        local,
        "String"
            | "Number"
            | "int"
            | "uint"
            | "Boolean"
            | "Object"
            | "Array"
            | "ArrayCollection"
            | "XML"
            | "XMLList"
            | "dataProvider"
            | "columns"
            | "source"
            | "items"
            | "htmlText"
            | "area"
            | "map"
            | "series"
            | "LineSeries"
            | "ColumnSeries"
            | "PieSeries"
            | "horizontalAxis"
            | "verticalAxis"
            | "horizontalAxisRenderers"
            | "verticalAxisRenderers"
            | "AxisRenderer"
            | "CategoryAxis"
            | "LinearAxis"
            | "DateTimeAxis"
            | "annotationElements"
            | "backgroundElements"
            | "calloutStroke"
            | "radialStroke"
            | "stroke"
            | "GridLines"
            | "verticalStroke"
            | "horizontalFill"
            | "horizontalAlternateFill"
            | "filters"
            | "states"
            | "transitions"
            | "effect"
            | "effectStart"
            | "effectEnd"
            | "layout"
            | "Move"
            | "Fade"
            | "Resize"
            | "Parallel"
            | "Tween"
            | "WipeDown"
            | "SolidColor"
            | "Stroke"
            | "DataGridColumn"
            | "TreeGridColumn"
            | "RadioButtonGroup"
            | "Validator"
            | "DateFormatter"
            | "HTTPService"
            | "Repeater"
    )
}

fn is_item_child_tag(local: &str) -> bool {
    matches!(
        local,
        "String"
            | "Object"
            | "Array"
            | "ArrayCollection"
            | "SuperTab"
            | "DockableToolBar"
            | "MDIWindow"
    )
}

fn is_structural_attr(attr: &str) -> bool {
    matches!(
        attr,
        "x" | "y"
            | "width"
            | "height"
            | "visible"
            | "enabled"
            | "selected"
            | "selectedIndex"
            | "minimum"
            | "maximum"
            | "value"
            | "stepSize"
            | "snapInterval"
            | "step"
            | "selectedColor"
            | "dataProvider"
            | "fontSize"
            | "columns"
            | "columnCount"
    )
}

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

fn is_event_attr(name: &str) -> bool {
    EVENT_ATTRS.contains(&name)
        || name.ends_with("Click")
        || name.ends_with("Change")
        || name.ends_with("Complete")
}

fn collect_events(node: &XmlNode, entry: Option<&'static CatalogEntry>) -> Vec<EventIr> {
    let mut events = Vec::new();
    for (k, v) in &node.attrs {
        if !is_event_attr(k) {
            continue;
        }
        let raw = v.trim().to_string();
        if raw.is_empty() {
            continue;
        }
        events.push(EventIr {
            attr: k.clone(),
            handler: parse_handler_name(&raw),
            payload: event_payload(entry, k),
            raw,
        });
    }
    events
}

fn parse_handler_name(raw: &str) -> String {
    let mut t = raw.trim();
    while t.starts_with('{') && t.ends_with('}') {
        t = t[1..t.len() - 1].trim();
    }
    let name = t
        .split(|c: char| matches!(c, '(' | ')' | ';' | ' ' | '\t' | '\n'))
        .next()
        .unwrap_or("")
        .trim();
    if name.is_empty() {
        "handler".to_string()
    } else {
        name.rsplit('.').next().unwrap_or(name).trim().to_string()
    }
}

fn event_payload(entry: Option<&'static CatalogEntry>, attr: &str) -> EventPayload {
    let kind = entry.map(|e| e.codegen_kind());
    match attr {
        "input" | "textChange" => EventPayload::String,
        "select" | "itemClick" => EventPayload::Index,
        "change" => match kind {
            Some(CodegenKind::NumericStepper) => EventPayload::Number,
            Some(CodegenKind::ColorPicker) => EventPayload::Color,
            Some(
                CodegenKind::ComboBox
                | CodegenKind::List
                | CodegenKind::ToggleButtonBar
                | CodegenKind::DataGrid,
            ) => EventPayload::Index,
            Some(CodegenKind::TextInput | CodegenKind::TextArea) => EventPayload::String,
            _ => EventPayload::None,
        },
        "colorChange" => EventPayload::Color,
        _ => EventPayload::None,
    }
}

fn collect_bindings(node: &XmlNode, _warnings: &mut Vec<String>) -> Vec<BindingIr> {
    let mut out = Vec::new();
    for (k, v) in &node.attrs {
        if k == "id" || k.starts_with("xmlns") || is_event_attr(k) {
            continue;
        }
        if let Some(expr) = parse_binding_value(v) {
            out.push(BindingIr {
                attr: k.clone(),
                expr,
            });
        }
    }
    out
}

fn parse_binding_value(raw: &str) -> Option<BindingExpr> {
    if !raw.contains('{') && !raw.contains('}') {
        return None;
    }
    let trimmed = raw.trim();
    if let Some(inner) = trimmed
        .strip_prefix("{=")
        .and_then(|s| s.strip_suffix('}'))
    {
        let expr = inner.trim();
        if !expr.is_empty() {
            return Some(BindingExpr::Raw(expr.to_string()));
        }
    }
    let mut parts: Vec<TemplatePart> = Vec::new();
    let mut lit = String::new();
    let mut rest = raw;
    loop {
        let Some(open) = rest.find('{') else {
            if rest.contains('}') {
                return Some(BindingExpr::Unsupported(raw.to_string()));
            }
            lit.push_str(rest);
            break;
        };
        let before = &rest[..open];
        if before.contains('}') {
            return Some(BindingExpr::Unsupported(raw.to_string()));
        }
        lit.push_str(before);
        let after = &rest[open + 1..];
        let Some(close) = after.find('}') else {
            return Some(BindingExpr::Unsupported(raw.to_string()));
        };
        let expr = &after[..close];
        if expr.contains('{') {
            return Some(BindingExpr::Unsupported(raw.to_string()));
        }
        if !lit.is_empty() {
            parts.push(TemplatePart::Literal(std::mem::take(&mut lit)));
        }
        let trimmed = expr.trim();
        let Some(normalized) = normalize_state_path(trimmed) else {
            return Some(BindingExpr::Unsupported(raw.to_string()));
        };
        parts.push(TemplatePart::State(normalized));
        rest = &after[close + 1..];
    }
    if !lit.is_empty() {
        parts.push(TemplatePart::Literal(lit));
    }
    match parts.len() {
        0 => Some(BindingExpr::Unsupported(raw.to_string())),
        1 => match parts.remove(0) {
            TemplatePart::State(p) => Some(BindingExpr::State(p)),
            TemplatePart::Literal(l) => Some(BindingExpr::Unsupported(l)),
        },
        _ => Some(BindingExpr::StateTemplate(parts)),
    }
}

/// 把 `{state.x}` / `{model.x}` / `{this.x}` / `{x}` 规范化到 `state.x`。
/// 带点的组件路径（例如 `{myForm.isValid}`）仍然保持 Unsupported，避免误生成 `state.myForm.isValid`。
fn normalize_state_path(expr: &str) -> Option<String> {
    let trimmed = expr.trim();
    for prefix in ["state.", "model.", "this."] {
        if let Some(rest) = trimmed.strip_prefix(prefix) {
            if !rest.is_empty() && rest.split('.').all(is_ident) {
                return Some(format!("state.{rest}"));
            }
            return None;
        }
    }
    if is_ident(trimmed) {
        return Some(format!("state.{trimmed}"));
    }
    None
}

fn is_ident(s: &str) -> bool {
    let mut chars = s.chars();
    let Some(first) = chars.next() else {
        return false;
    };
    if !(first.is_ascii_alphabetic() || first == '_') {
        return false;
    }
    chars.all(|c| c.is_ascii_alphanumeric() || c == '_')
}

fn parse_root_dimension(
    node: &XmlNode,
    name: &str,
    default: f32,
    warnings: &mut Vec<String>,
) -> f32 {
    match node.attr(name) {
        None => default,
        Some(raw) => {
            let t = raw.trim();
            if t.ends_with('%') || t.starts_with('{') {
                warnings.push(format!(
                    "Application {name}=\"{raw}\" is not a pixel size; using default {default}px for the generated program"
                ));
                return default;
            }
            match t.parse::<f32>() {
                Ok(v) if v.is_finite() && v > 0.0 => v,
                _ => {
                    warnings.push(format!(
                        "Invalid Application {name}=\"{raw}\"; using default {default}px"
                    ));
                    default
                }
            }
        }
    }
}

fn parse_dimension_attr(node: &XmlNode, name: &str, warnings: &mut Vec<String>) -> Dimension {
    match node.attr(name) {
        None => Dimension::Auto,
        Some(raw) => {
            let t = raw.trim();
            if t.starts_with('{') {
                return Dimension::Auto;
            }
            if let Some(p) = t.strip_suffix('%').and_then(|s| s.trim().parse::<f32>().ok()) {
                if p.is_finite() {
                    return Dimension::Percent(p);
                }
            }
            match t.parse::<f32>() {
                Ok(v) if v.is_finite() => Dimension::Px(v),
                _ => {
                    warnings.push(format!(
                        "Invalid {name}=\"{raw}\" on <{}>; using Auto",
                        node.name
                    ));
                    Dimension::Auto
                }
            }
        }
    }
}

fn parse_optional_f32_attr(node: &XmlNode, name: &str, warnings: &mut Vec<String>) -> Option<f32> {
    let raw = node.attr(name)?;
    let t = raw.trim();
    if t.starts_with('{') {
        return None;
    }
    match t.parse::<f32>() {
        Ok(v) if v.is_finite() => Some(v),
        _ => {
            warnings.push(format!(
                "Invalid {name}=\"{raw}\" on <{}>; ignoring",
                node.name
            ));
            None
        }
    }
}

fn parse_f64_attr(node: &XmlNode, name: &str, default: f64, warnings: &mut Vec<String>) -> f64 {
    let Some(raw) = node.attr(name) else {
        return default;
    };
    let t = raw.trim();
    if t.starts_with('{') {
        return default;
    }
    match t.parse::<f64>() {
        Ok(v) if v.is_finite() => v,
        _ => {
            warnings.push(format!(
                "Invalid {name}=\"{raw}\" on <{}>; using {default}",
                node.name
            ));
            default
        }
    }
}

fn parse_i32_attr(node: &XmlNode, name: &str, default: i32, warnings: &mut Vec<String>) -> i32 {
    let Some(raw) = node.attr(name) else {
        return default;
    };
    let t = raw.trim();
    if t.starts_with('{') {
        return default;
    }
    match t.parse::<i32>() {
        Ok(v) => v,
        Err(_) => {
            warnings.push(format!(
                "Invalid {name}=\"{raw}\" on <{}>; using {default}",
                node.name
            ));
            default
        }
    }
}

fn parse_bool_attr(node: &XmlNode, name: &str, default: bool, warnings: &mut Vec<String>) -> bool {
    let Some(raw) = node.attr(name) else {
        return default;
    };
    let t = raw.trim();
    if t.starts_with('{') {
        return default;
    }
    match t.to_ascii_lowercase().as_str() {
        "true" | "1" => true,
        "false" | "0" => false,
        _ => {
            warnings.push(format!(
                "Invalid {name}=\"{raw}\" on <{}>; using {default}",
                node.name
            ));
            default
        }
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
    if matches!(local, "Rust" | "Script" | "Style" | "Metadata" | "Declarations" | "dataProvider" | "columns") {
        return None;
    }
    let text = if !child.text.trim().is_empty() {
        child.text.trim().to_string()
    } else if let Some(v) = child
        .attr("label")
        .or_else(|| child.attr("title"))
        .or_else(|| child.attr("value"))
    {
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

fn collect_items(
    node: &XmlNode,
    entry: &CatalogEntry,
    _warnings: &mut Vec<String>,
) -> (Vec<String>, DataProviderIr) {
    let mut items = Vec::new();
    let mut data_provider = DataProviderIr::None;
    if let Some(raw) = node.attr("dataProvider") {
        let raw = raw.trim();
        if !raw.is_empty() && !raw.starts_with('{') {
            items = parse_data_provider_attr(raw);
            if !items.is_empty() {
                data_provider = DataProviderIr::InlineArray(items.clone());
            }
        }
    }
    if let Some(dp) = node.children.iter().find(|c| c.local_name() == "dataProvider") {
        items.clear();
        for c in &dp.children {
            if let Some(t) = node_item_text(c) {
                items.push(t);
            }
        }
        if !items.is_empty() {
            data_provider = DataProviderIr::ChildValues(items.clone());
        }
    }
    if items.is_empty() {
        match entry.tag {
            "mx:ComboBox" | "mx:List" | "mx:ToggleButtonBar" => {
                for c in &node.children {
                    if c.local_name() == "String" {
                        if let Some(t) = node_item_text(c) {
                            items.push(t);
                        }
                    }
                }
            }
            "flexlib:VAccordion" | "flexlib:HAccordion" | "flexlib:SuperTabNavigator"
            | "flexlib:Docker" | "flexlib:MDICanvas" | "flexlib:PopUpToolBar"
            | "flexlib:ConvertibleTreeList" => {
                for c in &node.children {
                    let local = c.local_name();
                    if matches!(
                        local,
                        "Rust" | "Script" | "Style" | "Metadata" | "Declarations" | "dataProvider" | "columns"
                    ) {
                        continue;
                    }
                    if is_item_child_tag(local) || local == "String" || local == "Object" {
                        if let Some(t) = node_item_text(c) {
                            items.push(t);
                        }
                    }
                }
            }
            _ => {}
        }
        if !items.is_empty() {
            data_provider = DataProviderIr::ChildValues(items.clone());
        }
    }
    (items, data_provider)
}

fn collect_columns_and_rows(
    node: &XmlNode,
    columns: &mut Vec<String>,
    rows: &mut Vec<Vec<String>>,
    _warnings: &mut Vec<String>,
) {
    for c in &node.children {
        if c.local_name() == "columns" {
            for col in &c.children {
                if let Some(t) = col
                    .attr("headerText")
                    .or_else(|| col.attr("dataField"))
                    .or_else(|| col.attr("label"))
                {
                    let t = t.trim();
                    if !t.is_empty() {
                        columns.push(t.to_string());
                    }
                }
            }
        }
        if c.local_name() == "dataProvider" {
            for row in &c.children {
                let vals = collect_row_values(row);
                if vals.is_empty() {
                    continue;
                }
                if columns.is_empty() && !row.attrs.is_empty() {
                    let keys: Vec<String> = row
                        .attrs
                        .iter()
                        .filter(|(k, _)| k != "id" && !k.starts_with("xmlns"))
                        .map(|(k, _)| k.clone())
                        .collect();
                    if !keys.is_empty() {
                        columns.extend(keys);
                    }
                }
                rows.push(vals);
            }
            if !rows.is_empty() {
                // data_provider is recorded on NodeIr from items or separately; rows are enough
                // for codegen to emit DataGrid data.
            }
        }
    }
}

fn collect_row_values(node: &XmlNode) -> Vec<String> {
    if !node.text.trim().is_empty() {
        return vec![node.text.trim().to_string()];
    }
    if !node.children.is_empty() {
        let mut out = Vec::new();
        for c in &node.children {
            let local = c.local_name();
            if matches!(local, "Rust" | "Script" | "Style" | "Metadata" | "Declarations") {
                continue;
            }
            let mut vals = collect_row_values(c);
            out.append(&mut vals);
        }
        if !out.is_empty() {
            return out;
        }
    }
    node.attrs
        .iter()
        .filter(|(k, _)| k != "id" && !k.starts_with("xmlns"))
        .map(|(_, v)| v.trim().to_string())
        .filter(|v| !v.is_empty())
        .collect()
}

fn collect_xml_data(node: &XmlNode, warnings: &mut Vec<String>) -> Option<String> {
    for c in &node.children {
        let local = c.local_name();
        if local == "XML" || local == "XMLList" {
            warnings.push(format!(
                "<{}/> data on <{}> is embedded as a skeleton comment; hook up a real XML/data provider manually",
                c.name, node.name
            ));
            let text = c.text.trim().to_string();
            if !text.is_empty() {
                return Some(text);
            }
        }
    }
    None
}

fn parse_source(node: &XmlNode, text_attr: &str, warnings: &mut Vec<String>) -> Option<SourceIr> {
    let raw = node
        .attr("source")
        .or_else(|| {
            if text_attr == "source" {
                node.attr(text_attr)
            } else {
                None
            }
        })?
        .trim()
        .to_string();
    if raw.is_empty() || raw.starts_with('{') {
        return None;
    }
    if let Some(embed) = raw.strip_prefix("@Embed(").and_then(|s| s.strip_suffix(')')) {
        let inner = embed.trim();
        let path = inner
            .strip_prefix("source=\"")
            .and_then(|s| s.strip_suffix('"'))
            .or_else(|| inner.strip_prefix("source='").and_then(|s| s.strip_suffix('\'')))
            .or_else(|| inner.strip_prefix('"').and_then(|s| s.strip_suffix('"')))
            .or_else(|| inner.strip_prefix('\'').and_then(|s| s.strip_suffix('\'')))
            .map(|s| s.trim().to_string())
            .filter(|s| !s.is_empty());
        warnings.push(format!(
            "Embedded resource source=\"{raw}\" on <{}> is not resolved automatically; register the bytes manually and pass {:?} to the generated component",
            node.name,
            path.as_deref().unwrap_or("")
        ));
        return Some(SourceIr {
            raw,
            embed: true,
            path,
        });
    }
    Some(SourceIr {
        raw: raw.clone(),
        embed: false,
        path: Some(raw),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_designer_like_document() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="640" height="400" backgroundColor="#ffffff">
  <mx:Rust><![CDATA[ pub fn on_click(state: &mut State) { state.count += 1.0; } ]]></mx:Rust>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="ok" x="10" y="20" width="100" height="30" label="OK" fontSize="14" click="onClick()"/>
    <mx:Label id="title" x="10" y="60" width="200" height="20" text="Count: {state.count}" fontSize="12"/>
    <mx:ComboBox id="combo" x="10" y="90" width="160" height="28" selectedIndex="1">
      <mx:dataProvider><mx:String>A</mx:String><mx:String>B</mx:String></mx:dataProvider>
    </mx:ComboBox>
    <mx:DataGrid id="grid" x="10" y="130" width="300" height="160">
      <mx:columns><mx:DataGridColumn headerText="Name" dataField="name"/><mx:DataGridColumn headerText="Value" dataField="value"/></mx:columns>
      <mx:dataProvider>
        <mx:Object name="Alpha" value="10"/>
        <mx:Object name="Beta" value="25"/>
      </mx:dataProvider>
    </mx:DataGrid>
    <mx:Image id="logo" x="320" y="20" width="64" height="64" source="@Embed('logo.png')"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        assert_eq!(doc.width, 640.0);
        assert_eq!(doc.height, 400.0);
        assert!(doc.root_is_absolute());
        let surface = doc.design_surface().expect("designSurface");
        let button = &surface.children[0];
        assert_eq!(button.tag, "mx:Button");
        assert_eq!(button.geometry.x, Some(10.0));
        assert_eq!(button.geometry.width, Dimension::Px(100.0));
        assert_eq!(button.events.len(), 1);
        assert_eq!(button.events[0].handler, "onClick");
        let label = &surface.children[1];
        assert!(matches!(
            label.binding("text").map(|b| &b.expr),
            Some(BindingExpr::StateTemplate(_))
        ));
        let combo = &surface.children[2];
        assert_eq!(combo.items, vec!["A", "B"]);
        assert_eq!(combo.selected_index, Some(1));
        let grid = &surface.children[3];
        assert_eq!(grid.columns, vec!["Name", "Value"]);
        assert_eq!(grid.rows.len(), 2);
        let image = &surface.children[4];
        assert!(image.source.as_ref().unwrap().embed);
        assert_eq!(image.source.as_ref().unwrap().path.as_deref(), Some("logo.png"));
        assert!(!doc.scripts.is_empty());
        assert!(doc.warnings.iter().any(|w| w.contains("Embedded resource")));
    }

    #[test]
    fn accepts_mx_script_as_legacy_alias_of_mx_rust() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Rust><![CDATA[ pub fn a() {} ]]></mx:Rust>
  <mx:Script><![CDATA[ pub fn b() {} ]]></mx:Script>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="ok" x="10" y="20" width="100" height="30" label="OK"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        assert_eq!(doc.scripts.len(), 2);
        assert!(doc.scripts[0].contains("fn a"));
        assert!(doc.scripts[1].contains("fn b"));
    }

    #[test]
    fn rejects_non_application_root() {
        assert!(parse_mxml("<mx:Canvas/>").is_err());
    }
}
