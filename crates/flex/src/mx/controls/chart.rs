//! mx.charts.* 最小占位图表控件（非 AVM2；绘制边框、背景与标题文本）。

use crate::core::{BuildCtx, Color, Component, LayoutCtx, NodeId, Size};

pub struct Chart {
    pub class: &'static str,
    pub title: String,
    pub background: Color,
}

impl Chart {
    pub fn new(class: &'static str) -> Self {
        Self { class, title: String::new(), background: Color(0xFFFFFFFF) }
    }
}

impl Component for Chart {
    fn class_name(&self) -> &'static str { self.class }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.title.clone();
        n.background_color = Some(self.background);
        n.border_style = Some("solid".into());
        n.background_alpha = 1.0;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.title.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(300.0, 200.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct Legend {
    pub label: String,
}

impl Default for Legend {
    fn default() -> Self { Self { label: "Legend".into() } }
}

impl Component for Legend {
    fn class_name(&self) -> &'static str { "mx.charts.Legend" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(120.0, 24.0)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
