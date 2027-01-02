//! spark.components.*：Spark 组件集（容器、文本、按钮、数值/列表/滑块等）。
//!
//! 采用与 mx 层相同的 `core::Component` 体系；Spark 相比 MX 的差异：
//! - 容器不再使用 `BoxDirection`，而是委托给 `spark.layouts.*`（`Layout`）。
//! - 按钮/文本等控件通过 `skin.rs` 的角色映射复用已有皮肤绘制；列表、
//!   NumericStepper 与面板使用 `custom_draw` 自绘。
//! - `Application`/`SkinnableContainer` 等支持 `mx.states` 的 `StateHost`。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, EdgeMetrics, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};
use crate::mx::states::{State, StateHost, Transition};

use super::layouts::{Layout, LayoutKind};

// ───────────────────────── 容器 ─────────────────────────

/// Spark 容器 / 面板（Group、HGroup、VGroup、SkinnableContainer、BorderContainer、
/// Panel、TitleWindow、NavigatorContent、DataGroup、TileGroup、Form、FormItem、
/// FormHeading、Application、Scroller 等共用实现）。
#[derive(Clone, Debug)]
pub struct SparkContainer {
    pub class: &'static str,
    pub layout: Layout,
    /// 面板标题（Panel/TitleWindow/FormHeading）。
    pub title: String,
    pub background_color: Option<u32>,
    pub border_color: Option<u32>,
    pub corner_radius: Px,
    pub font_size: Px,
    pub states: StateHost,
}

pub const TITLE_BAR_HEIGHT: Px = 24.0;

impl SparkContainer {
    pub fn new(class: &'static str) -> Self {
        let layout = match class {
            "spark.components.HGroup" | "spark.components.ButtonBar" => Layout::horizontal(),
            "spark.components.VGroup" | "spark.components.Form"
            | "spark.components.FormItem" => Layout::vertical(),
            "spark.components.TileGroup" => Layout::tile(),
            _ => Layout::basic(),
        };
        let background_color = match class {
            "spark.components.Application" | "spark.components.BorderContainer"
            | "spark.components.Panel" | "spark.components.TitleWindow" => Some(0xFFFF_FFFF),
            _ => None,
        };
        let border_color = match class {
            "spark.components.Panel" | "spark.components.TitleWindow" => Some(0xFF_A0A0A0),
            "spark.components.BorderContainer" => Some(0xFF_D0D0D0),
            _ => None,
        };
        Self {
            class,
            layout,
            title: String::new(),
            background_color,
            border_color,
            corner_radius: if matches!(class, "spark.components.BorderContainer" | "spark.components.Panel" | "spark.components.TitleWindow") {
                4.0
            } else {
                0.0
            },
            font_size: 12.0,
            states: StateHost::new(),
        }
    }
    pub fn with_layout(mut self, layout: Layout) -> Self {
        self.layout = layout;
        self
    }
    pub fn with_layout_kind(mut self, kind: LayoutKind) -> Self {
        self.layout.kind = kind;
        self
    }
    pub fn with_gap(mut self, gap: Px) -> Self {
        self.layout.gap = gap;
        self.layout.h_gap = gap;
        self.layout.v_gap = gap;
        self
    }
    pub fn with_padding(mut self, padding: EdgeMetrics) -> Self {
        self.layout.padding = padding;
        self
    }
    pub fn with_title(mut self, title: impl Into<String>) -> Self {
        self.title = title.into();
        self
    }
    pub fn with_background(mut self, color: u32) -> Self {
        self.background_color = Some(color);
        self
    }
    pub fn with_state(mut self, s: State) -> Self {
        self.states = self.states.with_state(s);
        self
    }
    pub fn with_transition(mut self, t: Transition) -> Self {
        self.states = self.states.with_transition(t);
        self
    }
    pub fn set_state(&mut self, name: &str) -> bool {
        self.states.set_state(name)
    }
    pub fn current_state(&self) -> &str {
        self.states.current()
    }
    /// 面板标题栏占用的高度（Panel/TitleWindow 为 24，其余 0）。
    pub fn title_bar_height(&self) -> Px {
        if matches!(self.class, "spark.components.Panel" | "spark.components.TitleWindow") {
            TITLE_BAR_HEIGHT
        } else {
            0.0
        }
    }
    fn effective_layout(&self) -> Layout {
        let mut l = self.layout.clone();
        l.padding.top += self.title_bar_height();
        l
    }
    pub fn is_panel(&self) -> bool {
        matches!(self.class, "spark.components.Panel" | "spark.components.TitleWindow")
    }
    pub fn is_form_heading(&self) -> bool {
        self.class == "spark.components.FormHeading"
    }
}

