//! flexlib.controls.DockableToolBar：最小高 26 的可停靠工具条。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const MIN_HEIGHT: Px = 26.0;

pub struct DockableToolBar {
    pub label: String,
    pub docked: bool,
    pub clicks: usize,
    pub height: Px,
    pub draggable: bool,
    pub initial_position: String,
    pub width: Px,
}

impl DockableToolBar {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            docked: true,
            clicks: 0,
            height: MIN_HEIGHT,
            draggable: true,
            initial_position: "top".to_string(),
            width: f32::NAN,
        }
    }
    pub fn toggle_docked(&mut self) {
        self.docked = !self.docked;
    }
    pub fn is_docked(&self) -> bool {
        self.docked
    }
    /// Legacy `getExplicitOrMeasuredWidth`：显式宽度优先，否则按标签测量。
    pub fn get_explicit_or_measured_width(&self) -> Px {
        if self.width.is_finite() && self.width > 0.0 {
            self.width
        } else {
            (crate::core::SimpleFontMetrics.measure(&self.label, 12.0).w + 16.0).max(40.0)
        }
    }
}

impl Default for DockableToolBar {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for DockableToolBar {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.DockableToolBar"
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
        let tw = SimpleFontMetrics.measure(&self.label, 12.0).w + 16.0;
        Size::new(tw.max(40.0), self.height.max(MIN_HEIGHT))
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.toggle_docked();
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
