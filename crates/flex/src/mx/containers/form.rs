//! mx.containers.Form / FormItem / Box / TitleWindow / ControlBar / ApplicationControlBar minimal layouts.

use crate::core::{
    BuildCtx, Component, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, TextMeasurer,
};
use crate::mx::core::container::{box_layout, box_measure, gaps};
use crate::mx::core::uicomponent::padding;
use crate::core::{BoxDirection, HAlign, VAlign};

pub struct Form;

impl Component for Form {
    fn class_name(&self) -> &'static str { "mx.containers.Form" }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_measure(ctx, id, BoxDirection::Vertical, hg, vg)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_layout(ctx, id, w, h, BoxDirection::Vertical, hg, vg, HAlign::Left, VAlign::Top);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct FormItem {
    pub label: String,
}

impl FormItem {
    pub fn new() -> Self { Self { label: String::new() } }
}

impl Component for FormItem {
    fn class_name(&self) -> &'static str { "mx.containers.FormItem" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let label_h = if self.label.is_empty() { 0.0 } else { SimpleFontMetrics.measure(&self.label, 12.0).h };
        let pad = padding(ctx.tree, id, ctx.styles);
        let children = ctx.tree.node(id).children.clone();
        let mut w = SimpleFontMetrics.measure(&self.label, 12.0).w;
        let mut h = label_h;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout { continue; }
            w = w.max(n.actual.w);
            h += n.actual.h;
        }
        Size::new(w + pad.horizontal(), h + pad.vertical())
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let pad = padding(ctx.tree, id, ctx.styles);
        let label_h = if self.label.is_empty() { 0.0 } else { SimpleFontMetrics.measure(&self.label, 12.0).h };
        let mut y = pad.top + label_h;
        let inner_w = (w - pad.horizontal()).max(0.0);
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout { continue; }
            let ch = n.actual.h;
            let (pw, ph) = (n.percent.w, n.percent.h);
            let n = ctx.tree.node_mut(c);
            if pw.is_finite() { n.actual.w = inner_w * pw / 100.0; }
            if ph.is_finite() { n.actual.h = (h - pad.vertical() - label_h).max(0.0) * ph / 100.0; }
            n.pos = (pad.left, y);
            y += ch;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct FlexBox { pub direction: BoxDirection }
