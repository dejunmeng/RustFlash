//! flexlib.baseClasses.PopUpMenuButtonBase：菜单项/选中项/打开关闭状态与最小布局。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const DEFAULT_ITEM_HEIGHT: Px = 22.0;
pub const DEFAULT_MENU_PADDING: Px = 4.0;

#[derive(Clone, Debug)]
pub struct PopUpMenuButtonBase {
    pub items: Vec<String>,
    pub selected: Option<usize>,
    pub open: bool,
    pub clicks: usize,
    pub item_height: Px,
    pub padding: Px,
    pub open_count: usize,
    pub close_count: usize,
}

impl PopUpMenuButtonBase {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected: None,
            open: false,
            clicks: 0,
            item_height: DEFAULT_ITEM_HEIGHT,
            padding: DEFAULT_MENU_PADDING,
            open_count: 0,
            close_count: 0,
        }
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected.and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }
    pub fn open(&mut self) {
        if !self.open {
            self.open = true;
            self.open_count += 1;
        }
    }
    pub fn close(&mut self) {
        if self.open {
            self.open = false;
            self.close_count += 1;
        }
    }
    pub fn toggle(&mut self) {
        if self.open {
            self.close();
        } else {
            self.open();
        }
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn select_label(&mut self, label: &str) -> bool {
        if let Some(i) = self.items.iter().position(|s| s == label) {
            self.selected = Some(i);
            true
        } else {
            false
        }
    }
    pub fn min_width(&self) -> Px {
        let mut w = 0.0f32;
        for it in &self.items {
            w = w.max(SimpleFontMetrics.measure(it, 12.0).w);
        }
        w + self.padding * 2.0
    }
    pub fn menu_height(&self) -> Px {
        self.items.len() as Px * self.item_height + self.padding * 2.0
    }
    pub fn measure_base(&self) -> Size {
        Size::new(self.min_width().max(60.0), self.menu_height())
    }
    /// 菜单项节点布局（供派生控件复用）。
    pub fn layout_items(&self, id: NodeId, ctx: &mut LayoutCtx, w: Px) {
        let children = ctx.tree.node(id).children.clone();
        let mut y = self.padding;
        for (i, c) in children.into_iter().enumerate() {
            if i >= self.items.len() {
                break;
            }
            let n = ctx.tree.node_mut(c);
            n.selected = self.selected == Some(i);
            if !n.visible {
                continue;
            }
            let ch = n.actual.h.max(self.item_height);
            n.pos = (self.padding, y);
            let nw = (w - self.padding * 2.0).max(0.0);
            if nw > 0.0 {
                n.actual.w = nw;
            }
            y += ch;
        }
    }
    /// 为每个菜单项建子节点（若尚未创建）。
    pub fn setup_items(&self, id: NodeId, ctx: &mut BuildCtx) {
        let existing = ctx.tree.node(id).children.len();
        for (i, item) in self.items.iter().enumerate().skip(existing) {
            let child = ctx.tree.add_node("flexlib.controls.menuClasses.VerticalMenuItemRenderer");
            let n = ctx.tree.node_mut(child);
            n.text = item.clone();
            n.pos = (self.padding, self.padding + i as Px * self.item_height);
            n.explicit = Size::new(self.min_width(), self.item_height);
            n.measured = Size::new(self.min_width(), self.item_height);
            n.actual = Size::new(self.min_width(), self.item_height);
            n.button_mode = true;
            n.mouse_children = false;
            ctx.tree.add_child(id, child);
        }
    }
}

impl Default for PopUpMenuButtonBase {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for PopUpMenuButtonBase {
    fn class_name(&self) -> &'static str {
        "flexlib.baseClasses.PopUpMenuButtonBase"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        self.setup_items(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_base()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        self.layout_items(id, ctx, w);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            self.toggle();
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
