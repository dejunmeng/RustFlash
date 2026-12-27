//! flexlib.containers.{HAccordion, VAccordion}：包装 AccordionBase 的横向/纵向手风琴。

use crate::core::{BuildCtx, Component, Event, LayoutCtx, NodeId, Px, Size};
use crate::flexlib::baseClasses::AccordionBase;
use crate::flexlib::controls::AccordionHeaderLocation;

pub struct VAccordion {
    pub base: AccordionBase,
    pub header_location: &'static str,
}

impl VAccordion {
    pub fn new() -> Self {
        Self { base: AccordionBase::new(false), header_location: AccordionHeaderLocation::ABOVE }
    }
    pub fn set_header_location(&mut self, location: &'static str) {
        self.header_location = location;
    }
    pub fn add_panel(&mut self, label: impl Into<String>, w: Px, h: Px) {
        self.base.add_panel(label, w, h);
    }
    pub fn selected_index(&self) -> usize {
        self.base.selected_index()
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.base.selected_label()
    }
    pub fn select(&mut self, index: usize) -> bool {
        self.base.select(index)
    }
    pub fn clicks(&self) -> usize {
        self.base.clicks
    }
}

impl Default for VAccordion {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for VAccordion {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.VAccordion"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.base.create_children(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.base.measure_accordion()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.base.layout_accordion(id, ctx, w, h);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        self.base.on_event(id, ctx, ev);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

pub struct HAccordion {
    pub base: AccordionBase,
    pub header_location: &'static str,
}

impl HAccordion {
    pub fn new() -> Self {
        Self { base: AccordionBase::new(true), header_location: AccordionHeaderLocation::LEFT }
    }
    pub fn set_header_location(&mut self, location: &'static str) {
        self.header_location = location;
    }
    pub fn add_panel(&mut self, label: impl Into<String>, w: Px, h: Px) {
        self.base.add_panel(label, w, h);
    }
    pub fn selected_index(&self) -> usize {
        self.base.selected_index()
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.base.selected_label()
    }
    pub fn select(&mut self, index: usize) -> bool {
        self.base.select(index)
    }
    pub fn clicks(&self) -> usize {
        self.base.clicks
    }
}

impl Default for HAccordion {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for HAccordion {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.HAccordion"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.base.create_children(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.base.measure_accordion()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.base.layout_accordion(id, ctx, w, h);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        self.base.on_event(id, ctx, ev);
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
