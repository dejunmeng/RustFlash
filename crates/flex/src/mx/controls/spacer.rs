//! mx.controls.Spacer: flexible empty space.

use crate::core::{Component, LayoutCtx, NodeId, Size};

#[derive(Default)]
pub struct Spacer;

impl Component for Spacer {
    fn class_name(&self) -> &'static str { "mx.controls.Spacer" }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size { Size::default() }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
