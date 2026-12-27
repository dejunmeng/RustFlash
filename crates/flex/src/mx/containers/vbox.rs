//! mx.containers.VBox：垂直盒式容器。

use crate::core::{BoxDirection, Component, LayoutCtx, NodeId, Size};
use crate::mx::core::container::{box_layout, box_measure, gaps};

pub struct VBox {
    pub v_gap: Option<f32>,
    pub h_gap: Option<f32>,
    pub h_align: crate::core::HAlign,
    pub v_align: crate::core::VAlign,
}

impl Default for VBox {
    fn default() -> Self {
        Self {
            v_gap: None,
            h_gap: None,
            h_align: crate::core::HAlign::Left,
            v_align: crate::core::VAlign::Top,
        }
    }
}

impl VBox {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Component for VBox {
    fn class_name(&self) -> &'static str {
        "mx.containers.VBox"
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_measure(ctx, id, BoxDirection::Vertical, self.h_gap.unwrap_or(hg), self.v_gap.unwrap_or(vg))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_layout(
            ctx,
            id,
            w,
            h,
            BoxDirection::Vertical,
            self.h_gap.unwrap_or(hg),
            self.v_gap.unwrap_or(vg),
            self.h_align,
            self.v_align,
        );
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
