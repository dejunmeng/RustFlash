//! flexlib.charts.HorizontalAxisDataSelector：横向数据选择器（最小实现）。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};

pub const ITEM_WIDTH: Px = 24.0;
pub const SELECTOR_HEIGHT: Px = 40.0;

pub struct HorizontalAxisDataSelector {
    pub values: Vec<f32>,
    pub selected: Option<usize>,
    pub clicks: usize,
    pub item_width: Px,
    pub height: Px,
    pub snap: bool,
    pub last_x: Px,
}

impl HorizontalAxisDataSelector {
    pub fn new() -> Self {
        Self {
            values: Vec::new(),
            selected: None,
            clicks: 0,
            item_width: ITEM_WIDTH,
            height: SELECTOR_HEIGHT,
            snap: true,
            last_x: 0.0,
        }
    }
    pub fn with_values(mut self, values: Vec<f32>) -> Self {
        self.values = values;
        self
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.values.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn selected_value(&self) -> Option<f32> {
        self.selected.and_then(|i| self.values.get(i).copied())
    }
    /// 吸附到最近数据点（Legacy `snap`）：按 x 像素取最近的 values 索引。
    pub fn snap_to(&mut self, x: Px) -> Option<usize> {
        if self.values.is_empty() {
            return None;
        }
        let idx = ((x / self.item_width.max(1.0)).round() as usize).min(self.values.len() - 1);
        self.selected = Some(idx);
        self.last_x = x;
        Some(idx)
    }
    pub fn select_next(&mut self) {
        if self.values.is_empty() {
            self.selected = None;
            return;
        }
        self.selected = Some(match self.selected {
            Some(i) => (i + 1) % self.values.len(),
            None => 0,
        });
    }
    pub fn measure_selector(&self) -> Size {
        let w = (self.values.len() as Px * self.item_width).max(self.item_width);
        Size::new(w, self.height)
    }
}

impl Default for HorizontalAxisDataSelector {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for HorizontalAxisDataSelector {
    fn class_name(&self) -> &'static str {
        "flexlib.charts.HorizontalAxisDataSelector"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        for (i, v) in self.values.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.charts.HorizontalAxisItem");
            let cn = ctx.tree.node_mut(child);
            cn.text = format!("{v}");
            cn.pos = (i as Px * self.item_width, 0.0);
            cn.explicit = Size::new(self.item_width, self.height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_selector()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (i as Px * self.item_width, 0.0);
            n.actual = Size::new(self.item_width, h.max(1.0));
            n.selected = self.selected == Some(i);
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
