//! flexlib.containers.{SuperTab, SuperTabNavigator}

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const TAB_HEIGHT: Px = 22.0;
pub const TAB_PADDING_X: Px = 8.0;

/// SuperTab（对应 `flexlib.controls.tabBarClasses.SuperTab`）：带标题/关闭策略/
/// 内容标签的标签页。关闭策略与 Legacy 一致：`close_always` / `close_selected` /
/// `close_rollover` / `close_never`。
pub struct SuperTab {
    pub title: String,
    pub closable: bool,
    pub content_label: String,
    pub clicks: usize,
    pub close_policy: &'static str,
    pub show_indicator: bool,
    pub indicator_x: Px,
    pub double_click_to_edit: bool,
    pub editable_label: bool,
    pub selected: bool,
    pub close_requested: bool,
}

impl SuperTab {
    pub const CLOSE_TAB_EVENT: &'static str = "closeTab";
    pub const CLOSE_ALWAYS: &'static str = "close_always";
    pub const CLOSE_SELECTED: &'static str = "close_selected";
    pub const CLOSE_ROLLOVER: &'static str = "close_rollover";
    pub const CLOSE_NEVER: &'static str = "close_never";

    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            closable: true,
            content_label: String::new(),
            clicks: 0,
            close_policy: Self::CLOSE_ROLLOVER,
            show_indicator: false,
            indicator_x: 0.0,
            double_click_to_edit: false,
            editable_label: false,
            selected: false,
            close_requested: false,
        }
    }

    pub fn set_close_policy(&mut self, policy: &'static str) {
        self.close_policy = policy;
    }

    /// 按关闭策略判断关闭按钮是否可见（Legacy `updateCloseButton` 语义）。
    pub fn show_close_button(&self, rollover: bool) -> bool {
        match self.close_policy {
            Self::CLOSE_ALWAYS => true,
            Self::CLOSE_ROLLOVER => rollover,
            Self::CLOSE_SELECTED => self.selected,
            _ => false,
        }
    }

    pub fn show_indicator_at(&mut self, x: Px) {
        self.show_indicator = true;
        self.indicator_x = x;
    }

    /// 请求关闭：记录 `CLOSE_TAB_EVENT`，实际移除由宿主（导航器）执行。
    pub fn close_tab(&mut self) -> bool {
        if self.close_policy == Self::CLOSE_NEVER || !self.closable {
            return false;
        }
        self.close_requested = true;
        true
    }
    pub fn with_content(mut self, content: impl Into<String>) -> Self {
        self.content_label = content.into();
        self
    }
    pub fn measured_size(&self) -> Size {
        let tw = SimpleFontMetrics.measure(&self.title, 12.0).w + TAB_PADDING_X * 2.0;
        let body = if self.content_label.is_empty() {
            60.0
        } else {
            SimpleFontMetrics.measure(&self.content_label, 12.0)
                .h
                .max(40.0)
        };
        Size::new(tw.max(80.0), TAB_HEIGHT + body)
    }
}

impl Default for SuperTab {
    fn default() -> Self {
        Self::new("")
    }
}

impl Component for SuperTab {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.SuperTab"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.content_label.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.content_label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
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

/// SuperTabNavigator：标签页导航器（tab header + 选中内容区）。
pub struct SuperTabNavigator {
    pub tabs: Vec<String>,
    pub selected_index: usize,
    pub close_count: usize,
    pub clicks: usize,
    pub tab_height: Px,
    pub content_height: Px,
    pub pop_up_button_policy: &'static str,
    pub scroll_speed: Px,
    pub drag_enabled: bool,
    pub drop_enabled: bool,
    pub min_tab_width: Px,
    pub tab_close_policies: Vec<Option<&'static str>>,
    pub last_style_change: Option<String>,
}

impl SuperTabNavigator {
    pub const POPUPPOLICY_AUTO: &'static str = "auto";
    pub const POPUPPOLICY_ON: &'static str = "on";
    pub const POPUPPOLICY_OFF: &'static str = "off";