impl Component for SparkContainer {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.include_in_layout = true;
        n.mouse_children = true;
        if let Some(bg) = self.background_color {
            n.background_color = Some(crate::core::Color(bg));
        }
        n.corner_radius = self.corner_radius;
        if let Some(border) = self.border_color {
            n.border_style = Some("solid".into());
            let _ = border;
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        if let Some(bg) = self.background_color {
            n.background_color = Some(crate::core::Color(bg));
        }
        n.corner_radius = self.corner_radius;
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let layout = self.effective_layout();
        let mut s = layout.measure(ctx.tree, id);
        if self.is_form_heading() {
            s = SimpleFontMetrics.measure(&self.title, self.font_size);
        }
        s
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        let layout = self.effective_layout();
        layout.layout(ctx.tree, id, w, h);

        // 自绘面板/边框/表单标题。
        let mut ops: Vec<DrawOp> = Vec::new();
        let panel = self.is_panel();
        let show_chrome = panel
            || self.background_color.is_some()
            || self.border_color.is_some()
            || self.is_form_heading();
        if show_chrome {
            if self.is_form_heading() {
                let ts = SimpleFontMetrics.measure(&self.title, self.font_size);
                ops.push(DrawOp::Text {
                    pivot_x: 0.0,
                    pivot_y: 0.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    text: self.title.clone(),
                    w: ts.w,
                    h: ts.h,
                    size: self.font_size,
                    color: 0xFF33_3333,
                    angle_deg: 0.0,
                });
            } else {
                let fill = self.background_color;
                let border = self.border_color.map(|c| (c, 1.0));
                if self.corner_radius > 0.0 {
                    ops.push(DrawOp::RoundRect {
                        x: 0.5,
                        y: 0.5,
                        w: (w - 1.0).max(0.0),
                        h: (h - 1.0).max(0.0),
                        radius: self.corner_radius,
                        fill,
                        border,
                    });
                } else {
                    ops.push(DrawOp::Rect {
                        x: 0.0,
                        y: 0.0,
                        w,
                        h,
                        fill,
                        border,
                    });
                }
                if panel {
                    // 标题栏背景 + 分隔线 + 标题文字。
                    ops.push(DrawOp::Rect {
                        x: 1.0,
                        y: 1.0,
                        w: (w - 2.0).max(0.0),
                        h: TITLE_BAR_HEIGHT - 1.0,
                        fill: Some(0xFF_E4_E8_EE),
                        border: None,
                    });
                    ops.push(DrawOp::Line {
                        x1: 1.0,
                        y1: TITLE_BAR_HEIGHT,
                        x2: (w - 1.0).max(1.0),
                        y2: TITLE_BAR_HEIGHT,
                        width: 1.0,
                        color: 0xFF_A0A0A0,
                    });
                    let ts = SimpleFontMetrics.measure(&self.title, self.font_size);
                    ops.push(DrawOp::Text {
                        pivot_x: 0.0,
                        pivot_y: 0.0,
                        offset_x: 8.0,
                        offset_y: ((TITLE_BAR_HEIGHT - ts.h) * 0.5).max(0.0),
                        text: self.title.clone(),
                        w: ts.w,
                        h: ts.h,
                        size: self.font_size,
                        color: 0xFF22_2222,
                        angle_deg: 0.0,
                    });
                }
            }
        }
        let n = ctx.tree.node_mut(id);
        n.custom_draw = if ops.is_empty() { None } else { Some(DrawScene::new(ops)) };
    }
    fn post_validate(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.states.commit(ctx.tree, id, ctx.events);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ───────────────────────── 文本 ─────────────────────────

/// Spark 文本组件（Label / RichText / RichEditableText / TextInput / TextArea）。
#[derive(Clone, Debug)]
pub struct SparkText {
    pub class: &'static str,
    pub text: String,
    pub prompt: String,
    pub font_size: Px,
    pub color: u32,
    pub focused: bool,
    pub clicks: usize,
    pub changes: usize,
}

impl SparkText {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            text: String::new(),
            prompt: String::new(),
            font_size: 12.0,
            color: 0xFF00_0000,
            focused: false,
            clicks: 0,
            changes: 0,
        }
    }
    pub fn label(text: impl Into<String>) -> Self {
        let mut t = Self::new("spark.components.Label");
        t.text = text.into();
        t
    }
    pub fn is_input(&self) -> bool {
        matches!(
            self.class,
            "spark.components.TextInput"
                | "spark.components.TextArea"
                | "spark.components.RichEditableText"
        )
    }
    pub fn is_multiline(&self) -> bool {
        matches!(
            self.class,
            "spark.components.TextArea" | "spark.components.RichEditableText"
        )
    }
    pub fn shown(&self) -> &str {
        if self.text.is_empty() && self.is_input() {
            &self.prompt
        } else {
            &self.text
        }
    }
    pub fn set_text(&mut self, text: impl Into<String>) {
        self.text = text.into();
        self.changes += 1;
    }
}

