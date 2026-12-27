//! mx.controls.Label：文本测量（使用 SimpleFontMetrics 近似）。

use crate::core::{
    BuildCtx, Component, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, TextMeasurer,
};

pub struct Label {
    pub text: String,
    pub font_size: Px,
}

impl Label {
    pub fn new(text: impl Into<String>) -> Self {
        Self { text: text.into(), font_size: 12.0 }
    }
    pub fn font_size(mut self, size: Px) -> Self {
        self.font_size = size;
        self
    }
}

impl Component for Label {
    fn class_name(&self) -> &'static str {
        "mx.controls.Label"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.text.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let m = SimpleFontMetrics.measure(&self.text, self.font_size);
        let n = ctx.tree.node_mut(id);
        n.text = self.text.clone();
        n.measured = m;
        n.explicit_or_measured();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        SimpleFontMetrics.measure(&self.text, self.font_size)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
