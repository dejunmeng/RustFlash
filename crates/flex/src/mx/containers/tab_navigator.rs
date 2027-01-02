//! mx.containers.TabNavigator：带标签栏的视图切换容器（继承 ViewStack 核心语义）。
//!
//! 对齐 Flex SDK `TabNavigator.as`：
//! - `selected_index` / `selected_child`：当前显示的面板索引（越界选择被夹紧）。
//! - 每个子容器一个标签页；标签文字取 `tabs[index]`，否则取子节点 `text`
//!   （如 Panel 的 title），否则 `"Tab {n}"`。
//! - 标签栏高度 `tab_height`（默认 22）；面板区位于标签栏下方并撑满。
//! - 非选中面板不可见；点击标签切换面板并派发 `change`。
//! - `get_tab_at(index)` 返回标签文字（对应 Flex 返回 Tab 按钮的标签）。
//! - `history_management_enabled`（默认 false）。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};
use crate::core::{SimpleFontMetrics, TextMeasurer};

/// 标签栏默认高度（Flex TabNavigator 标签高度）。
pub const TAB_HEIGHT: Px = 22.0;

#[derive(Clone, Debug)]
pub struct TabNavigator {
    pub selected_index: usize,
    pub tabs: Vec<String>,
    pub tab_height: Px,
    pub history_management_enabled: bool,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
}

impl Default for TabNavigator {
    fn default() -> Self {
        Self::new()
    }
}

impl TabNavigator {
    pub fn new() -> Self {
        Self {
            selected_index: 0,
            tabs: Vec::new(),
            tab_height: TAB_HEIGHT,
            history_management_enabled: false,
            font_size: 12.0,
            clicks: 0,
            changes: 0,
        }
    }
    pub fn with_tabs<I, S>(mut self, tabs: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.tabs = tabs.into_iter().map(Into::into).collect();
        self
    }
    pub fn with_selected_index(mut self, index: usize) -> Self {
        self.selected_index = index;
        self
    }

    /// 标签宽度（文本 + 左右内边距）。
    fn tab_width(&self, label: &str) -> Px {
        SimpleFontMetrics.measure(label, self.font_size).w + 20.0
    }

    /// 给定本地坐标命中的标签索引。
    pub fn tab_index_at(&self, labels: &[String], local_x: Px) -> Option<usize> {
        if local_x < 0.0 {
            return None;
        }
        let mut x = 0.0;
        for (i, l) in labels.iter().enumerate() {
            let w = self.tab_width(l);
            if local_x >= x && local_x < x + w {
                return Some(i);
            }
            x += w;
        }
        None
    }

    /// 选中索引；返回是否变化。
    pub fn select(&mut self, index: usize) -> bool {
        if index != self.selected_index {
            self.selected_index = index;
            self.changes += 1;
            true
        } else {
            false
        }
    }
    pub fn get_tab_at<'a>(&self, labels: &'a [String], index: usize) -> Option<&'a str> {
        labels.get(index).map(|s| s.as_str())
    }
    fn labels_from(&self, tree: &crate::core::Tree, id: NodeId) -> Vec<String> {
        let children = &tree.node(id).children;
        let n = children.len().max(self.tabs.len());
        (0..n)
            .map(|i| {
                if let Some(t) = self.tabs.get(i) {
                    if !t.is_empty() {
                        return t.clone();
                    }
                }
                let child_text = children
                    .get(i)
                    .map(|c| tree.node(*c).text.clone())
                    .unwrap_or_default();
                if child_text.is_empty() {
                    format!("Tab {}", i + 1)
                } else {
                    child_text
                }
            })
            .collect()
    }
}

