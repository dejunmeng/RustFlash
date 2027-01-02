//! IR → `rustflash_flex::typed_ui` Rust 源码生成。
//!
//! 生成结果是可编译的骨架：
//! - 属性字面量直接内联；
//! - `{state.count}` 简单绑定生成 `format!("{}", state.count)`，并自动在 `State` 中补字段；
//! - 事件处理器生成 `Message::Xxx` 变体；`<mx:Rust>`（兼容别名 `<mx:Script>`）中的裸 Rust
//!   源码原样嵌入生成文件，事件按函数签名接入（自由函数 / `impl State` 方法 / 零参函数），
//!   未匹配到函数或签名不兼容的处理器仍保留 `todo!()` 占位与 warning；
//! - `<mx:Rust>` 中对 `state.field` / `self.field` 的使用会补充或升级 `State` 字段类型；
//! - 复杂绑定、`@Embed(...)`、`<mx:XML>` 仍只产生头部警告注释，业务逻辑由开发者补全；
//! - 组件标签到构建器的映射来自共享 `catalog::CatalogEntry::codegen_kind()`，不在此处
//!   重复维护标签表。
//!
//! 布局策略（[`LayoutStrategy`]）：
//! - [`LayoutStrategy::Pixel`]（默认）：绝对定位容器（Application/Canvas）内优先保留
//!   `x/y/width/height`，百分比转换成 `Length::Percent`，流式容器仍按 typed_ui 布局；
//! - [`LayoutStrategy::Flow`]：容器布局优先，忽略流式容器子元素的 `x/y`，`width/height="100%"`
//!   映射成 `Length::Fill`。Canvas 是绝对定位容器，两种策略下都保留其子元素坐标。

use std::collections::HashMap;

use crate::script::{HandlerLookup, RustScript, RustTy, StateField};
use crate::ir::{
    BindingExpr, DataProviderIr, Dimension, DocumentIr, EventPayload, NodeIr, TemplatePart,
};
use rustflash_flex::markup::catalog::{CatalogEntry, CodegenKind};

/// MXML 几何语义到 `typed_ui` 布局约束的优先级策略。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutStrategy {
    /// 优先保留像素几何：Application/Canvas 内 `x/y/width/height` 原样映射。
    Pixel,
    /// 优先使用容器布局：流式容器忽略子元素 `x/y`，100% 尺寸映射为 `Length::Fill`。
    Flow,
}

impl LayoutStrategy {
    pub fn parse(raw: &str) -> Option<Self> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "pixel" | "pixels" | "absolute" | "preserve" => Some(LayoutStrategy::Pixel),
            "flow" | "layout" | "flex" => Some(LayoutStrategy::Flow),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            LayoutStrategy::Pixel => "preserve-pixels",
            LayoutStrategy::Flow => "flow-layout",
        }
    }
}

/// 代码生成选项。
#[derive(Clone, Debug)]
pub struct GenerateOptions {
    pub layout: LayoutStrategy,
    /// 写进生成文件头部的来源名称（通常是 MXML 文件名）。
    pub source_name: Option<String>,
    /// 是否附加生成警告列表（默认 true）。
    pub include_warnings: bool,
    /// 组件模式：复用应用侧 `State` 类型（例如 `crate::app::State`），只生成 `view` 与 `<mx:Rust>`。
    pub component_state: Option<String>,
    /// 组件模式：复用应用侧 `Message` 类型（例如 `crate::app::Message`）。
    pub component_message: Option<String>,
}

impl GenerateOptions {
    pub fn is_component_mode(&self) -> bool {
        self.component_state.is_some() && self.component_message.is_some()
    }
}

impl Default for GenerateOptions {
    fn default() -> Self {
        Self {
            layout: LayoutStrategy::Pixel,
            source_name: None,
            include_warnings: true,
            component_state: None,
            component_message: None,
        }
    }
}

/// 从 IR 生成一个自包含的 Rust 模块骨架。
pub fn generate_rust(doc: &DocumentIr, options: &GenerateOptions) -> String {
    generate_rust_with_warnings(doc, options).0
}

/// 与 [`generate_rust`] 相同，同时返回 MXML/脚本翻译产生的警告列表。
pub fn generate_rust_with_warnings(
    doc: &DocumentIr,
    options: &GenerateOptions,
) -> (String, Vec<String>) {
    let mut ctx = Ctx {
        doc,
        options,
        state_fields: Vec::new(),
        variants: Vec::new(),
        warnings: Vec::new(),
        rust_script: RustScript::default(),
        reactive_plans: Vec::new(),
        reactive_node_keys: HashMap::new(),
        reactive_all_supported: true,
    };
    let root_expr = ctx.emit_root();
    let (rust_script, script_warnings) =
        RustScript::analyze(&ctx.doc.scripts, &mut ctx.state_fields);
    ctx.rust_script = rust_script;
    for w in script_warnings {
        ctx.warn(w);
    }
    if !options.is_component_mode() {
        let variants_snapshot: Vec<(String, EventPayload)> = ctx
            .variants
            .iter()
            .map(|v| (v.handler.clone(), v.payload))
            .collect();
        for (handler, payload) in variants_snapshot {
            if let HandlerLookup::Incompatible(reason) = ctx.rust_script.resolve(&handler, payload) {
                ctx.warn(format!(
                    "Event handler `{handler}` was found in <mx:Rust> but cannot be wired: {reason}; emitting todo!()"
                ));
            }
        }
    }
    let warnings = ctx.collect_warnings();
    let output = ctx.build_output(root_expr);
    (output, warnings)
}

#[derive(Clone)]
struct Variant {
    name: String,
    handler: String,
    payload: EventPayload,
}

/// One generated `Program::bind` target: a keyed node whose text/value comes
/// from a simple state binding. Only emitted into `program()` when every
/// binding in the document is covered, so reactive mode never skips unbound
/// dynamic content.
#[derive(Clone, Debug)]
struct ReactivePlan {
    key: String,
    /// Direct `{state.x}` path, or `None` for a template binding.
    path: String,
    template: Option<Vec<TemplatePart>>,
    input: bool,
    /// Root State fields this binding reads; used to build directed push masks.
    fields: Vec<String>,
}

struct Ctx<'a> {
    doc: &'a DocumentIr,
    options: &'a GenerateOptions,
    state_fields: Vec<StateField>,
    variants: Vec<Variant>,
    warnings: Vec<String>,
    rust_script: RustScript,
    reactive_plans: Vec<ReactivePlan>,
    reactive_node_keys: HashMap<usize, String>,
    reactive_all_supported: bool,
}

impl<'a> Ctx<'a> {
    // ------------------------------------------------------------------
    // 根与节点输出
    // ------------------------------------------------------------------

    fn emit_root(&mut self) -> String {
        let root = self.doc.root.clone();
        if self.options.is_component_mode()
            && root.tag.rsplit(':').next().unwrap_or(&root.tag) != "Application"
        {
            return self.emit_node(&root, false, 1);
        }
        let root = &self.doc.root;
        if !root.bindings.is_empty() {
            self.reactive_all_supported = false;
        }
        if self.doc.root_is_absolute() {
            let children: Vec<NodeIr> = if let Some(surface) = self.doc.design_surface() {
                if !surface.bindings.is_empty() {
                    self.reactive_all_supported = false;
                }
                if !surface.events.is_empty() {
                    self.warn(format!(
                        "Events on the designSurface Canvas (<{}>) are not attached to the generated root",
                        surface.tag
                    ));
                }
                surface.children.clone()
            } else {
                root.children.clone()
            };
            let mut child_exprs = Vec::new();
            for child in &children {
                child_exprs.push(self.emit_node(child, true, 2));
            }
            let mut expr = format!("canvas({})", vec_code(&child_exprs, 1, 0));
            // 与 MXML 运行时 designSurface（width/height=100%）保持一致：根 Canvas
            // 填满 Program::new_sized 窗口，而不是写死像素显式尺寸。
            expr.push_str(".size(Length::Percent(100.0), Length::Percent(100.0))");
            if let Some(bg) = self.doc.background.as_deref() {
                if let Some(color) = color_expr(bg, &mut self.warnings) {
                    expr.push_str(&format!(".background({})", color));
                }
            } else if let Some(surface) = self.doc.design_surface() {
                if let Some(bg) = surface.attr("backgroundColor") {
                    if let Some(color) = color_expr(bg, &mut self.warnings) {
                        expr.push_str(&format!(".background({})", color));
                    }
                }
            }
            expr.push_str(&self.container_style_chain(root, false));
            expr
        } else {
            let horizontal = root
                .attr("layout")
                .map(|v| matches!(v.trim().to_ascii_lowercase().as_str(), "horizontal" | "hbox"))
                .unwrap_or(false)
                || root
                    .entry()
                    .map(|e| e.tag == "mx:HBox")
                    .unwrap_or(false);
            let mut child_exprs = Vec::new();
            for child in &root.children {
                child_exprs.push(self.emit_node(child, false, 2));
            }
            let builder = if horizontal { "row" } else { "column" };
            let mut expr = format!("{}({})", builder, vec_code(&child_exprs, 1, 0));
            if let Some(bg) = self.doc.background.as_deref() {
                if let Some(color) = color_expr(bg, &mut self.warnings) {
                    expr.push_str(&format!(".background({})", color));
                }
            }
            expr.push_str(&self.container_style_chain(root, false));
            expr
        }
    }

