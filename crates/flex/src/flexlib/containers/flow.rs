//! flexlib.containers.FlowBox / FlowContainer：基于 FlowLayout 的换行容器。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Size};
use crate::flexlib::layout::{flow_layout, flow_measure, FlowLayout};

pub struct FlowBox {
    pub layout: FlowLayout,
    pub children: Vec<String>,
}

impl FlowBox {
    pub fn new() -> Self {
        Self { layout: FlowLayout::default(), children: Vec::new() }
    }
    pub fn set_children(&mut self, children: Vec<String>) {
        self.children = children;
    }
    pub fn add_child(&mut self, child: impl Into<String>) {
        self.children.push(child.into());
    }
}

impl Default for FlowBox {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for FlowBox {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.FlowBox"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // FlexLib: 强制水平方向，布局委托 FlowLayout
        ctx.tree.node_mut(id).direction = crate::core::BoxDirection::Horizontal;
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        flow_measure(ctx, id, &self.layout)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        flow_layout(ctx, id, w, h, true, &self.layout);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

pub struct FlowContainer {
    pub layout: FlowLayout,
    pub children: Vec<String>,
    pub direction: crate::core::BoxDirection,
}

impl FlowContainer {
    pub fn new() -> Self {
        Self { layout: FlowLayout::default(), children: Vec::new(), direction: crate::core::BoxDirection::Horizontal }
    }
    pub fn set_children(&mut self, children: Vec<String>) {
        self.children = children;
    }
    pub fn add_child(&mut self, child: impl Into<String>) {
        self.children.push(child.into());
    }
    pub fn set_direction(&mut self, direction: crate::core::BoxDirection) {
        self.direction = direction;
    }
}

impl Default for FlowContainer {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for FlowContainer {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.FlowContainer"
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        flow_measure(ctx, id, &self.layout)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        flow_layout(ctx, id, w, h, true, &self.layout);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
