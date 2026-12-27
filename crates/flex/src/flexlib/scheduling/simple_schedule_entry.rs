//! flexlib.scheduling.scheduleClasses.SimpleScheduleEntry：最小时段条目。

use crate::core::{
    BuildCtx, Component, Color, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size, TextMeasurer,
};

pub const ENTRY_HEIGHT: Px = 20.0;
pub const PX_PER_TIME_UNIT: Px = 20.0;

pub struct SimpleScheduleEntry {
    pub label: String,
    pub start: Px,
    pub end: Px,
    pub color: Color,
}

impl SimpleScheduleEntry {
    pub fn new(label: impl Into<String>, start: Px, end: Px) -> Self {
        Self {
            label: label.into(),
            start,
            end: end.max(start),
            color: Color::from_rgb(0x44, 0x88, 0xCC),
        }
    }
    pub fn duration(&self) -> Px {
        (self.end - self.start).max(0.0)
    }
    pub fn set_start(&mut self, start: Px) {
        self.start = start;
        self.end = self.end.max(start);
    }
    pub fn set_end(&mut self, end: Px) {
        self.end = end.max(self.start);
    }
    pub fn to_string(&self) -> String {
        format!("[object SimpleScheduleEntry label:{} start:{} end:{}]", self.label, self.start, self.end)
    }
    pub fn measured_size(&self) -> Size {
        let tw = SimpleFontMetrics.measure(&self.label, 12.0).w + 12.0;
        let w = tw.max(self.duration() * PX_PER_TIME_UNIT);
        Size::new(w.max(40.0), ENTRY_HEIGHT)
    }
}

impl Default for SimpleScheduleEntry {
    fn default() -> Self {
        Self::new("", 0.0, 1.0)
    }
}

impl Component for SimpleScheduleEntry {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.scheduleClasses.SimpleScheduleEntry"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.background_color = Some(self.color);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