    fn emit_node(&mut self, node: &NodeIr, parent_abs: bool, indent: usize) -> String {
        let entry = node.entry();
        let kind = entry.map(|e| e.codegen_kind());
        self.note_node_bindings(node, entry, kind);
        let children_abs = kind == Some(CodegenKind::Canvas);
        let mut children_exprs = Vec::new();
        for child in &node.children {
            children_exprs.push(self.emit_node(child, children_abs, indent + 1));
        }
        let children_vec = vec_code(&children_exprs, indent + 1, indent);
        if self.options.is_component_mode() && entry.is_none() && !matches!(
            node.tag.rsplit(':').next().unwrap_or(&node.tag),
            "Application" | "ControlBar" | "ApplicationControlBar"
        ) {
            let local = node.tag.rsplit(':').next().unwrap_or(&node.tag);
            let sanitized: String = local
                .chars()
                .map(|c| if c.is_ascii_alphanumeric() || c == '_' { c } else { '_' })
                .collect();
            let mut expr = format!("__mxml_element_{}(state)", sanitized);
            expr.push_str(&self.node_style_chain(node, parent_abs));
            expr.push_str(&self.node_events_chain(node));
            return expr;
        }
        let mut expr = match kind {
            Some(CodegenKind::Text) => {
                let attr = entry.map(|e| e.text_prop).unwrap_or("text");
                format!("text({})", self.string_prop_expr(node, attr, ""))
            }
            Some(CodegenKind::Button) => {
                let attr = entry.map(|e| e.text_prop).unwrap_or("label");
                let label = self.string_prop_expr(node, attr, "");
                let selected = self.bool_prop_expr(node, "selected", node.selected.unwrap_or(false));
                match selected {
                    Some(v) => format!("button({}).selected({})", label, v),
                    None => format!("button({})", label),
                }
            }
            Some(CodegenKind::CheckBox) => {
                let attr = entry.map(|e| e.text_prop).unwrap_or("label");
                let label = self.string_prop_expr(node, attr, "");
                let state = self
                    .bool_prop_expr(node, "selected", node.selected.unwrap_or(false))
                    .unwrap_or_else(|| node.selected.unwrap_or(false).to_string());
                format!("checkbox({}).checked({})", label, state)
            }
            Some(CodegenKind::RadioButton) => {
                let attr = entry.map(|e| e.text_prop).unwrap_or("label");
                let label = self.string_prop_expr(node, attr, "");
                let state = self
                    .bool_prop_expr(node, "selected", node.selected.unwrap_or(false))
                    .unwrap_or_else(|| node.selected.unwrap_or(false).to_string());
                format!("radio({}).selected({})", label, state)
            }
            Some(CodegenKind::TextInput) => self.text_input_expr(node, entry, false),
            Some(CodegenKind::TextArea) => self.text_input_expr(node, entry, true),
            Some(CodegenKind::ComboBox) => {
                let idx = normalized_combo_index(node);
                format!(
                    "combo_box({}, {})",
                    self.items_expr(node),
                    idx
                )
            }
            Some(CodegenKind::List) => {
                let idx = selected_option_index(node, self.options.layout);
                format!("list({}, {})", self.items_expr(node), idx)
            }
            Some(CodegenKind::ToggleButtonBar) => {
                let idx = selected_option_index(node, self.options.layout);
                format!("toggle_button_bar({}, {})", self.items_expr(node), idx)
            }
            Some(CodegenKind::DataGrid) => {
                let columns = self.render_columns(node);
                let rows = self.render_rows(node);
                let selected = selected_row_option(node);
                format!("data_grid({}, {}, {})", columns, rows, selected)
            }
            Some(CodegenKind::NumericStepper) => {
                let e = entry.unwrap();
                let min = node.minimum.unwrap_or(e.default_min);
                let max = node.maximum.unwrap_or(e.default_max).max(min);
                let step = node.step_size.unwrap_or(e.default_step).max(f64::EPSILON);
                let val = node.value.unwrap_or(e.default_value).clamp(min, max);
                format!(
                    "numeric_stepper({}, {}, {}, {})",
                    f64_lit(val),
                    f64_lit(min),
                    f64_lit(max),
                    f64_lit(step)
                )
            }
            Some(CodegenKind::ColorPicker) => {
                let hex = node
                    .selected_color
                    .as_deref()
                    .or_else(|| entry.map(|e| e.default_color))
                    .unwrap_or("#ffffff");
                let color = color_expr(hex, &mut self.warnings).unwrap_or_else(|| "rgb(255, 255, 255)".into());
                format!("color_picker({})", color)
            }
            Some(CodegenKind::Panel) => {
                let title = self.title_prop_expr(node, entry, "title", "Panel");
                format!("panel({}, {})", title, children_vec)
            }
            Some(CodegenKind::TitleWindow) => {
                let title = self.title_prop_expr(node, entry, "title", "Title Window");
                format!("title_window({}, {})", title, children_vec)
            }
            Some(CodegenKind::VBox) => format!("column({})", children_vec),
            Some(CodegenKind::HBox) => format!("row({})", children_vec),
            Some(CodegenKind::Canvas) => format!("canvas({})", children_vec),
            Some(CodegenKind::Form) => format!("form({})", children_vec),
            Some(CodegenKind::FormItem) => {
                let label = self.title_prop_expr(node, entry, "label", "Field");
                format!("form_item({}, {})", label, children_vec)
            }
            Some(CodegenKind::Tile) => {
                let cols = node
                    .attr("columns")
                    .or_else(|| node.attr("columnCount"))
                    .and_then(|v| v.trim().parse::<usize>().ok())
                    .unwrap_or(2)
                    .max(1);
                format!("tile({}, {})", cols, children_vec)
            }
            Some(CodegenKind::ViewStack) => {
                let idx = node.selected_index.unwrap_or(0).max(0) as usize;
                format!("view_stack({}, {})", idx, children_vec)
            }
            Some(CodegenKind::Box) => {
                let horizontal = node
                    .attr("direction")
                    .map(|v| v.eq_ignore_ascii_case("horizontal"))
                    .unwrap_or(false);
                if horizontal {
                    format!("row({})", children_vec)
                } else {
                    format!("column({})", children_vec)
                }
            }
            Some(CodegenKind::ApplicationControlBar) => {
                format!("application_control_bar({})", children_vec)
            }
            Some(CodegenKind::VRule) => "vruler()".into(),
            Some(CodegenKind::Spacer) => "space()".into(),
            Some(CodegenKind::Custom) => {
                let comp = self.custom_component_expr(node, entry);
                if node.children.is_empty() {
                    format!("custom({})", comp)
                } else {
                    format!("custom_with({}, {})", comp, children_vec)
                }
            }
            None => {
                let local = node.tag.rsplit(':').next().unwrap_or(&node.tag);
                match local {
                    "ControlBar" => format!("control_bar({})", children_vec),
                    "ApplicationControlBar" => {
                        format!("application_control_bar({})", children_vec)
                    }
                    _ => {
                        self.warn(format!("Unhandled element <{}> generated as empty text", node.tag));
                        "text(\"\")".into()
                    }
                }
            }
        };
        expr.push_str(&self.node_style_chain(node, parent_abs));
        expr.push_str(&self.node_events_chain(node));
        expr
    }

    fn text_input_expr(&mut self, node: &NodeIr, entry: Option<&'static CatalogEntry>, multiline: bool) -> String {
        let prompt_attr = entry.map(|e| e.prompt_prop).unwrap_or("prompt");
        let prompt = if prompt_attr.is_empty() {
            rust_string("")
        } else {
            self.string_prop_expr(node, prompt_attr, "")
        };
        let text_attr = entry.map(|e| e.text_prop).unwrap_or("text");
        let text = self.string_prop_expr(node, text_attr, "");
        let builder = if multiline { "text_area" } else { "text_input" };
        format!("{}({}).value({})", builder, prompt, text)
    }

    fn title_prop_expr(
        &mut self,
        node: &NodeIr,
        entry: Option<&'static CatalogEntry>,
        fallback_attr: &str,
        default_literal: &str,
    ) -> String {
        let attr = entry
            .map(|e| e.text_prop)
            .filter(|p| !p.is_empty())
            .unwrap_or(fallback_attr);
        let fallback = entry.map(|e| e.default_text).unwrap_or(default_literal);
        self.string_prop_expr(node, attr, fallback)
    }

    fn items_expr(&mut self, node: &NodeIr) -> String {
        if let Some(binding) = node.binding("dataProvider") {
            match &binding.expr {
                BindingExpr::State(path) => {
                    self.remember_state_path_typed(path, RustTy::VecString);
                    return format!("{}.clone()", path);
                }
                BindingExpr::StateTemplate(parts) => {
                    self.warn(format!(
                        "Template binding dataProvider on <{}> is not supported; using literal items",
                        node.tag
                    ));
                    let _ = parts;
                }
                BindingExpr::Raw(expr) => return format!("({}).clone()", expr),
                BindingExpr::Unsupported(raw) => {
                    self.warn(format!(
                        "Binding dataProvider=\"{}\" on <{}> is not translated; using literal items",
                        raw, node.tag
                    ));
                }
            }
        }
        array_literal(&node.items)
    }

    fn render_columns(&mut self, node: &NodeIr) -> String {
        array_literal(&node.columns)
    }

    fn render_rows(&mut self, node: &NodeIr) -> String {
        if node.rows.is_empty() {
            return "Vec::<Vec<String>>::new()".into();
        }
        let rows: Vec<String> = node
            .rows
            .iter()
            .map(|row| array_literal(row))
            .collect();
        format!("[{}]", rows.join(", "))
    }