impl Component for FlexBox {
    fn class_name(&self) -> &'static str { "mx.containers.Box" }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_measure(ctx, id, self.direction, hg, vg)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_layout(ctx, id, w, h, self.direction, hg, vg, HAlign::Left, VAlign::Top);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct TitleWindow { pub title: String, pub header_height: Px }
impl TitleWindow {
    pub fn new() -> Self { Self { title: String::new(), header_height: 24.0 } }
}
impl Component for TitleWindow {
    fn class_name(&self) -> &'static str { "mx.containers.TitleWindow" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.title.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.title.clone();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let mut w = SimpleFontMetrics.measure(&self.title, 12.0).w;
        let mut h = self.header_height;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout { continue; }
            w = w.max(n.actual.w);
            h += n.actual.h;
        }
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let mut y = self.header_height;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout { continue; }
            let ch = n.actual.h;
            let n = ctx.tree.node_mut(c);
            if n.percent.w.is_finite() { n.actual.w = w * n.percent.w / 100.0; }
            if n.percent.h.is_finite() { n.actual.h = (h - self.header_height).max(0.0) * n.percent.h / 100.0; }
            n.pos = (0.0, y);
            y += ch;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

/// `mx.containers.ControlBar`：底部/顶部控制条容器。
pub struct ControlBar { pub horizontal: bool }
impl Component for ControlBar {
    fn class_name(&self) -> &'static str { "mx.containers.ControlBar" }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_measure(ctx, id, if self.horizontal { BoxDirection::Horizontal } else { BoxDirection::Vertical }, hg, vg)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_layout(ctx, id, w, h, if self.horizontal { BoxDirection::Horizontal } else { BoxDirection::Vertical }, hg, vg, HAlign::Left, VAlign::Top);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

/// `mx.containers.ApplicationControlBar`：应用顶部控制栏。
///
/// Legacy Flex 中它继承自 `ControlBar`，默认横向单行、浅蓝渐变背景，并支持
/// `dock` 属性。这里补齐为独立组件类（此前被错误折叠成纵向排列的 ControlBar），
/// 同时给默认内边距与一个可分配剩余宽度的 `Spacer` 语义：带百分比/Fill 宽度的
/// `mx.controls.Spacer` 会吃掉剩余空间，从而把后续控件推到右侧。
pub struct ApplicationControlBar {
    pub dock: bool,
}

impl ApplicationControlBar {
    pub fn new() -> Self {
        Self { dock: true }
    }
}

impl Default for ApplicationControlBar {
    fn default() -> Self {
        Self::new()
    }
}

fn bar_ensure_defaults(tree: &mut crate::core::Tree, id: NodeId) {
    let n = tree.node_mut(id);
    n.style_overrides.entry("paddingTop".into()).or_insert(crate::core::StyleValue::Number(4.0));
    n.style_overrides.entry("paddingBottom".into()).or_insert(crate::core::StyleValue::Number(4.0));
    n.style_overrides.entry("paddingLeft".into()).or_insert(crate::core::StyleValue::Number(8.0));
    n.style_overrides.entry("paddingRight".into()).or_insert(crate::core::StyleValue::Number(8.0));
    n.style_overrides.entry("horizontalGap".into()).or_insert(crate::core::StyleValue::Number(6.0));
}

impl Component for ApplicationControlBar {
    fn class_name(&self) -> &'static str { "mx.containers.ApplicationControlBar" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        bar_ensure_defaults(ctx.tree, id);
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        bar_ensure_defaults(ctx.tree, id);
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let pad = crate::mx::core::uicomponent::padding(ctx.tree, id, ctx.styles);
        let (hg, _) = gaps(ctx.tree, id, ctx.styles);
        let children: Vec<NodeId> = ctx.tree.node(id).children.clone();
        let mut total_w = 0.0f32;
        let mut max_h = 0.0f32;
        let mut count = 0usize;
        for c in children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            let flexible = n.class_name == "mx.controls.Spacer" && n.percent.w.is_finite();
            if !flexible {
                let s = n.actual;
                let w = if s.w > 0.0 { s.w } else { n.explicit_or_measured().w };
                let h = if s.h > 0.0 { s.h } else { n.explicit_or_measured().h };
                total_w += w;
                max_h = max_h.max(h);
                count += 1;
            }
        }
        if count > 1 {
            total_w += hg * (count - 1) as f32;
        }
        Size::new(total_w + pad.horizontal(), max_h + pad.vertical())
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let pad = crate::mx::core::uicomponent::padding(ctx.tree, id, ctx.styles);
        let (hg, _) = gaps(ctx.tree, id, ctx.styles);
        let inner_w = (w - pad.horizontal()).max(0.0);
        let inner_h = (h - pad.vertical()).max(0.0);
        let children: Vec<NodeId> = ctx.tree.node(id).children.clone();
        let mut fixed_w = 0.0f32;
        let mut flex_weight = 0.0f32;
        let mut visible: Vec<(NodeId, bool, f32, f32)> = Vec::new();
        for &c in &children {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            let flexible = n.class_name == "mx.controls.Spacer" && n.percent.w.is_finite();
            if flexible {
                flex_weight += n.percent.w.max(0.0);
                visible.push((c, true, 0.0, n.percent.w.max(0.0)));
            } else {
                let mut cw = n.actual.w;
                if !cw.is_finite() || cw <= 0.0 {
                    cw = n.explicit_or_measured().w;
                }
                let mut ch = n.actual.h;
                if !ch.is_finite() || ch <= 0.0 {
                    ch = n.explicit_or_measured().h;
                }
                if cw.is_finite() && cw > 0.0 {
                    fixed_w += cw;
                }
                visible.push((c, false, cw, ch));
            }
        }
        let gaps_total = hg * visible.len().saturating_sub(1) as f32;
        let remaining = (inner_w - fixed_w - gaps_total).max(0.0);
        let mut cursor = pad.left;
        for (i, (c, flexible, cw, ch)) in visible.into_iter().enumerate() {
            if i > 0 {
                cursor += hg;
            }
            let (out_w, out_h) = if flexible {
                let share = if flex_weight > 0.0 {
                    remaining * (ch / flex_weight)
                } else {
                    0.0
                };
                (share.max(0.0), inner_h)
            } else {
                (cw, ch)
            };
            let y = pad.top + (inner_h - out_h).max(0.0) * 0.5;
            let n = ctx.tree.node_mut(c);
            n.actual.w = out_w;
            n.actual.h = if flexible { out_h } else { n.actual.h };
            n.pos = (cursor, y);
            cursor += out_w;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

pub struct ViewStack { pub selected_index: usize }
impl Component for ViewStack {
    fn class_name(&self) -> &'static str { "mx.containers.ViewStack" }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let mut w = 0.0f32;
        let mut h = 0.0f32;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            w = w.max(n.actual.w);
            h = h.max(n.actual.h);
        }
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.visible = i == self.selected_index;
            if n.percent.w.is_finite() { n.actual.w = w * n.percent.w / 100.0; }
            if n.percent.h.is_finite() { n.actual.h = h * n.percent.h / 100.0; }
            n.pos = (0.0, 0.0);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

/// `mx.containers.FormHeading`：表单分组标题（对应 Flex `FormHeading.as`）。
///
/// 对齐行为：`label` 显示在标题位置；`labelWidth` 为标签列宽（默认继承 Form）；
/// 子项为若干 `FormItem`，在标题下方竖向排布。测量高度 = 标题高 + 子项高度和。
#[derive(Clone, Debug)]
pub struct FormHeading {
    pub label: String,
    pub label_width: Px,
    pub vertical_gap: Px,
    pub font_size: Px,
}

impl Default for FormHeading {
    fn default() -> Self {
        Self::new()
    }
}

impl FormHeading {
    pub fn new() -> Self {
        Self {
            label: String::new(),
            label_width: 80.0,
            vertical_gap: 6.0,
            font_size: 12.0,
        }
    }
    pub fn with_label(mut self, label: impl Into<String>) -> Self {
        self.label = label.into();
        self
    }
    /// 标题高度（含与子项间距）。
    pub fn heading_height(&self) -> Px {
        if self.label.is_empty() {
            0.0
        } else {
            SimpleFontMetrics.measure(&self.label, self.font_size).h + self.vertical_gap
        }
    }
}

impl Component for FormHeading {
    fn class_name(&self) -> &'static str {
        "mx.containers.FormHeading"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let hh = self.heading_height();
        let lw = SimpleFontMetrics.measure(&self.label, self.font_size).w;
        let mut w = lw;
        let mut h = hh;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            let s = n.explicit_or_measured();
            w = w.max(s.w);
            h += s.h;
        }
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let hh = self.heading_height();
        let mut y = hh;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            let ch = n.actual.h.max(n.explicit_or_measured().h);
            let n = ctx.tree.node_mut(c);
            if n.percent.w.is_finite() {
                let pw = n.percent.w;
                n.actual.w = w * pw / 100.0;
            }
            if n.percent.h.is_finite() {
                let ph = n.percent.h;
                n.actual.h = (h - hh).max(0.0) * ph / 100.0;
            }
            n.pos = (0.0, y);
            y += ch;
        }
        // 标题以文本绘制。
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        use crate::core::{DrawOp, DrawScene};
        let ops = if self.label.is_empty() {
            Vec::new()
        } else {
            vec![
                DrawOp::Line {
                    x1: 0.0,
                    y1: m.h * 0.5,
                    x2: 0.0,
                    y2: m.h * 0.5,
                    width: 1.0,
                    color: 0xFFCCCCCC,
                },
                DrawOp::Text {
                    pivot_x: 0.0,
                    pivot_y: 0.0,
                    offset_x: 0.0,
                    offset_y: 0.0,
                    text: self.label.clone(),
                    w: m.w + 2.0,
                    h: m.h,
                    size: self.font_size,
                    color: 0xFF333333,
                    angle_deg: 0.0,
                },
            ]
        };
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

#[cfg(test)]
mod form_heading_tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn form_heading_lays_out_items_below_label() {
        let mut root = UiRoot::new(300.0, 200.0);
        let fh = root.mount(
            Some(Box::new(FormHeading::new().with_label("Account"))),
            None,
        );
        root.tree.node_mut(fh).explicit = Size::new(200.0, 120.0);
        let item = root.mount(Some(Box::new(FormItem::new())), Some(fh));
        root.tree.node_mut(item).explicit = Size::new(180.0, 24.0);
        root.validate();
        let heading_h = SimpleFontMetrics.measure("Account", 12.0).h + 6.0;
        assert_eq!(root.tree.node(item).pos, (0.0, heading_h));
        assert_eq!(root.tree.node(item).actual.h, 24.0);
        assert!(root.tree.node(fh).measured.h >= heading_h + 24.0);
    }
}
