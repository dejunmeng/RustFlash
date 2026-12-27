//! flexlib.scheduling.ScheduleViewer：最小调度视图（小时列 + 条目行）。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

pub const SLOT_WIDTH: Px = 30.0;
pub const HEADER_HEIGHT: Px = 24.0;
pub const ROW_HEIGHT: Px = 22.0;

pub struct ScheduleViewer {
    pub entries: Vec<String>,
    pub selected: Option<usize>,
    pub clicks: usize,
    pub start_hour: Px,
    pub end_hour: Px,
    /// 日期范围（毫秒值，Legacy `startDate` / `endDate`）。
    pub start_date: f64,
    pub end_date: f64,
    pub row_height: Px,
    pub zoom: f64,
    pub x_position: Px,
    pub y_position: Px,
    pub content_width: Px,
    pub allow_multiple_selection: bool,
    pub selected_items: Vec<usize>,
    pub background_items: Vec<String>,
}

impl ScheduleViewer {
    pub fn new() -> Self {
        Self {
            entries: Vec::new(),
            selected: None,
            clicks: 0,
            start_hour: 8.0,
            end_hour: 18.0,
            start_date: 0.0,
            end_date: 24.0 * 60.0 * 60.0 * 1000.0,
            row_height: ROW_HEIGHT,
            zoom: 1.0,
            x_position: 0.0,
            y_position: 0.0,
            content_width: 0.0,
            allow_multiple_selection: false,
            selected_items: Vec::new(),
            background_items: Vec::new(),
        }
    }

    pub fn total_milliseconds(&self) -> f64 {
        (self.end_date - self.start_date).max(0.0)
    }

    pub fn set_selected_item(&mut self, index: Option<usize>) {
        self.selected_items.clear();
        if let Some(i) = index.filter(|&i| i < self.entries.len()) {
            self.selected_items.push(i);
            self.selected = Some(i);
        } else {
            self.selected = None;
        }
    }

    pub fn set_selected_items(&mut self, indices: &[usize]) {
        self.selected_items = indices
            .iter()
            .copied()
            .filter(|&i| i < self.entries.len())
            .take(if self.allow_multiple_selection { usize::MAX } else { 1 })
            .collect();
        self.selected = self.selected_items.first().copied();
    }

    /// 定位到时间（毫秒）：按 content_width / totalMilliseconds 换算 xPosition。
    pub fn goto_time(&mut self, milliseconds: f64) {
        let total = self.total_milliseconds();
        if total <= 0.0 {
            self.x_position = 0.0;
            return;
        }
        self.x_position = (milliseconds * self.content_width as f64 / total) as Px;
    }

    /// 移动到时间（动画目标记录为 xPosition）。
    pub fn move_to_time(&mut self, milliseconds: f64) {
        self.goto_time(milliseconds);
    }

    /// 定位到条目：x 按条目起始时间，y 按行号。
    pub fn goto_entry(&mut self, index: usize) {
        if index < self.entries.len() {
            self.y_position = index as Px * self.row_height;
            self.goto_time(index as f64 * self.total_milliseconds() / self.entries.len().max(1) as f64);
        }
    }

    pub fn move_to_entry(&mut self, index: usize) {
        self.goto_entry(index);
    }
    pub fn with_entries(mut self, entries: Vec<String>) -> Self {
        self.entries = entries;
        self
    }
    pub fn with_hours(mut self, start: Px, end: Px) -> Self {
        self.start_hour = start;
        self.end_hour = end.max(start);
        self
    }
    pub fn hour_count(&self) -> usize {
        (self.end_hour.floor() as i32 - self.start_hour.ceil() as i32 + 1).max(0) as usize
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.entries.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected.and_then(|i| self.entries.get(i).map(|s| s.as_str()))
    }
    pub fn select_next(&mut self) {
        if self.entries.is_empty() {
            self.selected = None;
            return;
        }
        self.selected = Some(match self.selected {
            Some(i) => (i + 1) % self.entries.len(),
            None => 0,
        });
    }
    pub fn measure_viewer(&self) -> Size {
        let columns = self.hour_count();
        let w = (columns as Px * SLOT_WIDTH).max(120.0);
        let h = HEADER_HEIGHT + self.entries.len() as Px * ROW_HEIGHT;
        Size::new(w, h.max(HEADER_HEIGHT + ROW_HEIGHT))
    }
}

impl Default for ScheduleViewer {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ScheduleViewer {
    fn class_name(&self) -> &'static str {
        "flexlib.scheduling.ScheduleViewer"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        // 时间列标题占位子节点
        let first = self.start_hour.ceil() as i32;
        let last = self.end_hour.floor() as i32;
        for h in first..=last {
            let child = ctx.tree.add_node("flexlib.scheduling.ScheduleViewerHeader");
            let cn = ctx.tree.node_mut(child);
            cn.text = format!("{h}:00");
            cn.pos = ((h - first) as Px * SLOT_WIDTH, 0.0);
            cn.explicit = Size::new(SLOT_WIDTH, HEADER_HEIGHT);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
        // 条目行占位子节点
        let total_w = self.hour_count().max(4) as Px * SLOT_WIDTH;
        for entry in self.entries.iter() {
            let child = ctx.tree.add_node("flexlib.scheduling.scheduleClasses.SimpleScheduleEntry");
            let rn = ctx.tree.node_mut(child);
            rn.text = entry.clone();
            rn.explicit = Size::new(total_w, ROW_HEIGHT);
            rn.measured = rn.explicit;
            rn.actual = rn.explicit;
            rn.button_mode = true;
            rn.mouse_children = false;
            rn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_viewer()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        let cols = self.hour_count();
        let kids = ctx.tree.node(id).children.clone();
        let headers = kids.iter().take(cols).copied().collect::<Vec<_>>();
        for (i, c) in headers.into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (i as Px * SLOT_WIDTH, 0.0);
            n.actual = Size::new(SLOT_WIDTH, HEADER_HEIGHT);
        }
        let mut y = HEADER_HEIGHT;
        for (ri, c) in kids.into_iter().skip(cols).enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (0.0, y);
            n.actual = Size::new(w, ROW_HEIGHT);
            n.selected = self.selected == Some(ri);
            y += ROW_HEIGHT;
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.select_next();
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
