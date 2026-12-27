//! flexlib.controls.CanvasButton：可容纳 mx 子组件的按钮容器。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub struct CanvasButton {
    pub label: String,
    pub clicks: usize,
    pub font_size: Px,
    pub padding_x: Px,
    pub padding_y: Px,
}

impl CanvasButton {
    pub fn new() -> Self {
        Self {
            label: String::new(),
            clicks: 0,
            font_size: 12.0,
            padding_x: 8.0,
            padding_y: 4.0,
        }
    }
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    pub fn clicks(&self) -> usize {
        self.clicks
    }
}

impl Default for CanvasButton {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for CanvasButton {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.CanvasButton"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true; // 命中优先子组件，空白处命中按钮自身
        if !self.label.is_empty() {
            n.text = self.label.clone();
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        if !self.label.is_empty() {
            ctx.tree.node_mut(id).text = self.label.clone();
        }
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let mut max_w = 0.0f32;
        let mut max_h = 0.0f32;
        for c in children {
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
        if max_w == 0.0 && max_h == 0.0 {
            let ts = SimpleFontMetrics.measure(&self.label, self.font_size);
            return Size::new(ts.w + self.padding_x * 2.0, ts.h + self.padding_y * 2.0);
        }
        Size::new(max_w, max_h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        // 内部 canvas：子组件百分比尺寸相对按钮内容区
        let children = ctx.tree.node(id).children.clone();
        for c in children {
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