    // ------------------------------------------------------------------
    // custom 组件构造
    // ------------------------------------------------------------------

    fn custom_component_expr(&mut self, node: &NodeIr, entry: Option<&'static CatalogEntry>) -> String {
        let Some(entry) = entry else {
            return "rustflash_flex::mx::core::UIComponent::new()".into();
        };
        let text_attr = entry.text_prop;
        let text = if text_attr.is_empty() {
            rust_string("")
        } else {
            self.string_prop_expr(node, text_attr, "")
        };
        let prompt_attr = entry.prompt_prop;
        let prompt = if prompt_attr.is_empty() {
            rust_string("")
        } else {
            self.string_prop_expr(node, prompt_attr, "")
        };
        let font_size = node
            .attr("fontSize")
            .and_then(|v| v.trim().parse::<f32>().ok())
            .unwrap_or(12.0);
        let fs = f32_lit(font_size);
        let (rw, rh) = resolved_geometry(node, self.doc);
        let wl = f32_lit(rw);
        let hl = f32_lit(rh);
        let items = string_vec(&node.items);
        let selected = node.selected_index.unwrap_or(0).max(0) as usize;
        let sel_i32 = node.selected_index.unwrap_or(0);
        match entry.class_name {
            "flexlib.controls.CanvasButton" => format!(
                "{{ let mut c = rustflash_flex::flexlib::CanvasButton::new().with_label({}); c.font_size = {}; c }}",
                text, fs
            ),
            "flexlib.controls.PromptingTextInput" => format!(
                "{{ let mut c = rustflash_flex::flexlib::PromptingTextInput::new().with_prompt({}); c.text = {}.to_string(); c.font_size = {}; c }}",
                prompt, text, fs
            ),
            "flexlib.controls.PromptingTextArea" => format!(
                "{{ let mut c = rustflash_flex::flexlib::PromptingTextArea::new().with_prompt({}); c.text = {}.to_string(); c.font_size = {}; c }}",
                prompt, text, fs
            ),
            "flexlib.controls.HSlider" | "flexlib.controls.VSlider" => {
                let min = node.minimum.unwrap_or(entry.default_min) as f32;
                let max = node.maximum.unwrap_or(entry.default_max) as f32;
                let val = node.value.unwrap_or(entry.default_value) as f32;
                let step = node.step_size.unwrap_or(entry.default_step) as f32;
                let wrap = if entry.class_name.ends_with("HSlider") {
                    "rustflash_flex::flexlib::HSlider"
                } else {
                    "rustflash_flex::flexlib::VSlider"
                };
                format!(
                    "{{ let mut base = rustflash_flex::flexlib::baseClasses::SliderBase::new({}, {}, {}); base.snap_interval = {}; let mut c = {wrap}::new(); c.inner.base = base; c }}",
                    f32_lit(min),
                    f32_lit(max),
                    f32_lit(val),
                    f32_lit(step)
                )
            }
            "flexlib.controls.Highlighter" => format!(
                "{{ let mut c = rustflash_flex::flexlib::Highlighter::new_for({}, 0xFFFFCC00, 0.0, 0.0); c.font_size = {}; c.search_text = {}.to_string(); c.recompute(); c }}",
                text, fs, prompt
            ),
            "flexlib.containers.WindowShade" => format!(
                "{{ let mut c = rustflash_flex::flexlib::WindowShade::new({}); c.opened = true; c }}",
                text
            ),
            "flexlib.containers.VAccordion" => format!(
                "{{ let mut c = rustflash_flex::flexlib::VAccordion::new(); let items = {items}; let n = items.len().max(1) as f32; let header = c.base.header_height; let content_h: f32 = ({hl}_f32 - header * n - 4.0).max(8.0); let content_w: f32 = ({wl}_f32 - 8.0).max(40.0); for item in items {{ c.add_panel(item.to_string(), content_w, content_h); }} let count = c.base.num_panels(); if count > 0 {{ let idx = {sel_i32}.clamp(0, (count - 1) as i32) as usize; c.select(idx); }} c }}"
            ),
            "flexlib.containers.HAccordion" => format!(
                "{{ let mut c = rustflash_flex::flexlib::HAccordion::new(); let items = {items}; let n = items.len().max(1) as f32; let header = c.base.header_height; let content_w: f32 = ({wl}_f32 - header * n - 4.0).max(8.0); let content_h: f32 = ({hl}_f32 - 8.0).max(20.0); for item in items {{ c.add_panel(item.to_string(), content_w, content_h); }} let count = c.base.num_panels(); if count > 0 {{ let idx = {sel_i32}.clamp(0, (count - 1) as i32) as usize; c.select(idx); }} c }}"
            ),
            "flexlib.containers.SuperTabNavigator" => format!(
                "{{ let mut c = rustflash_flex::flexlib::SuperTabNavigator::new().with_tabs({items}); c.content_height = ({hl} - c.tab_height - 2.0).max(0.0); let count = c.tabs.len(); if count > 0 {{ let idx = {sel_i32}.clamp(0, (count - 1) as i32) as usize; c.select(idx); }} c }}"
            ),
            "flexlib.containers.Docker" => format!(
                "{{ let mut c = rustflash_flex::flexlib::Docker::new().with_items({items}); let count = c.items.len(); if count > 0 {{ c.active_index = {sel_i32}.clamp(0, (count - 1) as i32) as usize; }} c }}"
            ),
            "flexlib.containers.MDIWindow" => format!(
                "{{ let mut c = rustflash_flex::flexlib::MDIWindow::new({}); c.x = {}; c.y = {}; c.width = {}; c.height = {}; c }}",
                text,
                f32_lit(node.geometry.x.unwrap_or(0.0)),
                f32_lit(node.geometry.y.unwrap_or(0.0)),
                wl,
                hl
            ),
            "flexlib.containers.MDICanvas" => format!(
                "{{ let mut c = rustflash_flex::flexlib::MDICanvas::new().with_windows({items}); let count = c.windows.len(); if count > 0 {{ let idx = {sel_i32}.clamp(0, (count - 1) as i32) as usize; c.select(idx); }} c }}"
            ),
            "flexlib.containers.FlowBox" => "rustflash_flex::flexlib::FlowBox::new()".into(),
            "flexlib.containers.FlowContainer" => "rustflash_flex::flexlib::FlowContainer::new()".into(),
            "flexlib.containers.PopUpToolBar" => format!(
                "{{ let mut c = rustflash_flex::flexlib::PopUpToolBar::new().with_items({items}); c.open = true; let count = c.items.len(); if count > 0 {{ c.selected = Some({selected}.min(count - 1)); }} c }}"
            ),
            "flexlib.containers.ConvertibleTreeList" => format!(
                "{{ let mut c = rustflash_flex::flexlib::ConvertibleTreeList::new().with_items({items}); let count = c.items.len(); if count > 0 {{ let idx = {sel_i32}.clamp(0, (count - 1) as i32) as usize; c.select(idx); }} c.expanded = true; c }}"
            ),
            "flexlib.controls.IconLoader" => format!(
                "{{ let mut c = rustflash_flex::flexlib::IconLoader::new().with_source({}); c.default_size = {}; c }}",
                text,
                f32_lit(rw.min(rh).max(16.0))
            ),
            "flexlib.controls.Fire" => {
                "{ let mut c = rustflash_flex::flexlib::Fire::new(); c.initialize(); c.start_burning(); c }".into()
            }
            "flexlib.controls.Base64Image" => "rustflash_flex::flexlib::Base64Image::new()".into(),
            "flexlib.controls.TreeGrid" => {
                let cols = if node.columns.is_empty() {
                    String::new()
                } else {
                    format!(" c.columns = {};", string_vec(&node.columns))
                };
                let rows = if node.rows.is_empty() {
                    String::new()
                } else {
                    let parts: Vec<String> = node.rows.iter().map(|row| string_vec(row)).collect();
                    format!(
                        " c.rows = vec![{}]; c.depths = vec![0; c.rows.len()]; c.selected_row = Some(0); if !c.rows.is_empty() {{ c.open_item_at(0); }}",
                        parts.join(", ")
                    )
                };
                format!(
                    "{{ let mut c = rustflash_flex::flexlib::TreeGrid::new();{cols}{rows} c }}"
                )
            }
            "flexlib.controls.DataGrid" => {
                let cols = if node.columns.is_empty() {
                    String::new()
                } else {
                    let parts: Vec<String> = node
                        .columns
                        .iter()
                        .enumerate()
                        .map(|(i, c)| {
                            format!(
                                "rustflash_flex::flexlib::DataGridColumn::new({}, \"col{}\")",
                                rust_string(c),
                                i
                            )
                        })
                        .collect();
                    format!(" c.columns = vec![{}];", parts.join(", "))
                };
                let rows = if node.rows.is_empty() {
                    String::new()
                } else {
                    let parts: Vec<String> = node
                        .rows
                        .iter()
                        .map(|row| {
                            let fields: Vec<String> = row
                                .iter()
                                .enumerate()
                                .map(|(i, v)| {
                                    format!("(\"col{}\", {})", i, rust_string(v))
                                })
                                .collect();
                            format!(
                                "rustflash_flex::flexlib::row_of(&[{}])",
                                fields.join(", ")
                            )
                        })
                        .collect();
                    format!(" c.rows = vec![{}]; c.selected_row = Some(0);", parts.join(", "))
                };
                format!(
                    "{{ let mut c = rustflash_flex::flexlib::DataGrid::new();{cols}{rows} c }}"
                )
            }
            "mx.controls.Image" => {
                let source = if let Some(src) = &node.source {
                    let path = src.path.as_deref().unwrap_or(&src.raw);
                    rust_string(path).to_string()
                } else {
                    let attr = if entry.text_prop.is_empty() { "source" } else { entry.text_prop };
                    self.string_prop_expr(node, attr, "")
                };
                format!(
                    "{{ let mut c = rustflash_flex::mx::controls::Image::new(); c.source = {}.to_string(); c.width = {}; c.height = {}; c }}",
                    source, wl, hl
                )
            }
            "mx.charts.Chart" => format!(
                "{{ let mut c = rustflash_flex::mx::controls::Chart::new(\"mx.charts.Chart\"); c.title = {}.to_string(); c }}",
                text
            ),
            "mx.charts.Legend" => format!(
                "{{ let mut c = rustflash_flex::mx::controls::Legend::default(); c.label = {}.to_string(); c }}",
                text
            ),
            // 其余自定义/目录外情况：使用通用占位文本，确保生成代码可编译并留下明显 TODO。
            _ => {
                self.warn(format!(
                    "No typed_ui constructor mapping for <{}> ({})",
                    node.tag, entry.class_name
                ));
                format!("rustflash_flex::core::UIComponent::new()").to_string()
            }
        }
    }

