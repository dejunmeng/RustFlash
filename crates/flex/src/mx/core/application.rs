//! mx.core.Application：根容器，应用的 layout(vertical/horizontal) 决定子节点排布。

use super::container::{box_layout, box_measure, gaps};
use crate::core::{
    BoxDirection, Component, HAlign, LayoutCtx, NodeId, Px, Size, VAlign,
};

pub struct Application {
    pub direction: BoxDirection,
    pub width: Px,
    pub height: Px,
    pub h_align: HAlign,
    pub v_align: VAlign,
}

impl Application {
    pub fn new(width: Px, height: Px) -> Self {
        Self {
            direction: BoxDirection::Vertical,
            width,
            height,
            h_align: HAlign::Left,
            v_align: VAlign::Top,
        }
    }
    pub fn with_layout(mut self, dir: BoxDirection) -> Self {
        self.direction = dir;
        self
    }
    /// 子节点在交叉轴/主轴上的对齐方式（应用根跟随窗口尺寸时可居中）。
    pub fn with_align(mut self, h_align: HAlign, v_align: VAlign) -> Self {
        self.h_align = h_align;
        self.v_align = v_align;
        self
    }
}

impl Component for Application {
    fn class_name(&self) -> &'static str {
        "mx.core.Application"
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        // 根尺寸由宿主窗口决定（ctx.available 即 UiRoot::size）
        let avail = ctx.available;
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        let m = box_measure(ctx, id, self.direction, hg, vg);
        // 内容超出时至少保证能容纳内容
        Size::new(avail.w.max(m.w), avail.h.max(m.h))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_layout(
            ctx,
            id,
            w,
            h,
            self.direction,
            hg,
            vg,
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
