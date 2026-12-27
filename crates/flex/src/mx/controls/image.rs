//! mx.controls.Image: placeholder bitmap component (layout size driven by attributes).

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Size};

pub struct Image {
    pub source: String,
    pub width: f32,
    pub height: f32,
}

impl Image {
    pub fn new() -> Self {
        Self { source: String::new(), width: f32::NAN, height: f32::NAN }
    }
}

impl Component for Image {
    fn class_name(&self) -> &'static str { "mx.controls.Image" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        if self.width.is_finite() { n.explicit.w = self.width; }
        if self.height.is_finite() { n.explicit.h = self.height; }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(
            if self.width.is_finite() { self.width } else { 16.0 },
            if self.height.is_finite() { self.height } else { 16.0 },
        )
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
