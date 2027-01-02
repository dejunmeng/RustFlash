//! mx.controls.HRule：水平分隔线（与 `VRule` 对应）。
//!
//! 对齐 Flex SDK `mx.controls.HRule`：`strokeWidth`（默认 1）、`strokeColor`
//! （默认 0x000000）、`shadowColor`（默认 0xFFFFFF）绘制两像素分隔线；
//! 测量高度为 `strokeWidth + 1`（含阴影线），宽度为 0（由父容器拉伸）。

use crate::core::{Component, DrawOp, DrawScene, LayoutCtx, NodeId, Px, Size};

#[derive(Clone, Debug)]
pub struct HRule {
    pub stroke_width: Px,
    pub stroke_color: u32,
    pub shadow_color: Option<u32>,
}

impl Default for HRule {
    fn default() -> Self {
        Self {
            stroke_width: 1.0,
            stroke_color: 0xFF000000,
            shadow_color: Some(0xFFFFFFFF),
        }
    }
}

impl HRule {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn stroke_color(mut self, color: u32) -> Self {
        self.stroke_color = color;
        self
    }
    pub fn stroke_width(mut self, width: Px) -> Self {
        self.stroke_width = width.max(0.0);
        self
    }
}

impl Component for HRule {
    fn class_name(&self) -> &'static str {
        "mx.controls.HRule"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(0.0, self.stroke_width + if self.shadow_color.is_some() { 1.0 } else { 0.0 })
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut ops = vec![DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h: self.stroke_width.max(1.0),
            fill: Some(self.stroke_color),
            border: None,
        }];
        if let Some(shadow) = self.shadow_color {
            ops.push(DrawOp::Rect {
                x: 0.0,
                y: self.stroke_width,
                w,
                h: 1.0,
                fill: Some(shadow),
                border: None,
            });
        }
        let _ = h;
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn hrule_measures_with_shadow_line() {
        let mut root = UiRoot::new(200.0, 50.0);
        let id = root.mount(Some(Box::new(HRule::new())), None);
        root.tree.node_mut(id).explicit.w = 120.0;
        root.validate();
        assert_eq!(root.tree.node(id).actual.w, 120.0);
        assert_eq!(root.tree.node(id).actual.h, 2.0);
        assert!(root.tree.node(id).custom_draw.is_some());
    }
}
