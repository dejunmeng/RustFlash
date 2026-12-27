//! mx.containers.Panel：标题栏 + 内容区（首批固定 24px 标题高度）。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, TextMeasurer};

pub const HEADER_HEIGHT: Px = 24.0;

pub struct Panel {
    pub title: String,
    pub header_height: Px,
}

impl Panel {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: title.into(), header_height: HEADER_HEIGHT }
    }
}

impl Default for Panel {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for Panel {
    fn class_name(&self) -> &'static str {
        "mx.containers.Panel"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.title.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.title.clone();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let mut max_w = SimpleFontMetrics.measure(&self.title, 12.0).w;
        let mut sum_h = 0.0f32;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            max_w = max_w.max(n.actual.w);
            sum_h += n.actual.h;
        }
        Size::new(max_w, sum_h + self.header_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        let children = ctx.tree.node(id).children.clone();
        let mut y = self.header_height;
        for c in children {
            let (include, visible, ph, pw) = {
                let n = ctx.tree.node(c);
                (n.include_in_layout, n.visible, n.percent.h, n.percent.w)
            };
            if !include || !visible {
                continue;
            }
            let n = ctx.tree.node_mut(c);
            if pw.is_finite() {
                n.actual.w = w * pw / 100.0;
            }
            if ph.is_finite() {
                n.actual.h = (h - self.header_height).max(0.0) * ph / 100.0;
            }
            let ch = n.actual.h;
            n.pos = (0.0, y);
            y += ch;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
