//! flexlib.controls.sliderClasses.SliderThumb：最小 thumb（尺寸/位置由 slider 布置）。

use crate::core::{BuildCtx, Component, LayoutCtx, NodeId, Px, Size};

pub struct SliderThumb {
    pub width: Px,
    pub height: Px,
    pub vertical: bool,
    pub ticks: u32,
    pub focused: bool,
}

impl SliderThumb {
    pub fn new(vertical: bool, width: Px, height: Px) -> Self {
        Self { width, height, vertical, ticks: 0, focused: false }
    }
    pub fn draw_focus(&mut self, is_focused: bool) -> bool {
        self.focused = is_focused;
        is_focused
    }
    pub fn horizontal() -> Self {
        Self::new(false, 12.0, 18.0)
    }
    pub fn vertical() -> Self {
        Self::new(true, 18.0, 12.0)
    }
    /// tick 支持：记录 swf tick 次数（最小可简化）。
    pub fn tick(&mut self) {
        self.ticks += 1;
    }
}

impl Default for SliderThumb {
    fn default() -> Self {
        Self::horizontal()
    }
}

impl Component for SliderThumb {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.sliderClasses.SliderThumb"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.width, self.height)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