    // ------------------------------------------------------------------
    // 样式与事件链
    // ------------------------------------------------------------------

    /// Inspect a node's bindings for reactive coverage. Supported bindings
    /// target text/value properties of simple controls; anything else disables
    /// reactive mode for the whole generated program.
    fn note_node_bindings(
        &mut self,
        node: &NodeIr,
        entry: Option<&'static CatalogEntry>,
        kind: Option<CodegenKind>,
    ) {
        if node.bindings.is_empty() {
            return;
        }
        let supported_kind = matches!(
            kind,
            Some(
                CodegenKind::Text
                    | CodegenKind::Button
                    | CodegenKind::CheckBox
                    | CodegenKind::RadioButton
                    | CodegenKind::TextInput
                    | CodegenKind::TextArea
                    | CodegenKind::Panel
                    | CodegenKind::TitleWindow
                    | CodegenKind::FormItem
            )
        );
        let fallback_attr = match kind {
            Some(CodegenKind::Text) => "text",
            Some(CodegenKind::Button | CodegenKind::CheckBox | CodegenKind::RadioButton) => "label",
            Some(CodegenKind::Panel | CodegenKind::TitleWindow) => "title",
            Some(CodegenKind::FormItem) => "label",
            _ => "text",
        };
        let text_attr = entry
            .map(|e| e.text_prop)
            .filter(|p| !p.is_empty())
            .unwrap_or(fallback_attr);
        let input = matches!(kind, Some(CodegenKind::TextInput | CodegenKind::TextArea));
        let all_here_supported = supported_kind
            && node.bindings.iter().all(|b| {
                b.attr == text_attr
                    && matches!(b.expr, BindingExpr::State(_) | BindingExpr::StateTemplate(_))
            });
        if !all_here_supported {
            self.reactive_all_supported = false;
            return;
        }
        for binding in &node.bindings {
            let (path, template) = match &binding.expr {
                BindingExpr::State(path) => (path.clone(), None),
                BindingExpr::StateTemplate(parts) => (String::new(), Some(parts.clone())),
                BindingExpr::Unsupported(_) | BindingExpr::Raw(_) => unreachable!(),
            };
            let mut fields = Vec::new();
            if !path.is_empty() {
                if let Some(field) = state_root_field(&path) {
                    fields.push(field.to_string());
                }
            }
            if let Some(parts) = &template {
                for part in parts {
                    if let TemplatePart::State(p) = part {
                        if let Some(field) = state_root_field(p) {
                            if !fields.iter().any(|f| f == field) {
                                fields.push(field.to_string());
                            }
                        }
                    }
                }
            }
            let key = if !node.id.is_empty() {
                node.id.clone()
            } else {
                let key = format!("__mxml_{}", self.reactive_plans.len());
                self.reactive_node_keys
                    .insert(node as *const NodeIr as usize, key.clone());
                key
            };
            self.reactive_plans.push(ReactivePlan {
                key,
                path,
                template,
                input,
                fields,
            });
        }
    }

    fn node_style_chain(&mut self, node: &NodeIr, parent_abs: bool) -> String {
        let mut out = String::new();
        if matches!(node.binding("visible").map(|b| &b.expr), Some(BindingExpr::Raw(_))) {
            if let Some(expr) = self.bool_prop_expr(node, "visible", true) {
                out.push_str(&format!(".visible({})", expr));
            }
        }
        if !node.id.is_empty() {
            out.push_str(&format!(".key({})", rust_string(&node.id)));
        } else if let Some(key) = self.reactive_node_keys.get(&(node as *const NodeIr as usize)) {
            out.push_str(&format!(".key({})", rust_string(key)));
        }
        if let Some(fs) = node
            .attr("fontSize")
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
        {
            out.push_str(&format!(".font_size({})", f32_lit(fs)));
        }
        if let Some(expr) = dimension_expr(node.geometry.width, self.options.layout) {
            out.push_str(&format!(".width({})", expr));
        }
        if let Some(expr) = dimension_expr(node.geometry.height, self.options.layout) {
            out.push_str(&format!(".height({})", expr));
        }
        if parent_abs && node.geometry.has_xy() {
            out.push_str(&format!(
                ".position({}, {})",
                f32_lit(node.geometry.x.unwrap_or(0.0)),
                f32_lit(node.geometry.y.unwrap_or(0.0))
            ));
        }
        out.push_str(&self.container_style_chain(node, true));
        out
    }

