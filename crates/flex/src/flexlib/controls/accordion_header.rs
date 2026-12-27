//! flexlib.controls.{AccordionHeader, CanvasButtonAccordionHeader}：最小手风琴头部。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

/// 手风琴标题位置常量（对应 `flexlib.containers.accordionClasses.AccordionHeaderLocation`）。
pub struct AccordionHeaderLocation;

impl AccordionHeaderLocation {
    pub const ABOVE: &'static str = "above";
    pub const BELOW: &'static str = "below";
    pub const LEFT: &'static str = "left";
    pub const RIGHT: &'static str = "right";
}

pub struct AccordionHeader {
    pub label: String,
    pub selected: bool,
    pub clicks: usize,
    pub height: Px,
    pub focused: bool,
}

impl AccordionHeader {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            selected: false,
            clicks: 0,
            height: 22.0,
            focused: false,
        }
    }
    pub fn draw_focus(&mut self, is_focused: bool) -> bool {
        self.focused = is_focused;
        is_focused
    }
}

impl Default for AccordionHeader {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for AccordionHeader {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.AccordionHeader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let w = SimpleFontMetrics.measure(&self.label, 12.0).w + 16.0;
        Size::new(w.max(60.0), self.height)
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.selected = !self.selected;
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// CanvasButton 风格的 header：可容纳子组件，点击计数并切换 selected。
pub struct CanvasButtonAccordionHeader {
    pub label: String,
    pub selected: bool,
    pub clicks: usize,
    pub height: Px,
    pub min_width: Px,
    pub focused: bool,
}

impl CanvasButtonAccordionHeader {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            selected: false,
            clicks: 0,
            height: 22.0,
            min_width: 60.0,
            focused: false,
        }
    }
    pub fn draw_focus(&mut self, is_focused: bool) -> bool {
        self.focused = is_focused;
        is_focused
    }
}

impl Default for CanvasButtonAccordionHeader {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for CanvasButtonAccordionHeader {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.CanvasButtonAccordionHeader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = true; // CanvasButton 风格：内容子组件可交互
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let mut max_w = SimpleFontMetrics.measure(&self.label, 12.0).w + 16.0;
        let mut max_h = self.height;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible {
                continue;
            }
            let sz = if n.actual.w > 0.0 && n.actual.h > 0.0 {
                n.actual
            } else {
                n.explicit_or_measured()
            };
            max_w = max_w.max(n.pos.0 + sz.w);
            max_h = max_h.max(n.pos.1 + sz.h);
        }
        Size::new(max_w.max(self.min_width), max_h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        // 子组件百分比尺寸相对 header 区域
        for c in ctx.tree.node(id).children.clone() {
            let (pw, ph) = {
                let n = ctx.tree.node(c);
                (n.percent.w, n.percent.h)
            };
            if pw.is_finite() || ph.is_finite() {
                let n = ctx.tree.node_mut(c);
                if pw.is_finite() {
                    n.actual.w = w * pw / 100.0;
                }
                if ph.is_finite() {
                    n.actual.h = h * ph / 100.0;
                }
            }
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.selected = !self.selected;
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