    pub fn new() -> Self {
        Self {
            tabs: Vec::new(),
            selected_index: 0,
            close_count: 0,
            clicks: 0,
            tab_height: TAB_HEIGHT,
            content_height: 120.0,
            pop_up_button_policy: Self::POPUPPOLICY_AUTO,
            scroll_speed: 80.0,
            drag_enabled: false,
            drop_enabled: false,
            min_tab_width: 60.0,
            tab_close_policies: Vec::new(),
            last_style_change: None,
        }
    }
    pub fn initialize(&mut self) {
        self.selected_index = 0;
    }
    pub fn set_close_policy_for_tab(&mut self, index: usize, policy: &'static str) {
        if index < self.tabs.len() {
            if index >= self.tab_close_policies.len() {
                self.tab_close_policies.resize_with(index + 1, || None);
            }
            self.tab_close_policies[index] = Some(policy);
        }
    }
    pub fn get_close_policy_for_tab(&self, index: usize) -> Option<&'static str> {
        self.tab_close_policies.get(index).copied().flatten()
    }
    /// 重排标签（Legacy `reorderTabList`）：移动标签并修正选中。
    pub fn reorder_tab_list(&mut self, from: usize, to: usize) -> bool {
        if from >= self.tabs.len() || to >= self.tabs.len() || from == to {
            return false;
        }
        let tab = self.tabs.remove(from);
        self.tabs.insert(to, tab);
        if self.selected_index == from {
            self.selected_index = to;
        } else if from < self.selected_index && to >= self.selected_index {
            self.selected_index -= 1;
        } else if to < self.selected_index && from >= self.selected_index {
            self.selected_index += 1;
        }
        true
    }
    pub fn style_changed(&mut self, style_prop: &str) {
        self.last_style_change = Some(style_prop.to_string());
    }
    pub fn on_tween_update(&mut self, value: f32) {
        self.scroll_speed = value;
    }
    pub fn on_tween_end(&mut self, _value: f32) {
        self.selected_index = self.selected_index();
    }
    pub fn with_tabs(mut self, tabs: Vec<String>) -> Self {
        self.tabs = tabs;
        self
    }
    pub fn add_tab(&mut self, title: impl Into<String>) {
        self.tabs.push(title.into());
    }
    pub fn num_tabs(&self) -> usize {
        self.tabs.len()
    }
    pub fn selected_index(&self) -> usize {
        if self.tabs.is_empty() {
            0
        } else {
            self.selected_index.min(self.tabs.len() - 1)
        }
    }
    pub fn selected_tab(&self) -> Option<&str> {
        self.tabs.get(self.selected_index()).map(|s| s.as_str())
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.tabs.len() {
            self.selected_index = index;
            true
        } else {
            false
        }
    }
    pub fn select_next(&mut self) {
        if !self.tabs.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.tabs.len();
        }
    }
    pub fn close_selected(&mut self) -> bool {
        if self.tabs.is_empty() {
            return false;
        }
        let idx = self.selected_index();
        self.tabs.remove(idx);
        self.close_count += 1;
        if self.tabs.is_empty() {
            self.selected_index = 0;
        } else {
            self.selected_index = idx.min(self.tabs.len() - 1);
        }
        true
    }
    pub fn tab_width(&self, i: usize) -> Px {
        let title = self.tabs.get(i).map(|s| s.as_str()).unwrap_or("");
        (SimpleFontMetrics.measure(title, 12.0).w + TAB_PADDING_X * 2.0).max(60.0)
    }
    pub fn total_tabs_width(&self) -> Px {
        (0..self.tabs.len()).map(|i| self.tab_width(i)).sum()
    }
    pub fn measure_nav(&self) -> Size {
        let w = self.total_tabs_width().max(200.0);
        let h = self.tab_height + self.content_height;
        Size::new(w, h)
    }
    pub fn content_height_for(&self, h: Px) -> Px {
        (h - self.tab_height).max(0.0)
    }
}

impl Default for SuperTabNavigator {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for SuperTabNavigator {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.SuperTabNavigator"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        // tab header 子节点
        for (i, title) in self.tabs.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.SuperTabBar");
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
        // 内容区子节点
        let content = ctx.tree.add_node("flexlib.containers.SuperTab");
        {
            let cn = ctx.tree.node_mut(content);
            cn.text = self.selected_tab().unwrap_or("").to_string();
            cn.button_mode = false;
            cn.mouse_children = true;
            cn.tab_enabled = false;
        }
        ctx.tree.add_child(id, content);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_nav()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let tab_n = self.tabs.len();
        let kids = ctx.tree.node(id).children.clone();
        let headers = kids.iter().take(tab_n).copied().collect::<Vec<_>>();
        let mut x = 0.0f32;
        for (i, c) in headers.into_iter().enumerate() {
            let cw = self.tab_width(i);
            let n = ctx.tree.node_mut(c);
            n.pos = (x, 0.0);
            n.actual = Size::new(cw, self.tab_height);
            n.selected = i == self.selected_index();
            x += cw;
        }
        let content = kids.iter().skip(tab_n).next().copied();
        if let Some(c) = content {
            let n = ctx.tree.node_mut(c);
            n.pos = (0.0, self.tab_height);
            n.actual = Size::new(w, self.content_height_for(h));
            n.text = self.selected_tab().unwrap_or("").to_string();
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
