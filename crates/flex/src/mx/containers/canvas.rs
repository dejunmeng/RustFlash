//! mx.containers.Canvas：子节点按自身 x/y 绝对定位（不参与盒式排布）。

use crate::core::{Component, LayoutCtx, NodeId, Size};

#[derive(Default)]
pub struct Canvas {
    pub measured: Size,
}

impl Canvas {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Component for Canvas {
    fn class_name(&self) -> &'static str {
        "mx.containers.Canvas"
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let mut max_w = 0.0f32;
        let mut max_h = 0.0f32;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            max_w = max_w.max(n.pos.0 + n.actual.w);
            max_h = max_h.max(n.pos.1 + n.actual.h);
        }
        Size::new(max_w, max_h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        // 子节点 percentWidth/Height 相对 Canvas 内容区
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
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
