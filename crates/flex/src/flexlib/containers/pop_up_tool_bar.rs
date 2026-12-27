//! flexlib.containers.PopUpToolBar：可弹出工具条（items / open / 选中循环）。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const TOOLBAR_H: Px = 26.0;
/// 标题栏高度。
pub const TITLE_H: Px = 22.0;

pub struct PopUpToolBar {
    pub items: Vec<String>,
    pub open: bool,
    pub selected: Option<usize>,
    pub clicks: usize,
    pub item_width: Px,
}

impl PopUpToolBar {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            open: false,
            selected: None,
            clicks: 0,
            item_width: 40.0,
        }
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }
    pub fn add_item(&mut self, label: impl Into<String>) {
        self.items.push(label.into());
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected.and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    /// 标题栏文本（Legacy `getTitleBar` 的 Rust 侧：选中项或首项）。
    pub fn get_title_bar(&self) -> String {
        self.selected_label().unwrap_or_else(|| self.items.first().map(|s| s.as_str()).unwrap_or("")).to_string()
    }
    pub fn toggle_open(&mut self) {
        self.open = !self.open;
    }
    pub fn measure_bar(&self) -> Size {
        let tw = self
            .items
            .iter()
            .map(|s| SimpleFontMetrics.measure(s, 12.0).w + 12.0)
            .fold(0.0f32, f32::max);
        let w = (self.items.len() as Px * self.item_width).max(tw.max(60.0));
        Size::new(w, TOOLBAR_H)
    }
}

impl Default for PopUpToolBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for PopUpToolBar {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.PopUpToolBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        for item in self.items.iter() {
            let child = ctx.tree.add_node("flexlib.controls.DockableToolBar");
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.explicit = Size::new(self.item_width, TOOLBAR_H);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_bar()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        // Legacy PopUpToolBar 是 Panel：标题栏 + 单个工具条子组件。
        // Rust 侧以每项一个 DockableToolBar 子节点竖向堆叠于标题栏下方，
        // 仅 open 时可见；标题栏文本为选中项（无选中取首项）。
        let kids = ctx.tree.node(id).children.clone();
        for (i, c) in kids.into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (0.0, TITLE_H + i as Px * TOOLBAR_H);
            n.actual = Size::new(w.max(1.0), TOOLBAR_H);
            n.visible = self.open;
        }
        let n = ctx.tree.node_mut(id);
        n.text = self.get_title_bar();
        n.style_overrides.insert("open".into(), crate::core::StyleValue::Bool(self.open));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.open = !self.open;
            if !self.items.is_empty() {
                self.selected = Some(match self.selected {
                    Some(i) => (i + 1) % self.items.len(),
                    None => 0,
                });
            }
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
