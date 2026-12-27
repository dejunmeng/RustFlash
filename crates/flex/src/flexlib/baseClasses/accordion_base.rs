//! flexlib.baseClasses.AccordionBase：子面板列表/selectedIndex/selectedChild 与最小布局测量。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const DEFAULT_HEADER_HEIGHT: Px = 22.0;
pub const HEADER_PADDING: Px = 8.0;

#[derive(Clone, Debug)]
pub struct AccordionPanel {
    pub label: String,
    pub content_width: Px,
    pub content_height: Px,
}

impl AccordionPanel {
    pub fn new(label: impl Into<String>, content_width: Px, content_height: Px) -> Self {
        Self {
            label: label.into(),
            content_width,
            content_height,
        }
    }
}

#[derive(Clone, Debug)]
pub struct AccordionBase {
    pub panels: Vec<AccordionPanel>,
    pub selected_index: usize,
    pub header_height: Px,
    pub clicks: usize,
    pub horizontal: bool,
    pub history_management_enabled: bool,
    pub resize_to_content: bool,
    pub auto_layout: bool,
    pub clip_content: bool,
    pub header_renderer: Option<String>,
    pub focused: bool,
    pub last_style_change: Option<String>,
}

impl AccordionBase {
    pub fn new(horizontal: bool) -> Self {
        Self {
            panels: Vec::new(),
            selected_index: 0,
            header_height: DEFAULT_HEADER_HEIGHT,
            clicks: 0,
            horizontal,
            history_management_enabled: false,
            resize_to_content: false,
            auto_layout: true,
            clip_content: true,
            header_renderer: None,
            focused: false,
            last_style_change: None,
        }
    }

    pub fn set_selected_index(&mut self, index: usize) -> bool {
        self.select(index)
    }

    /// 保存状态（Legacy `saveState`）：序列化选中索引。
    pub fn save_state(&self) -> String {
        format!("selectedIndex={}", self.selected_index())
    }

    /// 恢复状态（Legacy `loadState`）。
    pub fn load_state(&mut self, state: &str) -> bool {
        state
            .strip_prefix("selectedIndex=")
            .and_then(|v| v.parse::<usize>().ok())
            .is_some_and(|i| self.select(i))
    }

    /// 第 `index` 个面板的 header 标签（Legacy `getHeaderAt`）。
    pub fn get_header_at(&self, index: usize) -> Option<String> {
        self.panels.get(index).map(|p| p.label.clone())
    }

    /// 重排面板（Legacy `setChildIndex`）：移动面板并修正选中索引。
    pub fn set_child_index(&mut self, from: usize, to: usize) -> bool {
        if from >= self.panels.len() || to >= self.panels.len() || from == to {
            return false;
        }
        let panel = self.panels.remove(from);
        self.panels.insert(to, panel);
        if self.selected_index == from {
            self.selected_index = to;
        } else if from < self.selected_index && to >= self.selected_index {
            self.selected_index -= 1;
        } else if to < self.selected_index && from >= self.selected_index {
            self.selected_index += 1;
        }
        true
    }

    /// 从描述符创建面板（Legacy `createComponentsFromDescriptors`）。
    pub fn create_components_from_descriptors(&mut self, descriptors: Vec<(String, Px, Px)>) {
        for (label, w, h) in descriptors {
            self.add_panel(label, w, h);
        }
    }

    pub fn draw_focus(&mut self, is_focused: bool) -> bool {
        self.focused = is_focused;
        is_focused
    }