impl Component for SparkText {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.shown().to_string();
        n.color = crate::core::Color(self.color);
        if self.is_input() {
            n.background_color = Some(crate::core::Color::WHITE);
            n.border_style = Some("solid".into());
            n.background_alpha = 1.0;
        }
        n.style_overrides
            .insert("fontSize".into(), crate::core::StyleValue::Number(self.font_size));
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let shown = self.shown().to_string();
        let n = ctx.tree.node_mut(id);
        n.text = shown;
        n.color = crate::core::Color(self.color);
        n.style_overrides
            .insert("fontSize".into(), crate::core::StyleValue::Number(self.font_size));
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let shown = self.shown().to_string();
        let ts = SimpleFontMetrics.measure(&shown, self.font_size);
        if self.is_input() {
            let h = if self.is_multiline() { (ts.h * 3.0).max(40.0) } else { (ts.h + 8.0).max(22.0) };
            Size::new((ts.w + 8.0).max(100.0), h)
        } else {
            ts
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if self.is_input() && ev.kind == EventKind::Click {
            self.clicks += 1;
            self.focused = true;
            ctx.tree.node_mut(id).style_overrides.insert(
                "focused".into(),
                crate::core::StyleValue::Bool(true),
            );
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ───────────────────────── 按钮 ─────────────────────────

/// Spark 按钮族（Button / ToggleButton / ButtonBarButton / CheckBox / RadioButton /
/// CalloutButton）。
#[derive(Clone, Debug)]
pub struct SparkButton {
    pub class: &'static str,
    pub label: String,
    pub enabled: bool,
    pub selected: bool,
    pub clicks: usize,
    pub changes: usize,
    pub group_name: String,
    pub value: String,
    pub font_size: Px,
    pub padding_x: Px,
    pub padding_y: Px,
}

impl SparkButton {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            label: String::new(),
            enabled: true,
            selected: false,
            clicks: 0,
            changes: 0,
            group_name: crate::mx::controls::radio_group::DEFAULT_GROUP_NAME.to_string(),
            value: String::new(),
            font_size: 12.0,
            padding_x: 12.0,
            padding_y: 4.0,
        }
    }
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    pub fn with_selected(mut self, selected: bool) -> Self {
        self.selected = selected;
        self
    }
    pub fn with_group(mut self, group: impl Into<String>) -> Self {
        self.group_name = group.into();
        self
    }
    pub fn with_value(mut self, value: impl Into<String>) -> Self {
        self.value = value.into();
        self
    }
    pub fn is_toggle(&self) -> bool {
        matches!(
            self.class,
            "spark.components.ToggleButton"
                | "spark.components.CheckBox"
                | "spark.components.RadioButton"
        )
    }
    pub fn is_radio(&self) -> bool {
        self.class == "spark.components.RadioButton"
    }
    pub fn is_checkbox(&self) -> bool {
        self.class == "spark.components.CheckBox"
    }
    /// 点击后的选中切换（返回是否发生变化）。
    pub fn toggle(&mut self, id: NodeId, ctx: &mut BuildCtx) -> bool {
        if !self.enabled {
            return false;
        }
        if self.is_radio() {
            let changed = if self.selected {
                false
            } else {
                self.selected = true;
                true
            };
            let group = self.group_name.clone();
            {
                let n = ctx.tree.node_mut(id);
                n.style_overrides.insert(
                    crate::mx::controls::radio_group::GROUP_KEY.into(),
                    crate::core::StyleValue::Str(group.clone()),
                );
                n.style_overrides.insert(
                    crate::mx::controls::radio_group::VALUE_KEY.into(),
                    crate::core::StyleValue::Str(self.value.clone()),
                );
                n.style_overrides.insert(
                    crate::mx::controls::radio_group::CHECKED_KEY.into(),
                    crate::core::StyleValue::Bool(true),
                );
                n.selected = true;
            }
            crate::mx::controls::radio_group::select_in_group(ctx.tree, id, &group);
            if changed {
                self.changes += 1;
            }
            changed
        } else if self.is_toggle() {
            self.selected = !self.selected;
            self.changes += 1;
            ctx.tree.node_mut(id).selected = self.selected;
            true
        } else {
            self.changes += 1;
            true
        }
    }
}

impl Component for SparkButton {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
        n.selected = self.selected;
        n.style_overrides
            .insert("enabled".into(), crate::core::StyleValue::Bool(self.enabled));
        if self.is_radio() {
            n.style_overrides.insert(
                crate::mx::controls::radio_group::GROUP_KEY.into(),
                crate::core::StyleValue::Str(self.group_name.clone()),
            );
            n.style_overrides.insert(
                crate::mx::controls::radio_group::VALUE_KEY.into(),
                crate::core::StyleValue::Str(self.value.clone()),
            );
            n.style_overrides.insert(
                crate::mx::controls::radio_group::CHECKED_KEY.into(),
                crate::core::StyleValue::Bool(self.selected),
            );
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        if self.is_radio() {
            if let Some(checked) =
                crate::mx::controls::radio_group::checked_of(ctx.tree, id)
            {
                self.selected = checked;
            }
        }
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.selected = self.selected;
        n.style_overrides
            .insert("enabled".into(), crate::core::StyleValue::Bool(self.enabled));
        if self.is_radio() {
            n.style_overrides.insert(
                crate::mx::controls::radio_group::CHECKED_KEY.into(),
                crate::core::StyleValue::Bool(self.selected),
            );
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let label = self.label.clone();
        let ts = SimpleFontMetrics.measure(&label, self.font_size);
        if self.is_checkbox() || self.is_radio() {
            Size::new(ts.w + 18.0 + 4.0, (ts.h + 4.0).max(18.0))
        } else {
            Size::new(ts.w + self.padding_x * 2.0, ts.h + self.padding_y * 2.0)
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click || !self.enabled {
            return;
        }
        self.clicks += 1;
        self.toggle(id, ctx);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ───────────────────────── 数值步进 ─────────────────────────

/// Spark NumericStepper / Spinner。
#[derive(Clone, Debug)]
pub struct SparkNumericStepper {
    pub class: &'static str,
    pub value: f64,
    pub minimum: f64,
    pub maximum: f64,
    pub step_size: f64,
    pub enabled: bool,
    pub font_size: Px,
    pub changes: usize,
    pub clicks: usize,
}

impl SparkNumericStepper {
    pub fn new(class: &'static str) -> Self {
        let maximum = if class == "spark.components.Spinner" { 100.0 } else { 10.0 };
        Self {
            class,
            value: 0.0,
            minimum: 0.0,
            maximum,
            step_size: 1.0,
            enabled: true,
            font_size: 12.0,
            changes: 0,
            clicks: 0,
        }
    }
    pub fn numeric_stepper() -> Self {
        Self::new("spark.components.NumericStepper")
    }
    pub fn with_range(mut self, min: f64, max: f64, step: f64) -> Self {
        self.minimum = min;
        self.maximum = max;
        self.step_size = if step > 0.0 { step } else { 1.0 };
        self
    }
    pub fn with_value(mut self, v: f64) -> Self {
        self.value = v.clamp(self.minimum, self.maximum);
        self
    }
    pub fn set_value(&mut self, v: f64) -> bool {
        let nv = v.clamp(self.minimum, self.maximum);
        if (nv - self.value).abs() > f64::EPSILON {
            self.value = nv;
            self.changes += 1;
            true
        } else {
            false
        }
    }
    pub fn increment(&mut self) -> bool {
        self.set_value(self.value + self.step_size)
    }
    pub fn decrement(&mut self) -> bool {
        self.set_value(self.value - self.step_size)
    }
    pub fn display_text(&self) -> String {
        if (self.value.fract()).abs() < 1e-9 {
            format!("{}", self.value as i64)
        } else {
            format!("{}", self.value)
        }
    }
}

impl Component for SparkNumericStepper {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.text = self.display_text();
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.display_text();
        n.style_overrides
            .insert("enabled".into(), crate::core::StyleValue::Bool(self.enabled));
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(100.0, 22.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        let w = if w > 0.0 { w } else { 100.0 };
        let h = if h > 0.0 { h } else { 22.0 };
        let arrow_w = 14.0;
        let half = h * 0.5;
        let mut ops = Vec::new();
        if self.class == "spark.components.Spinner" {
            // 左右箭头按钮。
            ops.push(DrawOp::Line {
                x1: 12.0,
                y1: half,
                x2: 4.0,
                y2: half - 4.0,
                width: 1.5,
                color: 0xFF33_3333,
            });
            ops.push(DrawOp::Line {
                x1: 4.0,
                y1: half - 4.0,
                x2: 4.0,
                y2: half + 4.0,
                width: 1.5,
                color: 0xFF33_3333,
            });
            ops.push(DrawOp::Line {
                x1: 4.0,
                y1: half + 4.0,
                x2: 12.0,
                y2: half,
                width: 1.5,
                color: 0xFF33_3333,
            });
        } else {
            // 上下微调箭头。
            ops.push(DrawOp::Line {
                x1: w - arrow_w * 0.5,
                y1: 4.0,
                x2: w - arrow_w * 0.9,
                y2: 10.0,
                width: 1.5,
                color: 0xFF33_3333,
            });
            ops.push(DrawOp::Line {
                x1: w - arrow_w * 0.9,
                y1: 10.0,
                x2: w - arrow_w * 0.1,
                y2: 10.0,
                width: 1.5,
                color: 0xFF33_3333,
            });
            ops.push(DrawOp::Line {
                x1: w - arrow_w * 0.1,
                y1: 10.0,
                x2: w - arrow_w * 0.5,
                y2: 4.0,
                width: 1.5,
                color: 0xFF33_3333,
            });
        }
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h,
            fill: None,
            border: Some((0xFF_C0C0C0, 1.0)),
        });
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click || !self.enabled {
            return;
        }
        self.clicks += 1;
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w.max(1.0), n.actual.h.max(1.0))
        };
        if self.class == "spark.components.Spinner" {
            if ev.local_x < w * 0.5 {
                self.decrement();
            } else {
                self.increment();
            }
        } else if ev.local_y < h * 0.5 {
            self.increment();
        } else {
            self.decrement();
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ───────────────────────── 列表 / 下拉框 ─────────────────────────

/// Spark 列表族（List / DropDownList / ComboBox）。
#[derive(Clone, Debug)]
pub struct SparkList {
    pub class: &'static str,
    pub items: Vec<String>,
    pub selected_index: Option<usize>,
    pub row_height: Px,
    pub font_size: Px,
    pub open: bool,
    pub enabled: bool,
    pub clicks: usize,
    pub changes: usize,
    pub prompt: String,
}

impl SparkList {
    pub fn new(class: &'static str) -> Self {
        Self {
            class,
            items: Vec::new(),
            selected_index: None,
            row_height: 24.0,
            font_size: 12.0,
            open: false,
            enabled: true,
            clicks: 0,
            changes: 0,
            prompt: String::new(),
        }
    }
    pub fn list() -> Self {
        Self::new("spark.components.List")
    }
    pub fn drop_down_list() -> Self {
        Self::new("spark.components.DropDownList")
    }
    pub fn combo_box() -> Self {
        Self::new("spark.components.ComboBox")
    }
    pub fn with_items<I, S>(mut self, items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.items = items.into_iter().map(Into::into).collect();
        self
    }
    pub fn with_selected_index(mut self, idx: Option<usize>) -> Self {
        self.selected_index = idx.filter(|i| *i < self.items.len());
        self
    }
    pub fn is_dropdown(&self) -> bool {
        matches!(self.class, "spark.components.DropDownList" | "spark.components.ComboBox")
    }
    pub fn selected_item(&self) -> Option<&str> {
        self.selected_index.and_then(|i| self.items.get(i)).map(|s| s.as_str())
    }
    pub fn select_index(&mut self, idx: Option<usize>) -> bool {
        let idx = idx.filter(|i| *i < self.items.len());
        if idx != self.selected_index {
            self.selected_index = idx;
            self.changes += 1;
            true
        } else {
            false
        }
    }
    pub fn select_item(&mut self, item: &str) -> bool {
        let idx = self.items.iter().position(|s| s == item);
        self.select_index(idx)
    }
    /// 点击在打开列表中的行号（下拉框展开区域从 y=row_height 开始）。
    fn hit_row(&self, local_y: Px) -> Option<usize> {
        let rh = self.row_height.max(1.0);
        if self.is_dropdown() {
            if local_y < rh {
                return None;
            }
            let idx = ((local_y - rh) / rh).floor() as isize;
            if idx >= 0 && (idx as usize) < self.items.len() {
                Some(idx as usize)
            } else {
                None
            }
        } else {
            let idx = (local_y / rh).floor() as isize;
            if idx >= 0 && (idx as usize) < self.items.len() {
                Some(idx as usize)
            } else {
                None
            }
        }
    }
}

fn text_op(text: &str, x: f32, y: f32, size: f32, color: u32) -> DrawOp {
    let ts = SimpleFontMetrics.measure(text, size);
    DrawOp::Text {
        pivot_x: 0.0,
        pivot_y: 0.0,
        offset_x: x,
        offset_y: y,
        text: text.to_string(),
        w: ts.w,
        h: ts.h,
        size,
        color,
        angle_deg: 0.0,
    }
}

impl Component for SparkList {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        n.text = self.selected_item().unwrap_or(&self.prompt).to_string();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let shown = if self.is_dropdown() {
            self.selected_item().unwrap_or(&self.prompt).to_string()
        } else {
            String::new()
        };
        let n = ctx.tree.node_mut(id);
        n.text = shown;
        n.selected = self.open;
        n.style_overrides
            .insert("enabled".into(), crate::core::StyleValue::Bool(self.enabled));
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        if self.is_dropdown() {
            let tw = self
                .items
                .iter()
                .map(|s| SimpleFontMetrics.measure(s, self.font_size).w)
                .fold(0.0f32, f32::max);
            Size::new((tw + 28.0).max(100.0), (self.row_height + 2.0).max(24.0))
        } else {
            let rows = self.items.len();
            let h = if rows == 0 { 0.0 } else { rows as f32 * self.row_height };
            Size::new(160.0, h.min(160.0).max(24.0))
        }
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        let w = if w > 0.0 { w } else { 160.0 };
        let h = if h > 0.0 { h } else { 24.0 };
        let rh = self.row_height.max(1.0);
        let mut ops: Vec<DrawOp> = Vec::new();
        if self.is_dropdown() {
            let box_h = rh + 2.0;
            ops.push(DrawOp::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h: box_h,
                fill: Some(0xFFFF_FFFF),
                border: Some((0xFF_C0C0C0, 1.0)),
            });
            let shown = self.selected_item().unwrap_or(&self.prompt).to_string();
            let color = if self.selected_item().is_some() { 0xFF00_0000 } else { 0xFF99_9999 };
            ops.push(text_op(&shown, 6.0, (box_h - self.font_size - 2.0).max(0.0) * 0.5, self.font_size, color));
            // 下拉箭头。
            let cx = w - 12.0;
            let cy = box_h * 0.5;
            ops.push(DrawOp::Polygon {
                points: vec![(cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 3.0)],
                color: 0xFF33_3333,
            });
            if self.open {
                let open_h = self.items.len() as f32 * rh;
                ops.push(DrawOp::Rect {
                    x: 0.0,
                    y: box_h,
                    w,
                    h: open_h,
                    fill: Some(0xFFFF_FFFF),
                    border: Some((0xFF_C0C0C0, 1.0)),
                });
                for (i, item) in self.items.iter().enumerate() {
                    let ry = box_h + i as f32 * rh;
                    if Some(i) == self.selected_index {
                        ops.push(DrawOp::Rect {
                            x: 1.0,
                            y: ry + 1.0,
                            w: (w - 2.0).max(0.0),
                            h: rh - 2.0,
                            fill: Some(0xFF_CCE4_FF),
                            border: None,
                        });
                    }
                    ops.push(text_op(item, 6.0, ry + ((rh - self.font_size - 2.0) * 0.5).max(0.0), self.font_size, 0xFF00_0000));
                }
            }
        } else {
            let rows = self.items.len();
            let visible_rows = ((h / rh).ceil() as usize).max(1);
            ops.push(DrawOp::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h: h.max(rows.min(visible_rows) as f32 * rh),
                fill: Some(0xFFFF_FFFF),
                border: Some((0xFF_C0C0C0, 1.0)),
            });
            for i in 0..rows.min(visible_rows) {
                let ry = i as f32 * rh;
                if Some(i) == self.selected_index {
                    ops.push(DrawOp::Rect {
                        x: 1.0,
                        y: ry + 1.0,
                        w: (w - 2.0).max(0.0),
                        h: rh - 2.0,
                        fill: Some(0xFF_CCE4_FF),
                        border: None,
                    });
                }
                ops.push(text_op(
                    &self.items[i],
                    6.0,
                    ry + ((rh - self.font_size - 2.0) * 0.5).max(0.0),
                    self.font_size,
                    0xFF00_0000,
                ));
            }
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click || !self.enabled {
            return;
        }
        self.clicks += 1;
        if self.is_dropdown() {
            if !self.open {
                self.open = true;
            } else if let Some(idx) = self.hit_row(ev.local_y) {
                self.open = false;
                self.select_index(Some(idx));
            } else {
                self.open = false;
            }
        } else if let Some(idx) = self.hit_row(ev.local_y) {
            self.select_index(Some(idx));
        }
        let open = self.open;
        let sel = self.selected_index;
        ctx.tree.node_mut(id).selected = open;
        ctx.tree.node_mut(id).style_overrides.insert(
            "selectedIndex".into(),
            crate::core::StyleValue::Number(sel.map(|i| i as f32).unwrap_or(-1.0)),
        );
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

// ───────────────────────── 滑块工厂 ─────────────────────────

/// 构造 Spark 滑块（复用 `mx.controls.Slider` 的完整行为，仅覆盖类名）。
pub fn spark_slider(vertical: bool) -> crate::mx::controls::Slider {
    let mut s = crate::mx::controls::Slider::new(vertical);
    s.class_override = Some(if vertical {
        "spark.components.VSlider"
    } else {
        "spark.components.HSlider"
    });
    s
}

/// Spark `TextInput` 便捷构造。
pub fn text_input(text: impl Into<String>) -> SparkText {
    let mut t = SparkText::new("spark.components.TextInput");
    t.text = text.into();
    t
}

/// Spark `TextArea` 便捷构造。
pub fn text_area(text: impl Into<String>) -> SparkText {
    let mut t = SparkText::new("spark.components.TextArea");
    t.text = text.into();
    t
}

/// Spark `Button` 便捷构造。
pub fn button(label: impl Into<String>) -> SparkButton {
    SparkButton::new("spark.components.Button").with_label(label)
}

/// Spark `Group` 便捷构造。
pub fn group() -> SparkContainer {
    SparkContainer::new("spark.components.Group")
}

/// Spark `VGroup` 便捷构造。
pub fn vgroup() -> SparkContainer {
    SparkContainer::new("spark.components.VGroup")
}

/// Spark `HGroup` 便捷构造。
pub fn hgroup() -> SparkContainer {
    SparkContainer::new("spark.components.HGroup")
}

/// Spark `BorderContainer` 便捷构造。
pub fn border_container() -> SparkContainer {
    SparkContainer::new("spark.components.BorderContainer")
}

/// Spark `Panel` 便捷构造。
pub fn panel(title: impl Into<String>) -> SparkContainer {
    SparkContainer::new("spark.components.Panel").with_title(title)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn spark_vgroup_measures_and_stacks_children() {
        let mut root = UiRoot::new(300.0, 300.0);
        let mut vg = vgroup().with_gap(4.0);
        vg.layout.padding = EdgeMetrics::new(2.0, 2.0, 2.0, 2.0);
        let id = root.mount(Some(Box::new(vg)), None);
        let a = root.mount(Some(Box::new(SparkButton::new("spark.components.Button").with_label("A"))), Some(id));
        let b = root.mount(Some(Box::new(SparkButton::new("spark.components.Button").with_label("BB"))), Some(id));
        root.validate();
        let na = root.tree.node(a);
        let nb = root.tree.node(b);
        assert!(na.actual.h > 0.0 && nb.actual.h > 0.0);
        assert_eq!(na.pos.1, 2.0);
        assert_eq!(nb.pos.1, 2.0 + na.actual.h + 4.0);
        let measured = root.tree.node(id).measured;
        assert!(measured.w > 0.0 && measured.h > 0.0);
    }

    #[test]
    fn spark_hgroup_horizontal_positions() {
        let mut root = UiRoot::new(300.0, 300.0);
        let hg = hgroup().with_gap(10.0);
        let id = root.mount(Some(Box::new(hg)), None);
        let a = root.mount(Some(Box::new(SparkButton::new("spark.components.Button").with_label("One"))), Some(id));
        let b = root.mount(Some(Box::new(SparkButton::new("spark.components.Button").with_label("Two"))), Some(id));
        root.validate();
        assert_eq!(root.tree.node(a).pos.0, 0.0);
        let aw = root.tree.node(a).actual.w;
        assert_eq!(root.tree.node(b).pos.0, aw + 10.0);
        assert_eq!(root.tree.node(a).pos.1, 0.0);
    }

    #[test]
    fn spark_panel_reserves_title_bar_and_draws_chrome() {
        let mut root = UiRoot::new(300.0, 300.0);
        let p = panel("Settings");
        let id = root.mount(Some(Box::new(p)), None);
        let child = root.mount(Some(Box::new(SparkButton::new("spark.components.Button").with_label("OK"))), Some(id));
        {
            let n = root.tree.node_mut(id);
            n.explicit = Size::new(200.0, 150.0);
        }
        root.validate();
        assert_eq!(root.tree.node(child).pos.1, TITLE_BAR_HEIGHT);
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        assert!(ops.iter().any(|op| matches!(op, DrawOp::Text { text, .. } if text == "Settings")));
        assert!(ops.iter().any(|op| matches!(op, DrawOp::Line { y1, .. } if (*y1 - TITLE_BAR_HEIGHT).abs() < 0.1)));
    }

    #[test]
    fn spark_border_container_uses_custom_draw_and_clips_none() {
        let mut root = UiRoot::new(200.0, 200.0);
        let bc = border_container().with_gap(0.0);
        let id = root.mount(Some(Box::new(bc)), None);
        {
            let n = root.tree.node_mut(id);
            n.explicit = Size::new(120.0, 80.0);
        }
        root.validate();
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        assert!(matches!(&ops[0], DrawOp::RoundRect { w, h, .. } if (*w - 119.0).abs() < 0.1 && (*h - 79.0).abs() < 0.1));
    }

    #[test]
    fn spark_label_and_text_input_measure_and_click() {
        let mut root = UiRoot::new(300.0, 300.0);
        let label = SparkText::label("Hello Spark");
        let lid = root.mount(Some(Box::new(label)), None);
        let input = text_input("");
        let iid = root.mount(Some(Box::new(input)), Some(lid));
        root.validate();
        assert!(root.tree.node(lid).measured.w > 0.0);
        assert!(root.tree.node(iid).measured.w >= 100.0);
        {
            let comp = root.component_mut(iid).unwrap().as_any_mut().unwrap().downcast_mut::<SparkText>().unwrap();
            comp.prompt = "Type here".into();
        }
        root.dispatch(Event::with_pointer(EventKind::Click, iid, 5.0, 5.0));
        root.flush_events();
        let comp = root.component(iid).unwrap().as_any().unwrap().downcast_ref::<SparkText>().unwrap();
        assert_eq!(comp.clicks, 1);
        assert!(comp.focused);
    }

    #[test]
    fn spark_button_click_and_toggle_button() {
        let mut root = UiRoot::new(300.0, 300.0);
        let bid = root.mount(Some(Box::new(button("Press"))), None);
        root.dispatch(Event::with_pointer(EventKind::Click, bid, 5.0, 5.0));
        root.flush_events();
        let b = root.component(bid).unwrap().as_any().unwrap().downcast_ref::<SparkButton>().unwrap();
        assert_eq!(b.clicks, 1);
        assert_eq!(b.changes, 1);
        assert!(!b.selected);

        let tid = root.mount(Some(Box::new(SparkButton::new("spark.components.ToggleButton").with_label("T"))), None);
        root.validate();
        root.dispatch(Event::with_pointer(EventKind::Click, tid, 2.0, 2.0));
        root.flush_events();
        let t = root.component(tid).unwrap().as_any().unwrap().downcast_ref::<SparkButton>().unwrap();
        assert!(t.selected);
        assert_eq!(t.changes, 1);
        root.dispatch(Event::with_pointer(EventKind::Click, tid, 2.0, 2.0));
        root.flush_events();
        let t = root.component(tid).unwrap().as_any().unwrap().downcast_ref::<SparkButton>().unwrap();
        assert!(!t.selected);
    }

    #[test]
    fn spark_checkbox_and_radio_group_mutual_exclusion() {
        let mut root = UiRoot::new(300.0, 300.0);
        let cb = SparkButton::new("spark.components.CheckBox").with_label("Agree");
        let cid = root.mount(Some(Box::new(cb)), None);
        root.validate();
        root.dispatch(Event::with_pointer(EventKind::Click, cid, 2.0, 2.0));
        root.flush_events();
        assert!(root.tree.node(cid).selected);
        assert!(root.component(cid).unwrap().as_any().unwrap().downcast_ref::<SparkButton>().unwrap().selected);

        let r1 = SparkButton::new("spark.components.RadioButton").with_label("A").with_group("g1").with_value("a");
        let r2 = SparkButton::new("spark.components.RadioButton").with_label("B").with_group("g1").with_value("b");
        let id1 = root.mount(Some(Box::new(r1)), None);
        let id2 = root.mount(Some(Box::new(r2)), None);
        root.validate();
        root.dispatch(Event::with_pointer(EventKind::Click, id1, 2.0, 2.0));
        root.flush_events();
        assert!(root.tree.node(id1).selected);
        assert!(!root.tree.node(id2).selected);
        root.dispatch(Event::with_pointer(EventKind::Click, id2, 2.0, 2.0));
        root.flush_events();
        root.validate();
        assert!(!root.tree.node(id1).selected);
        assert!(root.tree.node(id2).selected);
        let c2 = root.component(id2).unwrap().as_any().unwrap().downcast_ref::<SparkButton>().unwrap();
        assert!(c2.selected);
        assert_eq!(c2.changes, 1);
    }

    #[test]
    fn spark_numeric_stepper_clamps_and_clicks() {
        let mut root = UiRoot::new(300.0, 300.0);
        let stepper = SparkNumericStepper::numeric_stepper().with_range(0.0, 5.0, 2.0).with_value(1.0);
        let id = root.mount(Some(Box::new(stepper)), None);
        root.validate();
        assert_eq!(root.tree.node(id).actual, Size::new(100.0, 22.0));
        // 上半区 → 增加。
        root.dispatch(Event::with_pointer(EventKind::Click, id, 10.0, 5.0));
        root.flush_events();
        {
            let c = root.component(id).unwrap().as_any().unwrap().downcast_ref::<SparkNumericStepper>().unwrap();
            assert_eq!(c.value, 3.0);
            assert_eq!(c.changes, 1);
        }
        // 下半区 → 减少。
        root.dispatch(Event::with_pointer(EventKind::Click, id, 10.0, 18.0));
        root.flush_events();
        let c = root.component(id).unwrap().as_any().unwrap().downcast_ref::<SparkNumericStepper>().unwrap();
        assert_eq!(c.value, 1.0);
        assert_eq!(c.display_text(), "1");
    }

    #[test]
    fn spark_spinner_clamps_maximum() {
        let mut root = UiRoot::new(300.0, 300.0);
        let sp = SparkNumericStepper::new("spark.components.Spinner").with_range(0.0, 100.0, 10.0);
        let id = root.mount(Some(Box::new(sp)), None);
        root.validate();
        for _ in 0..12 {
            root.dispatch(Event::with_pointer(EventKind::Click, id, 80.0, 10.0));
        }
        root.flush_events();
        let c = root.component(id).unwrap().as_any().unwrap().downcast_ref::<SparkNumericStepper>().unwrap();
        assert_eq!(c.value, 100.0);
        root.dispatch(Event::with_pointer(EventKind::Click, id, 5.0, 10.0));
        root.flush_events();
        let c = root.component(id).unwrap().as_any().unwrap().downcast_ref::<SparkNumericStepper>().unwrap();
        assert_eq!(c.value, 90.0);
    }

    #[test]
    fn spark_list_selects_row_and_dropdown_opens_then_selects() {
        let mut root = UiRoot::new(300.0, 300.0);
        let list = SparkList::list().with_items(["Red", "Green", "Blue"]);
        let lid = root.mount(Some(Box::new(list)), None);
        root.validate();
        // 行高 24，点第二行 y=30 → index 1。
        root.dispatch(Event::with_pointer(EventKind::Click, lid, 10.0, 30.0));
        root.flush_events();
        {
            let c = root.component(lid).unwrap().as_any().unwrap().downcast_ref::<SparkList>().unwrap();
            assert_eq!(c.selected_index, Some(1));
            assert_eq!(c.selected_item(), Some("Green"));
        }
        let ops = root.tree.node(lid).custom_draw.as_ref().unwrap().ops.clone();
        assert!(ops.iter().any(|op| matches!(op, DrawOp::Text { text, .. } if text == "Green")));

        let ddl = SparkList::drop_down_list().with_items(["One", "Two"]).with_selected_index(Some(0));
        let did = root.mount(Some(Box::new(ddl)), None);
        root.validate();
        // 关闭态点击 → 展开，不选中。
        root.dispatch(Event::with_pointer(EventKind::Click, did, 10.0, 10.0));
        root.flush_events();
        {
            let c = root.component(did).unwrap().as_any().unwrap().downcast_ref::<SparkList>().unwrap();
            assert!(c.open);
            assert_eq!(c.selected_index, Some(0));
        }
        // 展开态点击第二行（box 高 26，行高 24：y = 26 + 24 + 6 = 56）→ 选中 index 1。
        root.validate();
        root.dispatch(Event::with_pointer(EventKind::Click, did, 10.0, 56.0));
        root.flush_events();
        {
            let c = root.component(did).unwrap().as_any().unwrap().downcast_ref::<SparkList>().unwrap();
            assert!(!c.open);
            assert_eq!(c.selected_index, Some(1));
            assert_eq!(c.changes, 1);
        }
    }

    #[test]
    fn spark_slider_reuses_mx_slider_with_spark_class() {
        let mut root = UiRoot::new(300.0, 300.0);
        let id = root.mount(Some(Box::new(spark_slider(false))), None);
        root.validate();
        assert_eq!(root.tree.node(id).class_name, "spark.components.HSlider");
        let vid = root.mount(Some(Box::new(spark_slider(true))), None);
        root.validate();
        assert_eq!(root.tree.node(vid).class_name, "spark.components.VSlider");
        let c = root.component(id).unwrap();
        assert!(c.as_any().unwrap().downcast_ref::<crate::mx::controls::Slider>().is_some());
    }

    #[test]
    fn spark_skinnable_container_states_apply_after_validate() {
        use crate::mx::states::{State, StateOverride};
        let mut root = UiRoot::new(300.0, 300.0);
        let mut c = SparkContainer::new("spark.components.SkinnableContainer");
        c = c.with_state(State::new("open").with_override(
            StateOverride::set_property("text", "Opened").with_target_name("child"),
        ));
        let id = root.mount(Some(Box::new(c)), None);
        let child = root.mount(Some(Box::new(SparkText::label("Closed"))), Some(id));
        root.tree.node_mut(child).key = Some("child".into());
        root.validate();
        assert_eq!(root.tree.node(child).text, "Closed");
        root.component_mut(id)
            .unwrap()
            .as_any_mut()
            .unwrap()
            .downcast_mut::<SparkContainer>()
            .unwrap()
            .set_state("open");
        root.validate();
        assert_eq!(root.tree.node(child).text, "Opened");
        let c = root.component(id).unwrap().as_any().unwrap().downcast_ref::<SparkContainer>().unwrap();
        assert_eq!(c.states.changes, 1);
        assert_eq!(c.current_state(), "open");
    }

    #[test]
    fn spark_form_heading_measures_label_and_draws_text() {
        let mut root = UiRoot::new(200.0, 200.0);
        let mut h = SparkContainer::new("spark.components.FormHeading");
        h.title = "Account".into();
        let id = root.mount(Some(Box::new(h)), None);
        root.validate();
        assert!(root.tree.node(id).measured.w > 0.0);
        let ops = root.tree.node(id).custom_draw.as_ref().unwrap().ops.clone();
        assert!(ops.iter().any(|op| matches!(op, DrawOp::Text { text, .. } if text == "Account")));
    }
}
