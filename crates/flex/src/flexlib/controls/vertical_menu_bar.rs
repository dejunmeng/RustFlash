//! flexlib.controls.VerticalMenuBar：垂直菜单项堆叠与最小宽度测量。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const DEFAULT_ITEM_HEIGHT: Px = 22.0;

pub struct VerticalMenuBar {
    pub items: Vec<String>,
    pub item_height: Px,
    pub item_gap: Px,
    pub padding_x: Px,
    pub padding_y: Px,
    pub selected: Option<usize>,
    pub clicks: usize,
}

impl VerticalMenuBar {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            item_height: DEFAULT_ITEM_HEIGHT,
            item_gap: 0.0,
            padding_x: 8.0,
            padding_y: 4.0,
            selected: None,
            clicks: 0,
        }
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }
    /// 最小宽度测量：最长菜单项文本宽度 + 左右内边距。
    pub fn min_width(&self) -> Px {
        let mut max_w = 0.0f32;
        for it in &self.items {
            max_w = max_w.max(SimpleFontMetrics.measure(it, 12.0).w);
        }
        max_w + self.padding_x * 2.0
    }
    pub fn get_menu_at(&self, index: usize) -> Option<&str> {
        self.items.get(index).map(|s| s.as_str())
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn total_height(&self) -> Px {
        if self.items.is_empty() {
            return self.padding_y * 2.0;
        }
        self.items.len() as Px * self.item_height
            + (self.items.len() - 1) as Px * self.item_gap
            + self.padding_y * 2.0
    }
}

impl Default for VerticalMenuBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for VerticalMenuBar {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.VerticalMenuBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        // 为每个菜单项建一个子节点，便于命中测试与后续渲染
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.menuClasses.VerticalMenuItemRenderer");
            let n = ctx.tree.node_mut(child);
            n.text = item.clone();
            n.pos = (
                self.padding_x,
                self.padding_y + i as Px * (self.item_height + self.item_gap),
            );
            n.explicit = Size::new(self.min_width(), self.item_height);
            n.measured = Size::new(self.min_width(), self.item_height);
            n.actual = Size::new(self.min_width(), self.item_height);
            n.button_mode = true;
            n.mouse_children = false;
            ctx.tree.add_child(id, child);
        }
        let n = ctx.tree.node_mut(id);
        n.button_mode = false;
        n.mouse_children = true;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.min_width(), self.total_height())
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, _h: f32) {
        let min_w = self.min_width();
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (
                self.padding_x,
                self.padding_y + i as Px * (self.item_height + self.item_gap),
            );
            n.actual = Size::new((w - self.padding_x * 2.0).max(min_w - self.padding_x * 2.0), self.item_height);
        }
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
