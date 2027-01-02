//! flexlib.controls.HSlider：水平 slider（无皮肤，基于 ExtendedSlider）。

use crate::core::{BuildCtx, Component, Event, LayoutCtx, NodeId, Px, Size};
use crate::flexlib::controls::sliderClasses::{ExtendedSlider, SliderKind};

pub struct HSlider {
    pub inner: ExtendedSlider,
}

impl HSlider {
    pub fn new() -> Self {
        Self {
            inner: ExtendedSlider::new(SliderKind::Horizontal, "flexlib.controls.HSlider"),
        }
    }
    pub fn value(&self) -> Px {
        self.inner.value()
    }
    pub fn range(&self) -> Px {
        self.inner.range()
    }
    pub fn set_value(&mut self, v: Px) -> bool {
        self.inner.set_value(v)
    }
    pub fn minimum(&self) -> Px {
        self.inner.minimum()
    }
    pub fn maximum(&self) -> Px {
        self.inner.maximum()
    }
    pub fn thumb_pos(&self, w: Px, h: Px) -> (Px, Px) {
        self.inner.thumb_pos(w, h)
    }
    pub fn value_to_position(&self, v: Px, track_len: Px) -> Px {
        self.inner.value_to_position(v, track_len)
    }
    pub fn position_to_value(&self, pos: Px, track_len: Px) -> Px {
        self.inner.position_to_value(pos, track_len)
    }
    pub fn click_at_local(&mut self, x: Px, y: Px, w: Px, h: Px) -> Px {
        self.inner.click_at_local(x, y, w, h)
    }
    pub fn drag_to_local(&mut self, x: Px, y: Px, w: Px, h: Px) -> Px {
        self.inner.drag_to_local(x, y, w, h)
    }
    pub fn drag_by(&mut self, delta: Px, w: Px, h: Px) -> Px {
        self.inner.drag_by(delta, w, h)
    }
    pub fn release(&mut self) {
        self.inner.release();
    }
    pub fn tick(&mut self, dt_ms: u32) -> bool {
        self.inner.tick(dt_ms)
    }
}

impl Default for HSlider {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for HSlider {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.HSlider"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.inner.setup_node(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.inner.measure_slider()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.inner.layout_node(id, ctx, w, h);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        self.inner.handle_event(id, ctx, ev);
    }
    fn wants_pointer_events(&self) -> bool {
        true
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
