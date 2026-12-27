//! mx.containers.Form / FormItem / Box / TitleWindow / ControlBar minimal layouts.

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

pub struct ControlBar { pub horizontal: bool }
impl Component for ControlBar {
    fn class_name(&self) -> &'static str { if self.horizontal { "mx.containers.ControlBar" } else { "mx.containers.ApplicationControlBar" } }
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
