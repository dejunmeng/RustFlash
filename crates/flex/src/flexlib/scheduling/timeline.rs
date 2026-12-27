//! flexlib.scheduling.Timeline：横向时间轴（刻度标签 + 当前时间标记）。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

pub const TIMELINE_HEIGHT: Px = 28.0;
pub const PX_PER_UNIT: Px = 30.0;

pub struct Timeline {
    pub start_time: Px,
    pub end_time: Px,
    pub current_time: Px,
    pub clicks: usize,
    pub step: Px,
}

impl Timeline {
    pub fn new() -> Self {
        Self {
            start_time: 0.0,
            end_time: 24.0,
            current_time: 0.0,
            clicks: 0,
            step: 1.0,
        }
    }
    pub fn set_start_time(&mut self, value: Px) {
        self.start_time = value;
        self.end_time = self.end_time.max(value);
        self.current_time = self.current_time.clamp(self.start_time, self.end_time);
    }
    pub fn set_end_time(&mut self, value: Px) {
        self.end_time = value.max(self.start_time);
        self.current_time = self.current_time.clamp(self.start_time, self.end_time);
    }
    pub fn set_current_time(&mut self, value: Px) {
        self.current_time = value.clamp(self.start_time, self.end_time);
    }
    pub fn set_step(&mut self, step: Px) {
        self.step = step.max(0.0);
    }
    pub fn with_range(mut self, start: Px, end: Px) -> Self {
        self.start_time = start;
        self.end_time = end.max(start);
        self.current_time = start;
        self
    }
    pub fn span(&self) -> Px {
        (self.end_time - self.start_time).max(0.0)
    }
    pub fn time_to_x(&self, t: Px) -> Px {
        (t - self.start_time).clamp(0.0, self.span()) * PX_PER_UNIT
    }
    pub fn x_to_time(&self, x: Px) -> Px {
        self.start_time + (x / PX_PER_UNIT).clamp(0.0, self.span())
    }
    pub fn tick_count(&self) -> usize {
        // 整数刻度：start..=end 的整点
        let first = self.start_time.ceil() as i32;
        let last = self.end_time.floor() as i32;
        if last < first {
            0
        } else {
            (last - first + 1) as usize
        }
    }
    pub fn advance_current(&mut self) {
        let next = self.current_time + self.step;
        if next > self.end_time {
            self.current_time = self.start_time;
        } else {
            self.current_time = next;
        }
    }
    pub fn measure_timeline(&self) -> Size {
        Size::new((self.span() * PX_PER_UNIT).max(60.0), TIMELINE_HEIGHT)
    }
}

impl Default for Timeline {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Timeline {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.Timeline"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        let first = self.start_time.ceil() as i32;
        let last = self.end_time.floor() as i32;
        for t in first..=last {
            let child = ctx.tree.add_node("flexlib.scheduling.TimelineTick");
            let cn = ctx.tree.node_mut(child);
            cn.text = format!("{t}:00");
            cn.pos = (self.time_to_x(t as Px), 0.0);
            cn.explicit = Size::new(PX_PER_UNIT, TIMELINE_HEIGHT);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
        // 当前时间标记子节点
        let marker = ctx.tree.add_node("flexlib.scheduling.TimelineMarker");
        {
            let mn = ctx.tree.node_mut(marker);
            mn.pos = (self.time_to_x(self.current_time), 0.0);
            mn.explicit = Size::new(2.0, TIMELINE_HEIGHT);
            mn.measured = mn.explicit;
            mn.actual = mn.explicit;
            mn.tab_enabled = false;
        }
        ctx.tree.add_child(id, marker);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_timeline()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, h: Px) {
        let kids = ctx.tree.node(id).children.clone();
        let ticks = self.tick_count();
        // 刻度标签
        for (i, c) in kids.iter().take(ticks).copied().enumerate() {
            let t = self.start_time.ceil() as i32 + i as i32;
            let n = ctx.tree.node_mut(c);
            n.pos = (self.time_to_x(t as Px), 0.0);
            n.actual = Size::new(PX_PER_UNIT, h.max(TIMELINE_HEIGHT));
        }
        // 标记
        if let Some(m) = kids.iter().skip(ticks).next().copied() {
            let x = self.time_to_x(self.current_time);
            let n = ctx.tree.node_mut(m);
            n.pos = (x, 0.0);
            n.actual = Size::new(2.0, h.max(TIMELINE_HEIGHT));
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.advance_current();
            ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