    fn container_style_chain(&mut self, node: &NodeIr, include_visible: bool) -> String {
        let mut out = String::new();
        if include_visible && !node.visible {
            out.push_str(".visible(false)");
        }
        if include_visible {
            if let Some(bg) = node.attr("backgroundColor") {
                if let Some(color) = color_expr(bg, &mut self.warnings) {
                    out.push_str(&format!(".background({})", color));
                }
            }
        }
        if let Some(color_raw) = node.attr("color") {
            if let Some(color) = color_expr(color_raw, &mut self.warnings) {
                out.push_str(&format!(".text_color({})", color));
            }
        }
        if let Some(icon) = node.attr("icon") {
            let icon = icon.trim();
            if !icon.is_empty() && !icon.starts_with('@') && !icon.starts_with('{') {
                out.push_str(&format!(".icon({})", rust_string(icon)));
            }
        }
        if let Some(align_raw) = node.attr("textAlign") {
            let align = match align_raw.trim().to_ascii_lowercase().as_str() {
                "center" => Some("Center"),
                "right" => Some("End"),
                "left" => Some("Left"),
                _ => None,
            };
            if let Some(align) = align {
                out.push_str(&format!(".text_align(Align::{})", align));
            }
        }
        if let Some(color_raw) = node.attr("borderColor") {
            if let Some(color) = color_expr(color_raw, &mut self.warnings) {
                out.push_str(&format!(".border_color({})", color));
            }
        }
        if let Some(radius) = node
            .attr("cornerRadius")
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
        {
            out.push_str(&format!(".corner_radius({})", f32_lit(radius)));
        }
        if let Some(alpha) = node
            .attr("backgroundAlpha")
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite())
        {
            out.push_str(&format!(".opacity({})", f32_lit(alpha.clamp(0.0, 1.0))));
        }
        if let Some(style) = node.attr("borderStyle") {
            let border = !style.eq_ignore_ascii_case("none");
            out.push_str(&format!(".border({})", border));
        }
        if let Some(raw) = node.attr("padding") {
            if let Some(px) = raw.trim().parse::<f32>().ok().filter(|v| v.is_finite()) {
                out.push_str(&format!(".padding({})", f32_lit(px)));
            }
        } else {
            let all = node.attr("padding");
            let p = |name: &str, fallback: Option<&str>| -> Option<f32> {
                node.attr(name)
                    .map(|v| v.to_string())
                    .or_else(|| fallback.map(|s| s.to_string()))
                    .and_then(|v| v.trim().parse::<f32>().ok())
                    .filter(|v| v.is_finite())
                    .or_else(|| {
                        all.and_then(|v| v.trim().parse::<f32>().ok())
                            .filter(|v| v.is_finite())
                    })
            };
            let top = p("paddingTop", None);
            let right = p("paddingRight", None);
            let bottom = p("paddingBottom", None);
            let left = p("paddingLeft", None);
            if top.is_some() || right.is_some() || bottom.is_some() || left.is_some() {
                let t = top.unwrap_or(0.0);
                let r = right.unwrap_or(0.0);
                let b = bottom.unwrap_or(0.0);
                let l = left.unwrap_or(0.0);
                if (t - r).abs() < 0.001 && (t - b).abs() < 0.001 && (t - l).abs() < 0.001 {
                    out.push_str(&format!(".padding({})", f32_lit(t)));
                } else {
                    out.push_str(&format!(
                        ".padding_each({}, {}, {}, {})",
                        f32_lit(t),
                        f32_lit(r),
                        f32_lit(b),
                        f32_lit(l)
                    ));
                }
            }
        }
        let gap = node
            .attr("verticalGap")
            .or_else(|| node.attr("horizontalGap"))
            .and_then(|v| v.trim().parse::<f32>().ok())
            .filter(|v| v.is_finite());
        if let Some(gap) = gap {
            out.push_str(&format!(".spacing({})", f32_lit(gap)));
        }
        if let Some(h) = node.attr("horizontalAlign") {
            if let Some(align) = align_h(h) {
                out.push_str(&format!(".align_x(Align::{})", align));
            }
        }
        if let Some(v) = node.attr("verticalAlign") {
            if let Some(align) = align_v(v) {
                out.push_str(&format!(".align_y(Align::{})", align));
            }
        }
        for (attr, method) in [("minWidth", "min_width"), ("maxWidth", "max_width")] {
            if let Some(v) = node
                .attr(attr)
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|v| v.is_finite())
            {
                out.push_str(&format!(".{}({})", method, f32_lit(v)));
            }
        }
        for (attr, method) in [("minHeight", "min_height"), ("maxHeight", "max_height")] {
            if let Some(v) = node
                .attr(attr)
                .and_then(|v| v.trim().parse::<f32>().ok())
                .filter(|v| v.is_finite())
            {
                out.push_str(&format!(".{}({})", method, f32_lit(v)));
            }
        }
        out
    }

    fn node_events_chain(&mut self, node: &NodeIr) -> String {
        let mut out = String::new();
        let kind = node.codegen_kind();
        for event in &node.events {
            let attr = event.attr.as_str();
            if matches!(
                attr,
                "creationComplete" | "initialize" | "resize" | "show" | "hide" | "close"
            ) {
                self.warn(format!(
                    "Lifecycle event {}=\"{}\" on <{}> has no typed_ui hook; implement it in program startup or update()",
                    attr, event.raw, node.tag
                ));
                continue;
            }
            let variant = self.intern_variant(event);
            let payload = event.payload;
            let slot = event_slot(attr, payload, kind);
            match slot {
                Some(EventSlot::Input) => out.push_str(&format!(
                    ".on_input(|value| Message::{}(value.to_string()))",
                    variant
                )),
                Some(EventSlot::Select) => out.push_str(&format!(
                    ".on_select(|index| Message::{}(index))",
                    variant
                )),
                Some(EventSlot::Change) => out.push_str(&format!(
                    ".on_change(|value| Message::{}(value))",
                    variant
                )),
                Some(EventSlot::Color) => out.push_str(&format!(
                    ".on_color(|color| Message::{}(color))",
                    variant
                )),
                Some(EventSlot::Press) => match payload {
                    EventPayload::None => {
                        out.push_str(&format!(".on_press(Message::{})", variant))
                    }
                    other => {
                        let default = match other {
                            EventPayload::String => "String::new()".to_string(),
                            EventPayload::Index => "0usize".to_string(),
                            EventPayload::Number => "0.0".to_string(),
                            EventPayload::Color => "rgb(0, 0, 0)".to_string(),
                            EventPayload::None => unreachable!(),
                        };
                        out.push_str(&format!(".on_press(Message::{}({}))", variant, default));
                    }
                },
                None => {
                    self.warn(format!(
                        "Event {}=\"{}\" on <{}> is not attached (unsupported interactive slot)",
                        attr, event.raw, node.tag
                    ));
                }
            }
        }
        out
    }

    fn intern_variant(&mut self, event: &crate::ir::EventIr) -> String {
        let base = pascal_case(&event.handler);
        let mut idx = 0usize;
        loop {
            let name = if idx == 0 {
                base.clone()
            } else {
                format!("{}{}", base, idx + 1)
            };
            if let Some(existing) = self.variants.iter().find(|v| v.name == name) {
                if existing.handler == event.handler && existing.payload == event.payload {
                    return name;
                }
                idx += 1;
                continue;
            }
            self.variants.push(Variant {
                name: name.clone(),
                handler: event.handler.clone(),
                payload: event.payload,
            });
            return name;
        }
    }

    // ------------------------------------------------------------------
    // 字符串属性/绑定
    // ------------------------------------------------------------------

    fn bool_prop_expr(&mut self, node: &NodeIr, attr: &str, fallback: bool) -> Option<String> {
        let binding = node.binding(attr)?;
        match &binding.expr {
            BindingExpr::Raw(expr) => Some(format!("({})", expr)),
            BindingExpr::State(path) => Some(path.clone()),
            _ => None,
        }
    }

    fn string_prop_expr(&mut self, node: &NodeIr, attr: &str, fallback: &str) -> String {
        if let Some(binding) = node.binding(attr) {
            match &binding.expr {
                BindingExpr::State(path) => {
                    self.remember_state_path(path);
                    return format!("format!(\"{{}}\", {})", path);
                }
                BindingExpr::StateTemplate(parts) => {
                    let mut fmt = String::new();
                    let mut args = Vec::new();
                    for part in parts {
                        match part {
                            TemplatePart::Literal(l) => {
                                for ch in l.chars() {
                                    match ch {
                                        '{' => fmt.push_str("{{"),
                                        '}' => fmt.push_str("}}"),
                                        _ => fmt.push(ch),
                                    }
                                }
                            }
                            TemplatePart::State(p) => {
                                self.remember_state_path(p);
                                fmt.push_str("{}");
                                args.push(p.clone());
                            }
                        }
                    }
                    return format!(
                        "format!(\"{}\", {})",
                        escape_rust_string(&fmt),
                        args.join(", ")
                    );
                }
                BindingExpr::Raw(expr) => {
                    return format!("format!(\"{{}}\", ({}))", expr);
                }
                BindingExpr::Unsupported(raw) => {
                    self.warn(format!(
                        "Complex binding {}=\"{}\" on <{}> is not translated; keeping literal skeleton",
                        attr, raw, node.tag
                    ));
                    return rust_string(fallback);
                }
            }
        }
        let raw = node.attr(attr).unwrap_or(fallback);
        // 普通字符串属性也可能包含 data 绑定以外的普通文本；保持字面量。
        rust_string(raw)
    }

    fn remember_state_path(&mut self, path: &str) {
        self.remember_state_path_typed(path, RustTy::String);
    }

    fn remember_state_path_typed(&mut self, path: &str, ty: RustTy) {
        let Some(rest) = path.strip_prefix("state.") else {
            return;
        };
        let field = rest.split('.').next().unwrap_or("").trim();
        if field.is_empty() {
            return;
        }
        if let Some(existing) = self.state_fields.iter_mut().find(|f| f.name == field) {
            if existing.from_binding && existing.ty == RustTy::String && ty != RustTy::String {
                existing.ty = ty;
                existing.default_expr = ty.default_expr().to_string();
            }
        } else {
            self.state_fields
                .push(StateField::from_binding_typed(field, ty));
        }
    }

    fn warn(&mut self, message: String) {
        if !self.warnings.iter().any(|w| w == &message) {
            self.warnings.push(message);
        }
    }

    fn collect_warnings(&self) -> Vec<String> {
        let mut all: Vec<String> = Vec::new();
        for w in self.doc.warnings.iter().chain(self.warnings.iter()) {
            if !all.contains(w) {
                all.push(w.clone());
            }
        }
        all
    }

    // ------------------------------------------------------------------
    // 文件组装
    // ------------------------------------------------------------------

    fn build_output(&mut self, root_expr: String) -> String {
        let mut out = String::new();
        out.push_str("// Generated by rust-mxmlc. Regenerate after editing the source MXML:\n");
        if self.options.is_component_mode() {
            out.push_str(&format!(
                "//   cargo run -p rust-mxmlc -- gen <file.mxml> -o <file.rs> --component-state {} --component-message {}\n",
                self.options.component_state.as_deref().unwrap_or("State"),
                self.options.component_message.as_deref().unwrap_or("Message")
            ));
        } else {
            out.push_str("//   cargo run -p rust-mxmlc -- gen <file.mxml> -o <file.rs>\n");
        }
        if let Some(src) = &self.options.source_name {
            out.push_str(&format!("// Source: {}\n", src));
        }
        out.push_str(&format!("// Layout strategy: {}\n", self.options.layout.name()));
        if self.options.include_warnings {
            let all_warnings = self.collect_warnings();
            if !all_warnings.is_empty() {
                out.push_str("//\n// Warnings:\n");
                for w in all_warnings {
                    out.push_str(&format!("// - {}\n", w.replace('\n', " ")));
                }
            }
        }
        if !self.doc.scripts.is_empty() {
            out.push_str("//\n// <mx:Rust> blocks are included verbatim below (<mx:Script> is a compatible alias).\n");
            out.push_str("// Event handlers call matching Rust functions: free fn `name(state, ...)`, `impl State` method `self.name(...)`, or `fn name(...)`.\n");
        }
        out.push_str("//\n// Data source rules:\n");
        out.push_str("// - dataProvider array literals / child values are inlined into component constructors.\n");
        out.push_str("// - complex data bindings stay as skeleton defaults; replace them with state/format! logic.\n");
        out.push_str("// - @Embed(...) and <mx:XML> resources are NOT resolved; register their bytes/text manually.\n");
        if self.options.is_component_mode() {
            out.push_str("\nuse rustflash_flex::typed_ui::*;\n");
            if let Some(state_path) = &self.options.component_state {
                if state_path.contains("::") {
                    let alias = state_path.rsplit("::").next().unwrap_or("State");
                    if alias == "State" {
                        out.push_str(&format!("use {};\n", state_path));
                    } else {
                        out.push_str(&format!("use {} as State;\n", state_path));
                    }
                }
            }
            if let Some(msg_path) = &self.options.component_message {
                if msg_path.contains("::") {
                    let alias = msg_path.rsplit("::").next().unwrap_or("Message");
                    if alias == "Message" {
                        out.push_str(&format!("use {};\n", msg_path));
                    } else {
                        out.push_str(&format!("use {} as Message;\n", msg_path));
                    }
                }
            }
            out.push_str("\n");
            if !self.doc.scripts.is_empty() {
                out.push_str("// ---------------------------------------------------------------------------\n");
                out.push_str("// <mx:Rust>: user-provided Rust code (included verbatim)\n");
                out.push_str("// ---------------------------------------------------------------------------\n\n");
                for block in &self.doc.scripts {
                    out.push_str(block);
                    if !block.ends_with('\n') {
                        out.push('\n');
                    }
                    out.push('\n');
                }
            }
            let state_ty = match self.options.component_state.as_deref() {
                Some(path) if path.contains("::") => "State",
                Some(path) => path,
                None => "State",
            };
            let msg_ty = match self.options.component_message.as_deref() {
                Some(path) if path.contains("::") => "Message",
                Some(path) => path,
                None => "Message",
            };
            out.push_str("#[allow(unused_variables)]\n");
            out.push_str(&format!(
                "pub fn view(state: &{}) -> Element<{}> {{\n    ",
                state_ty, msg_ty
            ));
            out.push_str(&root_expr);
            out.push_str("\n}\n");
            return out;
        }
        out.push_str("\nuse rustflash_flex::typed_ui::*;\n\n");

        out.push_str("pub struct State {");
        if self.state_fields.is_empty() {
            out.push_str("}\n\n");
        } else {
            out.push('\n');
            for field in &self.state_fields {
                if !field.note.is_empty() {
                    out.push_str(&format!("    /// {}\n", field.note.replace('\n', " ")));
                }
                out.push_str(&format!(
                    "    pub {}: {},\n",
                    field.name,
                    field.ty.rust_type()
                ));
            }
            out.push_str("}\n\n");
        }
        out.push_str("impl Default for State {\n    fn default() -> Self {\n");
        if self.state_fields.is_empty() {
            out.push_str("        Self {}\n");
        } else {
            out.push_str("        Self {\n");
            for field in &self.state_fields {
                out.push_str(&format!(
                    "            {}: {},\n",
                    field.name, field.default_expr
                ));
            }
            out.push_str("        }\n");
        }
        out.push_str("    }\n}\n\n");

        if self.variants.is_empty() {
            out.push_str("#[derive(Clone, Debug)]\npub enum Message {}\n\n");
        } else {
            out.push_str("#[derive(Clone, Debug)]\npub enum Message {\n");
            for v in &self.variants {
                match v.payload {
                    EventPayload::None => out.push_str(&format!("    {},\n", v.name)),
                    EventPayload::String => out.push_str(&format!("    {}(String),\n", v.name)),
                    EventPayload::Index => out.push_str(&format!("    {}(usize),\n", v.name)),
                    EventPayload::Number => out.push_str(&format!("    {}(f64),\n", v.name)),
                    EventPayload::Color => out.push_str(&format!(
                        "    {}(rustflash_flex::core::Color),\n",
                        v.name
                    )),
                }
            }
            out.push_str("}\n\n");
        }

        let update_state_arg = if self.variants.is_empty() { "_state" } else { "state" };
        if self.variants.is_empty() {
            out.push_str(&format!(
                "pub fn update({update_state_arg}: &mut State, message: Message) {{\n    match message {{}}\n}}\n\n"
            ));
        } else {
            out.push_str(&format!(
                "pub fn update({update_state_arg}: &mut State, message: Message) {{\n    let _ = {update_state_arg};\n    match message {{\n"
            ));
            for v in &self.variants {
                let pattern = match v.payload {
                    EventPayload::None => format!("Message::{}", v.name),
                    _ => format!("Message::{}(_value)", v.name),
                };
                match self.rust_script.resolve(&v.handler, v.payload) {
                    HandlerLookup::Ready { call_expr, uses_payload } => {
                        if v.payload != EventPayload::None && !uses_payload {
                            out.push_str(&format!(
                                "        {} => {{\n            let _ = _value;\n            {};\n        }},\n",
                                pattern, call_expr
                            ));
                        } else {
                            out.push_str(&format!("        {} => {},\n", pattern, call_expr));
                        }
                    }
                    HandlerLookup::Missing => {
                        out.push_str(&format!(
                            "        {} => todo!(\"implement {} handler `{}` in <mx:Rust>\"),\n",
                            pattern, v.handler, v.handler
                        ));
                    }
                    HandlerLookup::Incompatible(_) => {
                        out.push_str(&format!(
                            "        {} => todo!(\"fix {} handler `{}` in <mx:Rust>\"),\n",
                            pattern, v.handler, v.handler
                        ));
                    }
                }
            }
            out.push_str("    }\n}\n\n");
        }

        if !self.doc.scripts.is_empty() {
            out.push_str("// ---------------------------------------------------------------------------\n");
            out.push_str("// <mx:Rust>: user-provided Rust code (included verbatim)\n");
            out.push_str("// ---------------------------------------------------------------------------\n\n");
            for block in &self.doc.scripts {
                out.push_str(block);
                if !block.ends_with('\n') {
                    out.push('\n');
                }
                out.push('\n');
            }
        }

        let view_state_arg = if self.state_fields.is_empty() { "_state" } else { "state" };
        out.push_str(&format!(
            "pub fn view({view_state_arg}: &State) -> Element<Message> {{\n    {}\n}}\n\n",
            root_expr
        ));
        let manual = self.reactive_all_supported && !self.reactive_plans.is_empty();
        if manual {
            out.push_str(&self.build_message_mask_fn());
            out.push_str(&self.build_widgets_code());
            out.push_str(&format!(
                "pub fn program() -> Program<State, Message> {{\n{}\n}}\n",
                self.build_manual_program_body()
            ));
        } else {
            out.push_str(&format!(
                "pub fn program() -> Program<State, Message> {{\n    Program::new_sized({}, {}, State::default(), update, view)\n}}\n",
                f32_lit(self.doc.width),
                f32_lit(self.doc.height)
            ));
        }
        out
    }

    fn plan_field_names(&self) -> Vec<String> {
        let mut used: std::collections::HashMap<String, usize> = std::collections::HashMap::new();
        let mut names = Vec::with_capacity(self.reactive_plans.len());
        for plan in &self.reactive_plans {
            let mut base = String::from("w_");
            for ch in plan.key.chars() {
                if ch.is_ascii_alphanumeric() {
                    base.push(ch.to_ascii_lowercase());
                } else {
                    base.push('_');
                }
            }
            if base == "w_" {
                base.push_str("node");
            }
            let count = used.entry(base.clone()).or_insert(0);
            let name = if *count == 0 {
                base.clone()
            } else {
                format!("{}_{}", base, *count)
            };
            *count += 1;
            names.push(name);
        }
        names
    }

    fn fields_mask(&self, fields: &[String]) -> u64 {
        if self.state_fields.len() > 64 {
            return u64::MAX;
        }
        let mut mask = 0u64;
        for field in fields {
            if let Some(index) = self.state_fields.iter().position(|f| f.name == *field) {
                if index < 64 {
                    mask |= 1u64 << index;
                }
            }
        }
        mask
    }

    fn plan_mask(&self, plan: &ReactivePlan) -> u64 {
        let mask = self.fields_mask(&plan.fields);
        if mask == 0 {
            u64::MAX
        } else {
            mask
        }
    }

    fn variant_dirty_masks(&self) -> Vec<u64> {
        self.variants
            .iter()
            .map(|variant| {
                let ready = matches!(
                    self.rust_script.resolve(&variant.handler, variant.payload),
                    HandlerLookup::Ready { .. }
                );
                if !ready {
                    return 0;
                }
                match self.rust_script.handler_fields(&variant.handler) {
                    Some(usage) if !usage.unknown && self.state_fields.len() <= 64 => {
                        if usage.fields.is_empty() {
                            0
                        } else {
                            let mask = self.fields_mask(&usage.fields);
                            if mask == 0 { u64::MAX } else { mask }
                        }
                    }
                    _ => u64::MAX,
                }
            })
            .collect()
    }

    fn build_message_mask_fn(&self) -> String {
        let masks = self.variant_dirty_masks();
        let mut out = String::new();
        out.push_str("fn message_dirty_mask(message: &Message) -> u64 {\n");
        if self.variants.is_empty() {
            out.push_str("    let _ = message;\n    0\n}\n\n");
            return out;
        }
        out.push_str("    match message {\n");
        for (variant, mask) in self.variants.iter().zip(masks.iter()) {
            let pattern = match variant.payload {
                EventPayload::None => format!("Message::{}", variant.name),
                _ => format!("Message::{}(_)", variant.name),
            };
            let literal = if *mask == u64::MAX {
                "u64::MAX".to_string()
            } else {
                format!("{}u64", mask)
            };
            out.push_str(&format!("        {pattern} => {literal},\n"));
        }
        out.push_str("    }\n}\n\n");
        out
    }

    /// Emit a generated `Widgets` handle table and direct apply function.
    /// This is the Avalonia-style no-diff path for MXML screens whose every
    /// dynamic binding is a simple text/value property.
    fn build_widgets_code(&self) -> String {
        let names = self.plan_field_names();
        let mut out = String::new();
        out.push_str("// ---------------------------------------------------------------------------\n");
        out.push_str("// No-diff widgets: generated handles update bound properties directly.\n");
        out.push_str("// Dirty field mask routes each message only to affected bindings.\n");
        out.push_str("// ---------------------------------------------------------------------------\n\n");
        out.push_str("struct Widgets {\n");
        for name in &names {
            out.push_str(&format!("    {name}: rustflash_flex::core::NodeId,\n"));
        }
        out.push_str("}\n\nimpl Widgets {\n");
        out.push_str("    fn new(program: &Program<State, Message>) -> Self {\n        Self {\n");
        for (plan, name) in self.reactive_plans.iter().zip(names.iter()) {
            out.push_str(&format!(
                "            {name}: program.node_by_key({}).expect({}),\n",
                rust_string(&plan.key),
                rust_string(&format!("generated binding key `{}` not found", plan.key))
            ));
        }
        out.push_str("        }\n    }\n\n");
        out.push_str(
            "    fn apply(\n        &self,\n        state: &State,\n        root: &mut rustflash_flex::core::UiRoot,\n        changed: &mut Vec<rustflash_flex::core::NodeId>,\n        dirty_mask: u64,\n    ) {\n        match dirty_mask {\n",
        );
        let mut known_masks = self.variant_dirty_masks();
        known_masks.sort_unstable();
        known_masks.dedup();
        if known_masks.contains(&0) || !known_masks.is_empty() {
            out.push_str("            0 => {}\n");
        }
        for mask in known_masks {
            if mask == 0 || mask == u64::MAX {
                continue;
            }
            out.push_str(&format!("            {}u64 => {{\n", mask));
            for (idx, plan) in self.reactive_plans.iter().enumerate() {
                if self.plan_mask(plan) & mask == 0 {
                    continue;
                }
                self.push_widget_update(&mut out, idx, plan, "                ");
            }
            out.push_str("            },\n");
        }
        out.push_str("            _ => {\n");
        for (idx, plan) in self.reactive_plans.iter().enumerate() {
            self.push_widget_update(&mut out, idx, plan, "                ");
        }
        out.push_str("            },\n        }\n");
        out.push_str("    }\n}\n\n");
        out
    }

    fn push_widget_update(
        &self,
        out: &mut String,
        idx: usize,
        plan: &ReactivePlan,
        indent: &str,
    ) {
        let names = self.plan_field_names();
        let name = &names[idx];
        let value_expr = self.manual_value_expr(plan);
        let helper = if plan.input {
            "set_input_value_if_changed"
        } else {
            "set_text_if_changed"
        };
        out.push_str(&format!(
            "{indent}if rustflash_flex::typed_ui::{helper}(root, self.{name}, {value_expr}) {{\n{indent}    changed.push(self.{name});\n{indent}}}\n"
        ));
    }

    fn manual_value_expr(&self, plan: &ReactivePlan) -> String {
        if let Some(parts) = &plan.template {
            let mut fmt = String::new();
            let mut args = Vec::new();
            for part in parts {
                match part {
                    TemplatePart::Literal(l) => {
                        for ch in l.chars() {
                            match ch {
                                '{' => fmt.push_str("{{"),
                                '}' => fmt.push_str("}}"),
                                _ => fmt.push(ch),
                            }
                        }
                    }
                    TemplatePart::State(p) => {
                        fmt.push_str("{}");
                        args.push(p.clone());
                    }
                }
            }
            if args.is_empty() {
                return format!("&format!(\"{}\")", escape_rust_string(&fmt));
            }
            return format!(
                "&format!(\"{}\", {})",
                escape_rust_string(&fmt),
                args.join(", ")
            );
        }
        let field = plan
            .path
            .strip_prefix("state.")
            .filter(|rest| !rest.contains('.'));
        let ty = field.and_then(|f| {
            self.state_fields
                .iter()
                .find(|sf| sf.name == f)
                .map(|sf| sf.ty)
        });
        match ty {
            Some(RustTy::String) => format!("&{}", plan.path),
            Some(RustTy::F64) | Some(RustTy::Bool) => {
                format!("&{}.to_string()", plan.path)
            }
            _ => format!("&format!(\"{{}}\", {})", plan.path),
        }
    }

    fn build_manual_program_body(&self) -> String {
        format!(
            "    let dirty_mask = std::rc::Rc::new(std::cell::Cell::new(0u64));\n    let update_dirty_mask = dirty_mask.clone();\n    let update_with_mask = move |state: &mut State, message: Message| {{\n        let mask = message_dirty_mask(&message);\n        update(state, message);\n        update_dirty_mask.set(mask);\n    }};\n    let mut program = Program::new_sized({}, {}, State::default(), update_with_mask, view);\n    let widgets = Widgets::new(&program);\n    program.set_after_update(move |state: &mut State, root: &mut rustflash_flex::core::UiRoot, changed: &mut Vec<rustflash_flex::core::NodeId>| {{\n        let mask = dirty_mask.replace(0);\n        widgets.apply(state, root, changed, mask);\n    }});\n    program",
            f32_lit(self.doc.width),
            f32_lit(self.doc.height)
        )
    }
}