    pub fn style_changed(&mut self, style_prop: &str) {
        self.last_style_change = Some(style_prop.to_string());
    }
    pub fn add_panel(&mut self, label: impl Into<String>, w: Px, h: Px) {
        self.panels.push(AccordionPanel::new(label, w, h));
    }
    pub fn num_panels(&self) -> usize {
        self.panels.len()
    }
    pub fn selected_index(&self) -> usize {
        self.selected_index.min(self.panels.len().saturating_sub(1))
    }
    pub fn selected_child(&self) -> Option<&AccordionPanel> {
        self.panels.get(self.selected_index())
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected_child().map(|p| p.label.as_str())
    }
    /// 选择指定面板索引，越界返回 false。
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.panels.len() {
            self.selected_index = index;
            true
        } else {
            false
        }
    }
    pub fn select_next(&mut self) {
        if !self.panels.is_empty() {
            self.selected_index = (self.selected_index + 1) % self.panels.len();
        }
    }
    pub fn header_width_for(&self, i: usize) -> Px {
        let label = self.panels.get(i).map(|p| p.label.as_str()).unwrap_or("");
        SimpleFontMetrics.measure(label, 12.0).w + HEADER_PADDING * 2.0
    }
    pub fn measure_accordion(&self) -> Size {
        let n = self.panels.len();
        let sel = self.selected_child();
        let label_w = (0..n).map(|i| self.header_width_for(i)).fold(0.0f32, f32::max).max(60.0);
        if self.horizontal {
            let headers = n as Px * self.header_height;
            let content_w = sel.map(|p| p.content_width).unwrap_or(0.0).max(40.0);
            let content_h = self
                .panels
                .iter()
                .map(|p| p.content_height)
                .fold(self.header_height, f32::max);
            Size::new(headers + content_w, content_h)
        } else {
            let headers = n as Px * self.header_height;
            let content_h = sel.map(|p| p.content_height).unwrap_or(0.0);
            let content_w = self
                .panels
                .iter()
                .map(|p| p.content_width)
                .fold(label_w, f32::max);
            Size::new(content_w, headers + content_h)
        }
    }
    /// 创建各面板 header + content 子节点（顺序：header0, content0, header1, content1, ...）。
    pub fn setup_accordion(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let existing = ctx.tree.node(id).children.len();
        let want = self.panels.len() * 2;
        if existing >= want {
            return;
        }
        for i in (existing / 2)..self.panels.len() {
            let header = ctx.tree.add_node("flexlib.controls.CanvasButtonAccordionHeader");
            {
                let hn = ctx.tree.node_mut(header);
                hn.text = self.panels[i].label.clone();
                hn.button_mode = true;
                hn.mouse_children = false;
                hn.explicit = Size::new(self.header_width_for(i), self.header_height);
                hn.actual = Size::new(self.header_width_for(i), self.header_height);
            }
            ctx.tree.add_child(id, header);
            {
                let hn = ctx.tree.node_mut(header);
                hn.dirty = crate::core::DirtyFlags::NONE;
            }

            let content = ctx.tree.add_node("mx.containers.Canvas");
            {
                let cn = ctx.tree.node_mut(content);
                cn.explicit = Size::new(
                    self.panels[i].content_width,
                    self.panels[i].content_height,
                );
                cn.measured = cn.explicit;
                cn.actual = cn.explicit;
                cn.visible = i == self.selected_index();
                cn.dirty = crate::core::DirtyFlags::NONE;
            }
            ctx.tree.add_child(id, content);
        }
    }
    pub fn layout_accordion(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let kids = ctx.tree.node(id).children.clone();
        let sel = self.selected_index();
        if !self.horizontal {
            let mut y = 0.0f32;
            for i in 0..self.panels.len() {
                let header = kids.get(i * 2).copied();
                let content = kids.get(i * 2 + 1).copied();
                if let Some(h_id) = header {
                    let hn = ctx.tree.node_mut(h_id);
                    hn.pos = (0.0, y);
                    hn.actual = Size::new(w, self.header_height);
                    hn.selected = i == sel;
                }
                y += self.header_height;
                let ch = self.panels[i].content_height;
                let visible = i == sel;
                if let Some(c_id) = content {
                    let cn = ctx.tree.node_mut(c_id);
                    cn.visible = visible;
                    if visible {
                        cn.pos = (0.0, y);
                        cn.actual = Size::new(w, ch);
                    }
                }
                if visible {
                    y += ch;
                }
            }
            let _ = h;
        } else {
            let mut x = 0.0f32;
            for i in 0..self.panels.len() {
                let header = kids.get(i * 2).copied();
                let content = kids.get(i * 2 + 1).copied();
                if let Some(h_id) = header {
                    let hn = ctx.tree.node_mut(h_id);
                    hn.pos = (x, 0.0);
                    hn.actual = Size::new(self.header_height, h);
                    hn.selected = i == sel;
                }
                x += self.header_height;
                let cw = self.panels[i].content_width;
                let visible = i == sel;
                if let Some(c_id) = content {
                    let cn = ctx.tree.node_mut(c_id);
                    cn.visible = visible;
                    if visible {
                        cn.pos = (x, 0.0);
                        cn.actual = Size::new(cw, h);
                    }
                }
                if visible {
                    x += cw;
                }
            }
            let _ = w;
        }
    }
}

impl Default for AccordionBase {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Component for AccordionBase {
    fn class_name(&self) -> &'static str {
        "flexlib.baseClasses.AccordionBase"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        self.setup_accordion(id, ctx);
        // header 节点自带 button_mode，命中 header 后事件会落到 header 本身；
        // 这里同时允许命中 accordion 空白区切换。
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_accordion()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.layout_accordion(id, ctx, w, h);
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
