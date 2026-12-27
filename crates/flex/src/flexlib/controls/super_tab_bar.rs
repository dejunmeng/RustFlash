//! flexlib.controls.SuperTabBar：横向 tab 标题栏。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const BAR_HEIGHT: Px = 22.0;
pub const TAB_PADDING: Px = 8.0;

pub struct SuperTabBar {
    pub tabs: Vec<String>,
    pub selected_index: usize,
    pub clicks: usize,
    pub tab_height: Px,
    pub close_policy: &'static str,
    pub tab_close_policies: Vec<Option<&'static str>>,
    pub drag_enabled: bool,
    pub drop_enabled: bool,
    pub editable_tab_labels: bool,
    pub last_event: Option<String>,
}

impl SuperTabBar {
    pub const TABS_REORDERED: &'static str = "tabsReordered";

    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            selected_index: 0,
            clicks: 0,
            tab_height: BAR_HEIGHT,
            close_policy: "close_rollover",
            tab_close_policies: Vec::new(),
            drag_enabled: false,
            drop_enabled: false,
            editable_tab_labels: false,
            last_event: None,
        }
    }
    pub fn set_close_policy(&mut self, policy: &'static str) {
        self.close_policy = policy;
    }
    pub fn set_close_policy_for_tab(&mut self, index: usize, policy: &'static str) {
        if index < self.tabs.len() {
            if index >= self.tab_close_policies.len() {
                self.tab_close_policies.resize_with(index + 1, || None);
            }
            self.tab_close_policies[index] = Some(policy);
        }
    }
    pub fn get_close_policy_for_tab(&self, index: usize) -> &'static str {
        self.tab_close_policies.get(index).copied().flatten().unwrap_or(self.close_policy)
    }
    /// 关闭按钮点击：移除标签并修正选中（Legacy `onCloseTabClicked`）。
    pub fn on_close_tab_clicked(&mut self, index: usize) -> bool {
        if index >= self.tabs.len() {
            return false;
        }
        self.tabs.remove(index);
        if index < self.tab_close_policies.len() {
            self.tab_close_policies.remove(index);
        }
        self.selected_index = self.selected_index.min(self.tabs.len().saturating_sub(1));
        self.last_event = Some("closeTab".to_string());
        true
    }
    pub fn reorder(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        self.last_event = Some(Self::TABS_REORDERED.to_string());
        true
    }
    pub fn reset_tabs(&mut self) {
        self.selected_index = 0;
        self.last_event = None;
    }
    pub fn with_tabs(mut self, tabs: Vec<String>) -> Self {
        self.tabs = tabs;
        self
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.selected_index = index;
            true
        } else {
            false
        }
    }
    pub fn selected_tab(&self) -> Option<&str> {
        self.tabs
            .get(self.selected_index.min(self.tabs.len().saturating_sub(1)))
            .map(|s| s.as_str())
    }
    pub fn tab_width(&self, i: usize) -> Px {
        let title = self.tabs.get(i).map(|s| s.as_str()).unwrap_or("");
        (SimpleFontMetrics.measure(title, 12.0).w + TAB_PADDING * 2.0).max(50.0)
    }
    pub fn total_width(&self) -> Px {
        (0..self.tabs.len()).map(|i| self.tab_width(i)).sum()
    }
}

impl Default for SuperTabBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for SuperTabBar {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.SuperTabBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        for (i, title) in self.tabs.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.containers.SuperTab");
            let cw = self.tab_width(i);
            let cn = ctx.tree.node_mut(child);
            cn.text = title.clone();
            cn.explicit = Size::new(cw, self.tab_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(self.total_width().max(60.0), self.tab_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let mut x = 0.0f32;
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let cw = self.tab_width(i);
            let n = ctx.tree.node_mut(c);
            n.pos = (x, 0.0);
            n.actual = Size::new(cw, self.tab_height);
            n.selected = i == self.selected_index;
            x += cw;
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.tabs.is_empty() {
                self.selected_index = (self.selected_index + 1) % self.tabs.len();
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