fn state_root_field(path: &str) -> Option<&str> {
    let rest = path.strip_prefix("state.")?;
    let field = rest.split('.').next().unwrap_or("").trim();
    if field.is_empty() { None } else { Some(field) }
}

fn vec_code(exprs: &[String], indent: usize, close_indent: usize) -> String {
    if exprs.is_empty() {
        return "vec![]".into();
    }
    let mut out = String::from("vec![\n");
    let child_indent = "    ".repeat(indent + 1);
    for expr in exprs {
        out.push_str(&child_indent);
        out.push_str(expr);
        out.push_str(",\n");
    }
    out.push_str(&"    ".repeat(close_indent));
    out.push(']');
    out
}

fn array_literal(items: &[String]) -> String {
    if items.is_empty() {
        return "Vec::<String>::new()".into();
    }
    let parts: Vec<String> = items.iter().map(|s| rust_string(s)).collect();
    format!("[{}]", parts.join(", "))
}

fn string_vec(items: &[String]) -> String {
    if items.is_empty() {
        return "Vec::<String>::new()".into();
    }
    let parts: Vec<String> = items
        .iter()
        .map(|s| format!("{}.to_string()", rust_string(s)))
        .collect();
    format!("vec![{}]", parts.join(", "))
}

fn resolved_geometry(node: &NodeIr, doc: &DocumentIr) -> (f32, f32) {
    let default_w = node.entry().map(|e| e.default_width).unwrap_or(100.0);
    let default_h = node.entry().map(|e| e.default_height).unwrap_or(40.0);
    (
        node.geometry.width.resolve(doc.width, default_w),
        node.geometry.height.resolve(doc.height, default_h),
    )
}

