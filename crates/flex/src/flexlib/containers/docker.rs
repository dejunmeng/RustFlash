//! flexlib.containers.Docker：最小停靠容器（items / active_index / 点击循环）。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const TOOLBAR_HEIGHT: Px = 26.0;

pub struct Docker {
    pub items: Vec<String>,
    pub active_index: usize,
    pub clicks: usize,
    pub horizontal: bool,
    pub item_width: Px,
}

impl Docker {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            active_index: 0,
            clicks: 0,
            horizontal: true,
            item_width: 90.0,
        }
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }
    pub fn add_item(&mut self, label: impl Into<String>) {
        self.items.push(label.into());
    }
    pub fn active_item(&self) -> Option<&str> {
        self.items
            .get(self.active_index.min(self.items.len().saturating_sub(1)))
            .map(|s| s.as_str())
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.active_index = index;
            true
        } else {
            false
        }
    }
    pub fn next(&mut self) {
        if !self.items.is_empty() {
            self.active_index = (self.active_index + 1) % self.items.len();
        }
    }
    pub fn create_components_from_descriptors(&mut self, descriptors: Vec<String>) {
        for d in descriptors {
            self.add_item(d);
        }
    }
    pub fn measure_docker(&self) -> Size {
        let n = self.items.len();
        let max_label = self
            .items
            .iter()
            .map(|s| SimpleFontMetrics.measure(s, 12.0).w + 16.0)
            .fold(0.0f32, f32::max)
            .max(60.0);
        if self.horizontal {
            Size::new(n as Px * self.item_width, TOOLBAR_HEIGHT.max(max_label * 0.0 + TOOLBAR_HEIGHT))
        } else {
            Size::new(max_label, n as Px * TOOLBAR_HEIGHT)
        }
    }
}

impl Default for Docker {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for Docker {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.Docker"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.DockableToolBar");
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.explicit = if self.horizontal {
                Size::new(self.item_width, TOOLBAR_HEIGHT)
            } else {
                Size::new(90.0, TOOLBAR_HEIGHT)
            };
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            let _ = i;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_docker()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let kids = ctx.tree.node(id).children.clone();
        if self.horizontal {
            let iw = if !kids.is_empty() {
                (w / kids.len() as Px).max(1.0)
            } else {
                self.item_width
            };
            for (i, c) in kids.into_iter().enumerate() {
                let n = ctx.tree.node_mut(c);
                n.pos = (i as Px * iw, 0.0);
                n.actual = Size::new(iw, h.min(TOOLBAR_HEIGHT).max(TOOLBAR_HEIGHT));
                n.selected = i == self.active_index;
            }
        } else {
            for (i, c) in kids.into_iter().enumerate() {
                let n = ctx.tree.node_mut(c);
                n.pos = (0.0, i as Px * TOOLBAR_HEIGHT);
                n.actual = Size::new(w, TOOLBAR_HEIGHT);
                n.selected = i == self.active_index;
            }
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.next();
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
