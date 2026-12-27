//! mx.controls.Button：文字按钮，可点击并计数（后续接入 Action 回调）。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

#[derive(Default)]
pub struct Button {
    pub label: String,
    pub clicks: usize,
    pub action: Option<String>,
    pub font_size: Px,
    pub padding_x: Px,
    pub padding_y: Px,
}

impl Button {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            clicks: 0,
            action: None,
            font_size: 12.0,
            padding_x: 12.0,
            padding_y: 4.0,
        }
    }
    pub fn click_action(mut self, name: impl Into<String>) -> Self {
        self.action = Some(name.into());
        self
    }
    pub fn clicks(&self) -> usize {
        self.clicks
    }
}

impl Component for Button {
    fn class_name(&self) -> &'static str {
        "mx.controls.Button"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false; // 按钮命中自身
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let ts = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new(ts.w + self.padding_x * 2.0, ts.h + self.padding_y * 2.0)
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
        }
    }
    fn action(&self) -> Option<&str> {
        self.action.as_deref()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