fn normalized_combo_index(node: &NodeIr) -> usize {
    let len = node.items.len();
    if len == 0 {
        return 0;
    }
    let raw = node.selected_index.unwrap_or(0);
    if raw < 0 {
        0
    } else {
        (raw as usize).min(len - 1)
    }
}

fn selected_option_index(node: &NodeIr, _strategy: LayoutStrategy) -> String {
    let len = node.items.len();
    if len == 0 {
        return "None".into();
    }
    let raw = node.selected_index.unwrap_or(-1);
    if raw < 0 {
        "None".into()
    } else {
        format!("Some({})", (raw as usize).min(len - 1))
    }
}

fn selected_row_option(node: &NodeIr) -> String {
    if node.rows.is_empty() {
        return "None".into();
    }
    let raw = node.selected_index.unwrap_or(0);
    if raw < 0 {
        "None".into()
    } else {
        format!("Some({})", (raw as usize).min(node.rows.len() - 1))
    }
}

fn dimension_expr(dim: Dimension, strategy: LayoutStrategy) -> Option<String> {
    match dim {
        Dimension::Auto => None,
        Dimension::Px(v) => Some(format!("Length::Fixed({})", f32_lit(v))),
        Dimension::Percent(p) => match strategy {
            LayoutStrategy::Flow if (p - 100.0).abs() < 0.01 => Some("Length::Fill".into()),
            _ => Some(format!("Length::Percent({})", f32_lit(p))),
        },
    }
}

fn align_h(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "left" | "start" => Some("Start"),
        "center" | "middle" => Some("Center"),
        "right" | "end" => Some("End"),
        _ => None,
    }
}

fn align_v(raw: &str) -> Option<&'static str> {
    match raw.trim().to_ascii_lowercase().as_str() {
        "top" | "start" => Some("Start"),
        "middle" | "center" => Some("Center"),
        "bottom" | "end" => Some("End"),
        _ => None,
    }
}

fn event_slot(attr: &str, payload: EventPayload, kind: Option<CodegenKind>) -> Option<EventSlot> {
    match attr {
        "input" | "textChange" => Some(EventSlot::Input),
        "select" | "itemClick" => Some(EventSlot::Select),
        "colorChange" => Some(EventSlot::Color),
        "change" => match payload {
            EventPayload::Number => Some(EventSlot::Change),
            EventPayload::Color => Some(EventSlot::Color),
            EventPayload::Index => Some(EventSlot::Select),
            EventPayload::String => Some(EventSlot::Input),
            EventPayload::None => match kind {
                Some(CodegenKind::ComboBox | CodegenKind::List | CodegenKind::ToggleButtonBar | CodegenKind::DataGrid) => {
                    Some(EventSlot::Select)
                }
                _ => Some(EventSlot::Press),
            },
        },
        "click" | "doubleClick" | "mouseDown" | "mouseUp" | "mouseOver" | "mouseOut"
        | "rollOver" | "rollOut" | "focusIn" | "focusOut" => Some(EventSlot::Press),
        _ => Some(EventSlot::Press),
    }
}

