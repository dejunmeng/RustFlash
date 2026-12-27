//! flexlib.containers.ConvertibleTreeList：最小可折叠列表。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const ITEM_HEIGHT: Px = 20.0;

pub struct ConvertibleTreeList {
    pub items: Vec<String>,
    pub selected: Option<usize>,
    pub expanded: bool,
    pub clicks: usize,
    pub item_height: Px,
    pub padding: Px,
    pub mode: &'static str,
    pub data_provider: Vec<String>,
    pub icon_field: String,
    pub label_field: String,
    pub list_field: String,
    pub allow_multiple_selection: bool,
    pub selected_items: Vec<usize>,
    pub show_root: bool,
}

impl ConvertibleTreeList {
    pub const TREE: &'static str = "tree";
    pub const FULL_LIST: &'static str = "list";
    pub const ICON_LIST: &'static str = "icon";
    pub const TEXT_LIST: &'static str = "text";

    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected: None,
            expanded: true,
            clicks: 0,
            item_height: ITEM_HEIGHT,
            padding: 4.0,
            mode: Self::TREE,
            data_provider: Vec::new(),
            icon_field: "icon".to_string(),
            label_field: "label".to_string(),
            list_field: "list".to_string(),
            allow_multiple_selection: false,
            selected_items: Vec::new(),
            show_root: true,
        }
    }
    pub fn set_mode(&mut self, mode: &'static str) {
        self.mode = mode;
    }
    pub fn set_data_provider(&mut self, items: Vec<String>) {
        self.data_provider = items.clone();
        self.items = items;
    }
    pub fn selected_item(&self) -> Option<&str> {
        self.selected_label()
    }
    pub fn set_selected_item(&mut self, index: Option<usize>) {
        self.selected = index.filter(|&i| i < self.items.len());
        self.selected_items = self.selected.map(|i| vec![i]).unwrap_or_default();
    }
    pub fn set_selected_items(&mut self, indices: &[usize]) {
        let valid: Vec<usize> = indices.iter().copied().filter(|&i| i < self.items.len()).collect();
        self.selected_items = if self.allow_multiple_selection { valid } else { valid.into_iter().take(1).collect() };
        self.selected = self.selected_items.first().copied();
    }
    /// 按当前模式渲染的条目 `(标签, 是否显示图标)`（Legacy `modeChanged`）：
    /// TREE / FULL_LIST 显示标签与图标，ICON_LIST 仅图标，TEXT_LIST 仅标签。
    pub fn rendered_items(&self) -> Vec<(Option<String>, bool)> {
        self.items
            .iter()
            .map(|item| {
                (
                    if self.mode == Self::ICON_LIST { None } else { Some(item.clone()) },
                    self.mode != Self::TEXT_LIST,
                )
            })
            .collect()
    }
    pub fn with_items(mut self, items: Vec<String>) -> Self {
        self.items = items;
        self
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.items.len() {
            self.selected = Some(index);
            true
        } else {
            false
        }
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected.and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }
    pub fn visible_items(&self) -> usize {
        if self.expanded {
            self.items.len()
        } else {
            self.items.len().min(1)
        }
    }
    pub fn measure_list(&self) -> Size {
        let mut max_w = 0.0f32;
        for it in &self.items {
            max_w = max_w.max(SimpleFontMetrics.measure(it, 12.0).w);
        }
        let w = (max_w + self.padding * 2.0 + 12.0).max(80.0);
        let h = self.padding * 2.0 + self.visible_items() as Px * self.item_height;
        Size::new(w, h)
    }
}

impl Default for ConvertibleTreeList {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ConvertibleTreeList {
    fn class_name(&self) -> &'static str {
        "flexlib.containers.ConvertibleTreeList"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        let w = self.measure_list().w;
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.ConvertibleTreeListItem");
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.pos = (self.padding, self.padding + i as Px * self.item_height);
            cn.explicit = Size::new(w - self.padding * 2.0, self.item_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_list()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let visible = self.expanded || i == 0;
            let n = ctx.tree.node_mut(c);
            n.visible = visible;
            n.pos = (self.padding, self.padding + i as Px * self.item_height);
            n.actual = Size::new((w - self.padding * 2.0).max(0.0), self.item_height);
            n.selected = self.selected == Some(i);
            // 绘制器按模式决定是否画披露箭头/图标与标签。
            n.style_overrides.insert("mode".into(), crate::core::StyleValue::Str(self.mode.to_string()));
            n.style_overrides.insert("showIcon".into(), crate::core::StyleValue::Bool(self.mode != Self::TEXT_LIST));
            n.style_overrides.insert("showLabel".into(), crate::core::StyleValue::Bool(self.mode != Self::ICON_LIST));
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.items.is_empty() {
                self.selected = Some(match self.selected {
                    Some(i) => (i + 1) % self.items.len(),
                    None => 0,
                });
            }
            self.expanded = !self.expanded;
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
