//! mx.controls.ButtonBar / mx.controls.LinkButton。
//!
//! `ButtonBar` 对齐 Flex SDK `mx.controls.ButtonBar`：
//! - `dataProvider`（标签数组）、`selectedIndex`/`selectedItem`。
//! - `toggleOnClick`（默认 true）：再次点击已选中按钮取消选中。
//! - 事件：`change`（选中变化）、`itemClick`。
//!
//! `LinkButton` 对齐 `mx.controls.LinkButton`：`label`、`href`、`target`、
//! `enabled`，文本带下划线绘制，点击派发 `click` 并记录 `linkActivated`。
//!
//! 说明：现有 `mx.controls.ToggleButtonBar`（`selection.rs`）已实现单选切换，
//! 本模块补齐标准 `ButtonBar`（支持取消选中）与 `LinkButton`。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};

/// ButtonBar 单按钮水平内边距。
pub const BAR_BUTTON_PADDING: Px = 10.0;
/// ButtonBar 默认高度。
pub const BAR_HEIGHT: Px = 24.0;

#[derive(Clone, Debug)]
pub struct ButtonBar {
    pub items: Vec<String>,
    pub selected_index: Option<usize>,
    /// 再次点击已选中项是否取消选中（Flex 默认 true）。
    pub toggle_on_click: bool,
    pub enabled: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
    pub item_clicks: usize,
}

impl Default for ButtonBar {
    fn default() -> Self {
        Self::new()
    }
}

impl ButtonBar {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected_index: None,
            toggle_on_click: true,
            enabled: true,
            font_size: 12.0,
            clicks: 0,
            changes: 0,
            item_clicks: 0,
        }
    }
    pub fn with_items<I, S>(mut self, items: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.items = items.into_iter().map(Into::into).collect();
        self
    }
    pub fn selected_item(&self) -> Option<&str> {
        self.selected_index
            .and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }

    /// 每个按钮的宽度。
    fn item_width(&self, item: &str) -> Px {
        SimpleFontMetrics.measure(item, self.font_size).w + BAR_BUTTON_PADDING * 2.0
    }

    /// 给定本地 x 命中的按钮索引。
    pub fn index_at(&self, local_x: Px) -> Option<usize> {
        let mut x = 0.0;
        for (i, item) in self.items.iter().enumerate() {
            let w = self.item_width(item);
            if local_x >= x && local_x < x + w {
                return Some(i);
            }
            x += w;
        }
        None
    }

    /// 选中索引（程序化）；返回是否发生变化。
    pub fn select(&mut self, index: Option<usize>) -> bool {
        let next = index.filter(|i| *i < self.items.len());
        if next != self.selected_index {
            self.selected_index = next;
            self.changes += 1;
            true
        } else {
            false
        }
    }
}

impl Component for ButtonBar {
    fn class_name(&self) -> &'static str {
        "mx.controls.ButtonBar"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        let mut x = 0.0f32;
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Button");
            let w = self.item_width(item);
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.pos = (x, 0.0);
            cn.explicit = Size::new(w, BAR_HEIGHT);
            cn.measured = Size::new(w, BAR_HEIGHT);
            cn.actual = Size::new(w, BAR_HEIGHT);
            cn.selected = self.selected_index == Some(i);
            cn.background_color = if self.selected_index == Some(i) {
                Some(crate::core::Color(0xFFDDDDDD))
            } else {
                None
            };
            ctx.tree.add_child(id, child);
            x += w;
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.selected_item().unwrap_or("").to_string();
        n.selected = self.selected_index.is_some();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let w: Px = self.items.iter().map(|it| self.item_width(it)).sum();
        Size::new(w, BAR_HEIGHT)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let mut x = 0.0f32;
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let iw = self
                .items
                .get(i)
                .map(|s| self.item_width(s))
                .unwrap_or(0.0);
            let sel = self.selected_index == Some(i);
            let n = ctx.tree.node_mut(c);
            n.pos = (x, 0.0);
            n.actual = Size::new(iw, BAR_HEIGHT);
            n.selected = sel;
            n.background_color = if sel {
                Some(crate::core::Color(0xFFDDDDDD))
            } else {
                None
            };
            x += iw;
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        if let Some(idx) = self.index_at(ev.local_x) {
            self.item_clicks += 1;
            if self.toggle_on_click && self.selected_index == Some(idx) {
                self.selected_index = None;
            } else {
                self.selected_index = Some(idx);
            }
            self.changes += 1;
            ctx.tree
                .node_mut(id)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[derive(Clone, Debug)]
pub struct LinkButton {
    pub label: String,
    pub href: String,
    pub target: String,
    pub enabled: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub link_activated: usize,
}

impl Default for LinkButton {
    fn default() -> Self {
        Self::new("")
    }
}

impl LinkButton {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            href: String::new(),
            target: "_self".to_string(),
            enabled: true,
            font_size: 12.0,
            clicks: 0,
            link_activated: 0,
        }
    }
    pub fn with_href(mut self, href: impl Into<String>) -> Self {
        self.href = href.into();
        self
    }
}

impl Component for LinkButton {
    fn class_name(&self) -> &'static str {
        "mx.controls.LinkButton"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.label.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new(m.w + 4.0, m.h + 2.0)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        let color = if self.enabled { 0xFF0000FF } else { 0xFF808080 };
        let underline = DrawOp::Line {
            x1: 1.0,
            y1: (m.h + 1.0).min(h - 1.0).max(1.0),
            x2: (m.w + 3.0).min(w),
            y2: (m.h + 1.0).min(h - 1.0).max(1.0),
            width: 1.0,
            color,
        };
        let text = DrawOp::Text {
            pivot_x: 0.0,
            pivot_y: 0.0,
            offset_x: 1.0,
            offset_y: 0.0,
            text: self.label.clone(),
            w: m.w + 2.0,
            h: m.h,
            size: self.font_size,
            color,
            angle_deg: 0.0,
        };
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(vec![text, underline]));
        n.text = self.label.clone();
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        if !self.href.is_empty() {
            self.link_activated += 1;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn button_bar_selects_and_toggles() {
        let mut root = UiRoot::new(300.0, 100.0);
        let id = root.mount(
            Some(Box::new(ButtonBar::new().with_items(["One", "Two", "Three"]))),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(240.0, BAR_HEIGHT);
        root.validate();
        // 点击第一项。
        root.pointer_up(10.0, 10.0);
        let bar = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<ButtonBar>())
            .unwrap();
        assert_eq!(bar.selected_index, Some(0));
        assert_eq!(bar.changes, 1);
        // 再次点击同一项取消选中（toggleOnClick）。
        root.pointer_up(10.0, 10.0);
        let bar = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<ButtonBar>())
            .unwrap();
        assert_eq!(bar.selected_index, None);
        assert_eq!(bar.changes, 2);
        assert_eq!(bar.item_clicks, 2);
    }

    #[test]
    fn link_button_measures_and_clicks() {
        let mut root = UiRoot::new(200.0, 60.0);
        let id = root.mount(
            Some(Box::new(LinkButton::new("Docs").with_href("http://example.com"))),
            None,
        );
        root.validate();
        let m = root.tree.node(id).measured;
        assert!(m.w > 20.0 && m.h > 8.0);
        root.pointer_up(5.0, 5.0);
        let lb = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<LinkButton>())
            .unwrap();
        assert_eq!(lb.clicks, 1);
        assert_eq!(lb.link_activated, 1);
    }
}