#[derive(Clone, Copy)]
enum EventSlot {
    Press,
    Input,
    Select,
    Change,
    Color,
}

fn pascal_case(name: &str) -> String {
    let mut out = String::new();
    let mut upper = true;
    for ch in name.chars() {
        if ch.is_ascii_alphanumeric() {
            if upper {
                out.push(ch.to_ascii_uppercase());
                upper = false;
            } else {
                out.push(ch);
            }
        } else {
            upper = true;
        }
    }
    if out.is_empty() {
        return "Handler".into();
    }
    if out.chars().next().map(|c| c.is_ascii_digit()).unwrap_or(false) {
        format!("Handler{}", out)
    } else {
        out
    }
}

fn color_expr(raw: &str, warnings: &mut Vec<String>) -> Option<String> {
    let t = raw.trim();
    let hex = t.strip_prefix('#').unwrap_or(t);
    let valid = hex.chars().all(|c| c.is_ascii_hexdigit());
    if !valid {
        if !warnings.iter().any(|w| w.contains(raw)) {
            warnings.push(format!("Invalid color \"{}\"; using white", raw));
        }
        return None;
    }
    match hex.len() {
        3 => {
            let bytes: Vec<u8> = hex
                .chars()
                .map(|c| u8::from_str_radix(&format!("{}{}", c, c), 16).unwrap_or(0))
                .collect();
            Some(format!("rgb({}, {}, {})", bytes[0], bytes[1], bytes[2]))
        }
        6 => {
            let r = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let g = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let b = u8::from_str_radix(&hex[4..6], 16).ok()?;
            Some(format!("rgb({}, {}, {})", r, g, b))
        }
        8 => {
            // Flex CSS uses #RRGGBBAA in some places; Color::parse uses AARRGGBB.
            // Keep ARGB order to match Flex `0xAARRGGBB` literals.
            let a = u8::from_str_radix(&hex[0..2], 16).ok()?;
            let r = u8::from_str_radix(&hex[2..4], 16).ok()?;
            let g = u8::from_str_radix(&hex[4..6], 16).ok()?;
            let b = u8::from_str_radix(&hex[6..8], 16).ok()?;
            Some(format!("rgba({}, {}, {}, {})", r, g, b, a))
        }
        _ => {
            warnings.push(format!("Invalid color \"{}\"; using white", raw));
            None
        }
    }
}

fn escape_rust_string(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => out.push_str(&format!("\\u{{{:x}}}", c as u32)),
            c => out.push(c),
        }
    }
    out
}

fn rust_string(s: &str) -> String {
    format!("\"{}\"", escape_rust_string(s))
}

fn f32_lit(v: f32) -> String {
    if !v.is_finite() {
        return "0.0".into();
    }
    let s = format!("{}", v);
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{}.0", s)
    }
}

fn f64_lit(v: f64) -> String {
    if !v.is_finite() {
        return "0.0".into();
    }
    let s = format!("{}", v);
    if s.contains('.') || s.contains('e') || s.contains('E') {
        s
    } else {
        format!("{}.0", s)
    }
}

#[allow(dead_code)]
fn _keep_data_provider_ir_variant_used(dp: &DataProviderIr) -> bool {
    !matches!(dp, DataProviderIr::None)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ir::parse_mxml;

    #[test]
    fn generates_bindings_events_and_embeds_rust_script() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200" backgroundColor="#f7f9fc">
  <mx:Rust><![CDATA[
pub fn on_click(state: &mut State) {
    state.count += 1.0;
}
pub fn on_name_changed(state: &mut State, value: String) {
    state.name = value;
}
]]></mx:Rust>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="ok" x="16" y="16" width="100" height="32" label="OK" click="on_click()"/>
    <mx:Label id="title" x="16" y="60" width="240" height="24" text="Count: {state.count}" fontSize="14"/>
    <mx:TextInput id="nameInput" x="16" y="96" width="180" height="28" prompt="Name" text="{state.name}" input="on_name_changed" fontSize="12"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        let code = generate_rust(&doc, &GenerateOptions::default());
        assert!(code.contains("use rustflash_flex::typed_ui::*;"));
        assert!(code.contains("pub count: f64"));
        assert!(code.contains("pub name: String"));
        assert!(code.contains("format!(\"Count: {}\", state.count)"));
        assert!(code.contains("pub enum Message"));
        assert!(code.contains("OnClick"));
        assert!(code.contains("OnNameChanged(String)"));
        assert!(code.contains(".on_press(Message::OnClick)"));
        assert!(code.contains(".on_input(|value| Message::OnNameChanged(value.to_string()))"));
        assert!(code.contains("Layout strategy: preserve-pixels"));
        assert!(code.contains("<mx:Rust>: user-provided Rust code (included verbatim)"));
        assert!(code.contains("pub fn on_click(state: &mut State) {"));
        assert!(code.contains("Message::OnClick => on_click(state),"));
        assert!(code.contains("Message::OnNameChanged(_value) => on_name_changed(state, _value),"));
        assert!(code.contains("struct Widgets"));
        assert!(code.contains("set_after_update"));
        assert!(code.contains("set_text_if_changed"));
        assert!(code.contains("set_input_value_if_changed"));
        assert!(code.contains("fn message_dirty_mask(message: &Message) -> u64"));
        assert!(code.contains("Message::OnClick => 1u64"));
        assert!(code.contains("match dirty_mask"));
        assert!(code.contains("1u64 => {"));
        assert!(code.contains("2u64 => {"));
        let arm_start = code.find("            1u64 => {").unwrap();
        let arm_end = code[arm_start..].find("            },").unwrap();
        let arm = &code[arm_start..arm_start + arm_end];
        assert!(arm.contains("w_title"));
        assert!(!arm.contains("w_nameinput"), "message mask must push only affected widgets");
        assert!(!code.contains("ActionScript"));
    }

    #[test]
    fn unsupported_binding_falls_back_to_program_reconciliation() {
        let src = r#"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:List id="list" x="16" y="16" width="180" height="100" dataProvider="{state.items}"/>
    <mx:Label id="title" x="16" y="130" width="240" height="24" text="Count: {state.count}"/>
  </mx:Canvas>
</mx:Application>"#;
        let doc = parse_mxml(src).unwrap();
        let code = generate_rust(&doc, &GenerateOptions::default());
        assert!(!code.contains("struct Widgets"));
        assert!(!code.contains("set_after_update"));
        assert!(code.contains("Program::new_sized(320.0, 200.0, State::default(), update, view)"));
    }

    #[test]
    fn rust_script_methods_and_legacy_script_alias_are_supported() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Script><![CDATA[
impl State {
    pub fn on_toggle(&mut self) { self.enabled = !self.enabled; }
}
]]></mx:Script>
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:CheckBox id="check" x="16" y="16" width="140" height="24" label="Enable" click="on_toggle"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        let code = generate_rust(&doc, &GenerateOptions::default());
        assert!(code.contains("pub enabled: bool"));
        assert!(code.contains("pub fn on_toggle(&mut self) { self.enabled = !self.enabled; }"));
        assert!(code.contains("Message::OnToggle => state.on_toggle(),"));
    }

    #[test]
    fn missing_rust_handler_keeps_todo_placeholder() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button id="ok" x="16" y="16" width="100" height="32" label="OK" click="missing_handler"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        let code = generate_rust(&doc, &GenerateOptions::default());
        assert!(code.contains("Message::MissingHandler => todo!(\"implement missing_handler handler `missing_handler` in <mx:Rust>\"),"));
    }

    #[test]
    fn layout_strategy_changes_dimension_mapping() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="400" height="200" layout="vertical">
  <mx:Button x="10" y="20" width="50%" height="100%" label="Go"/>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        let pixel = generate_rust(&doc, &GenerateOptions::default());
        assert!(pixel.contains(".width(Length::Percent(50.0))"));
        assert!(pixel.contains(".height(Length::Percent(100.0))"));
        assert!(!pixel.contains(".position("));
        let flow = generate_rust(
            &doc,
            &GenerateOptions {
                layout: LayoutStrategy::Flow,
                ..Default::default()
            },
        );
        assert!(flow.contains(".width(Length::Percent(50.0))"));
        assert!(flow.contains(".height(Length::Fill)"));
        assert!(!flow.contains(".position("));
    }

    #[test]
    fn all_catalog_entries_have_generators() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="800" height="600">
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Button label="OK"/>
    <mx:Label text="Hi"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        let code = generate_rust(&doc, &GenerateOptions::default());
        assert!(!code.contains("Unhandled element"));
    }

    #[test]
    fn unsupported_complex_binding_becomes_warning() {
        let src = r##"
<mx:Application xmlns:mx="http://www.adobe.com/2006/mxml" width="320" height="200">
  <mx:Canvas id="designSurface" width="100%" height="100%">
    <mx:Label text="{state.a + state.b}"/>
  </mx:Canvas>
</mx:Application>"##;
        let doc = parse_mxml(src).unwrap();
        let code = generate_rust(&doc, &GenerateOptions::default());
        assert!(code.contains("Complex binding"));
        assert!(code.contains("text(\"\")"));
    }
}