impl Component for TabNavigator {
    fn class_name(&self) -> &'static str {
        "mx.containers.TabNavigator"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let labels = self.labels_from(ctx.tree, id);
        let count = labels.len();
        let sel = if count == 0 {
            0
        } else {
            self.selected_index.min(count - 1)
        };
        self.selected_index = sel;
        let children = ctx.tree.node(id).children.clone();
        for (i, c) in children.iter().enumerate() {
            let n = ctx.tree.node_mut(*c);
            n.visible = i == sel;
            n.selected = i == sel;
        }
        let n = ctx.tree.node_mut(id);
        n.text = labels.get(sel).cloned().unwrap_or_default();
        n.style_overrides
            .insert("tab_count".to_string(), crate::core::StyleValue::Number(sel as f32));
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let labels = self.labels_from(ctx.tree, id);
        let mut w = labels
            .iter()
            .map(|l| self.tab_width(l))
            .fold(0.0f32, f32::max);
        let mut h = self.tab_height;
        let mut body_h = 0.0f32;
        for c in children {
            let n = ctx.tree.node(c);
            let s = n.explicit_or_measured();
            w = w.max(s.w);
            body_h = body_h.max(s.h);
        }
        h += body_h;
        Size::new(w.max(80.0), h.max(self.tab_height))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let labels = self.labels_from(ctx.tree, id);
        let count = labels.len();
        let sel = if count == 0 {
            0
        } else {
            self.selected_index.min(count - 1)
        };
        self.selected_index = sel;
        // 布局面板。
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            if i == sel {
                n.visible = true;
                n.pos = (0.0, self.tab_height);
                n.actual = Size::new(w, (h - self.tab_height).max(0.0));
            } else {
                n.visible = false;
            }
        }
        // 绘制标签栏。
        let mut ops: Vec<DrawOp> = Vec::new();
        ops.push(DrawOp::Rect {
            x: 0.0,
            y: 0.0,
            w,
            h: self.tab_height,
            fill: Some(0xFFEFEFEF),
            border: Some((0xFFB0B0B0, 1.0)),
        });
        let mut x = 0.0f32;
        for (i, label) in labels.iter().enumerate() {
            let tw = self.tab_width(label);
            let active = i == sel;
            ops.push(DrawOp::Rect {
                x,
                y: 0.0,
                w: tw,
                h: self.tab_height,
                fill: Some(if active { 0xFFCFE0F5 } else { 0xFFF7F7F7 }),
                border: Some((0xFFB0B0B0, 1.0)),
            });
            let m = SimpleFontMetrics.measure(label, self.font_size);
            ops.push(DrawOp::Text {
                pivot_x: 0.0,
                pivot_y: 0.0,
                offset_x: x + (tw - m.w) * 0.5,
                offset_y: (self.tab_height - m.h) * 0.5,
                text: label.clone(),
                w: m.w + 2.0,
                h: m.h,
                size: self.font_size,
                color: if active { 0xFF1A1A1A } else { 0xFF555555 },
                angle_deg: 0.0,
            });
            x += tw;
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        if ev.local_y >= self.tab_height || ev.local_y < 0.0 {
            return;
        }
        let labels = {
            let children = &ctx.tree.node(id).children;
            let n = children.len().max(self.tabs.len());
            (0..n)
                .map(|i| {
                    if let Some(t) = self.tabs.get(i) {
                        if !t.is_empty() {
                            return t.clone();
                        }
                    }
                    let child_text = children
                        .get(i)
                        .map(|c| ctx.tree.node(*c).text.clone())
                        .unwrap_or_default();
                    if child_text.is_empty() {
                        format!("Tab {}", i + 1)
                    } else {
                        child_text
                    }
                })
                .collect::<Vec<_>>()
        };
        if let Some(idx) = self.tab_index_at(&labels, ev.local_x) {
            if self.select(idx) {
                ctx.tree
                    .node_mut(id)
                    .dirty
                    .insert(crate::core::DirtyFlags::ALL);
            }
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
    fn tab_navigator_switches_panes_on_tab_click() {
        let mut root = UiRoot::new(300.0, 220.0);
        let nav = root.mount(
            Some(Box::new(TabNavigator::new().with_tabs(["One", "Two"]))),
            None,
        );
        root.tree.node_mut(nav).explicit = Size::new(220.0, 160.0);
        let p0 = root.mount(Some(Box::new(crate::mx::containers::Canvas::new())), Some(nav));
        let p1 = root.mount(Some(Box::new(crate::mx::containers::Canvas::new())), Some(nav));
        root.tree.node_mut(p0).explicit = Size::new(100.0, 60.0);
        root.tree.node_mut(p1).explicit = Size::new(100.0, 60.0);
        root.validate();
        assert!(root.tree.node(p0).visible);
        assert!(!root.tree.node(p1).visible);
        // 第一个标签宽 = 文字宽 + 20；点击第二个标签。
        let w0 = SimpleFontMetrics.measure("One", 12.0).w + 20.0;
        root.dispatch(Event::with_pointer(EventKind::Click, nav, w0 + 5.0, 10.0));
        root.flush_events();
        root.validate();
        let tn = root
            .component(nav)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<TabNavigator>())
            .unwrap();
        assert_eq!(tn.selected_index, 1);
        assert!(!root.tree.node(p0).visible);
        assert!(root.tree.node(p1).visible);
        assert_eq!(root.tree.node(p1).pos, (0.0, TAB_HEIGHT));
    }

    #[test]
    fn tab_navigator_uses_child_text_as_tab_label() {
        let mut root = UiRoot::new(300.0, 220.0);
        let nav = root.mount(Some(Box::new(TabNavigator::new())), None);
        let p0 = root.mount(Some(Box::new(crate::mx::containers::Panel::default())), Some(nav));
        root.tree.node_mut(p0).text = "Home".to_string();
        root.tree.node_mut(p0).explicit = Size::new(100.0, 60.0);
        root.validate();
        let tn = root
            .component(nav)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<TabNavigator>())
            .unwrap();
        assert_eq!(tn.get_tab_at(&["Home".to_string()], 0), Some("Home"));
        assert_eq!(root.tree.node(nav).text, "Home");
    }
}
