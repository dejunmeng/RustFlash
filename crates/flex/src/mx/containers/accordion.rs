//! mx.containers.Accordion 与 mx.containers.accordionClasses.AccordionHeader。
//!
//! 对齐 Flex SDK `Accordion.as`（继承 `ViewStack`/`Container` 的核心行为）：
//! - `selected_index` / `selected_child`：当前展开的面板索引。
//! - `header_height`（样式 `headerHeight`，默认 22）。
//! - `resize_to_content`（默认 false）。
//! - `history_management_enabled`（默认 false）。
//! - 面板：`children` 为内容面板；每个面板对应一个头部（`raw_children` 中的
//!   `mx.containers.accordionClasses.AccordionHeader` 节点）。
//! - 非选中面板不可见；选中面板占据头部下方剩余空间。
//! - 点击头部切换面板；`get_header_at(index)` 返回头部标签。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px, Size,
    StyleValue,
};
use crate::core::{SimpleFontMetrics, TextMeasurer};

/// Accordion 头部默认高度（Flex 样式 `headerHeight` 由字体决定，默认约 22）。
pub const DEFAULT_HEADER_HEIGHT: Px = 22.0;

/// `mx.containers.accordionClasses.AccordionHeader`：面板头部。
#[derive(Clone, Debug)]
pub struct AccordionHeader {
    pub label: String,
    pub selected: bool,
    pub enabled: bool,
    pub font_size: Px,
    pub clicks: usize,
}

impl Default for AccordionHeader {
    fn default() -> Self {
        Self::new("")
    }
}

impl AccordionHeader {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            selected: false,
            enabled: true,
            font_size: 12.0,
            clicks: 0,
        }
    }
}

impl Component for AccordionHeader {
    fn class_name(&self) -> &'static str {
        "mx.containers.accordionClasses.AccordionHeader"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.label.clone();
        n.selected = self.selected;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let m = SimpleFontMetrics.measure(&self.label, self.font_size);
        Size::new(m.w + 24.0, DEFAULT_HEADER_HEIGHT)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let fill = if self.selected { 0xFFE8F0FA } else { 0xFFF2F2F2 };
        let mut ops = vec![
            DrawOp::Rect {
                x: 0.0,
                y: 0.0,
                w,
                h,
                fill: Some(fill),
                border: Some((0xFFB0B0B0, 1.0)),
            },
            DrawOp::Text {
                pivot_x: 0.0,
                pivot_y: 0.0,
                offset_x: 8.0,
                offset_y: (h - SimpleFontMetrics.measure(&self.label, self.font_size).h) * 0.5,
                text: self.label.clone(),
                w: w - 16.0,
                h,
                size: self.font_size,
                color: 0xFF222222,
                angle_deg: 0.0,
            },
        ];
        // 展开/收起三角。
        let cx = w - 12.0;
        let cy = h * 0.5;
        if self.selected {
            ops.push(DrawOp::Polygon {
                points: vec![(cx - 4.0, cy + 2.0), (cx + 4.0, cy + 2.0), (cx, cy - 3.0)],
                color: 0xFF555555,
            });
        } else {
            ops.push(DrawOp::Polygon {
                points: vec![(cx - 2.0, cy - 4.0), (cx + 3.0, cy), (cx - 2.0, cy + 4.0)],
                color: 0xFF555555,
            });
        }
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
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

#[derive(Clone, Debug)]
pub struct Accordion {
    pub selected_index: usize,
    pub header_height: Px,
    pub resize_to_content: bool,
    pub history_management_enabled: bool,
    pub header_font_size: Px,
    /// 面板标签（与内容 children 一一对应）；为空时取子节点的 `text`。
    pub labels: Vec<String>,
    pub clicks: usize,
    pub changes: usize,
    pub last_header_height: Px,
}

impl Default for Accordion {
    fn default() -> Self {
        Self::new()
    }
}

impl Accordion {
    pub fn new() -> Self {
        Self {
            selected_index: 0,
            header_height: DEFAULT_HEADER_HEIGHT,
            resize_to_content: false,
            history_management_enabled: false,
            header_font_size: 12.0,
            labels: Vec::new(),
            clicks: 0,
            changes: 0,
            last_header_height: DEFAULT_HEADER_HEIGHT,
        }
    }
    pub fn with_labels<I, S>(mut self, labels: I) -> Self
    where
        I: IntoIterator<Item = S>,
        S: Into<String>,
    {
        self.labels = labels.into_iter().map(Into::into).collect();
        self
    }
    pub fn with_selected_index(mut self, index: usize) -> Self {
        self.selected_index = index;
        self
    }
    pub fn num_panels(&self) -> usize {
        self.labels.len()
    }
    /// 选中面板索引；返回是否变化。
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.labels.len().max(1) && index != self.selected_index {
            self.selected_index = index;
            self.changes += 1;
            true
        } else {
            false
        }
    }
    pub fn get_header_at(&self, index: usize) -> Option<&str> {
        self.labels.get(index).map(|s| s.as_str())
    }
    /// 选中面板的标签。
    pub fn selected_label(&self) -> Option<&str> {
        self.labels.get(self.selected_index).map(|s| s.as_str())
    }
    /// 头部矩形（本地坐标）。
    pub fn header_rect(&self, index: usize, w: Px) -> (Px, Px, Px, Px) {
        (0.0, index as Px * self.header_height, w, self.header_height)
    }
}

impl Component for Accordion {
    fn class_name(&self) -> &'static str {
        "mx.containers.Accordion"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        // 头部作为 raw_children 叠加层（不干扰内容 children 索引）。
        let count = self.labels.len();
        for i in 0..count {
            let label = self.labels[i].clone();
            let header = ctx.tree.add_node("mx.containers.accordionClasses.AccordionHeader");
            let hn = ctx.tree.node_mut(header);
            hn.text = label;
            hn.visible = true;
            hn.button_mode = true;
            ctx.tree.add_raw_child(id, header);
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let labels = if self.labels.is_empty() {
            ctx.tree
                .node(id)
                .children
                .iter()
                .map(|c| ctx.tree.node(*c).text.clone())
                .collect::<Vec<_>>()
        } else {
            self.labels.clone()
        };
        let sel = self.selected_index.min(labels.len().saturating_sub(1));
        // 同步头部节点。
        let headers = ctx.tree.node(id).raw_children.clone();
        for (i, h) in headers.iter().enumerate() {
            let n = ctx.tree.node_mut(*h);
            n.text = labels.get(i).cloned().unwrap_or_default();
            n.selected = i == sel;
            n.button_mode = true;
        }
        // 内容子节点：仅选中可见。
        let children = ctx.tree.node(id).children.clone();
        for (i, c) in children.iter().enumerate() {
            let n = ctx.tree.node_mut(*c);
            n.visible = i == sel;
            n.selected = i == sel;
        }
        let n = ctx.tree.node_mut(id);
        n.text = labels.get(sel).cloned().unwrap_or_default();
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let children = ctx.tree.node(id).children.clone();
        let headers = self.labels.len().max(children.len());
        let mut w = 0.0f32;
        let mut h = headers as Px * self.header_height;
        for (i, c) in children.iter().enumerate() {
            let n = ctx.tree.node(*c);
            let s = n.explicit_or_measured();
            w = w.max(s.w);
            if i == self.selected_index {
                h += s.h;
            }
        }
        Size::new(w.max(80.0), h.max(self.header_height))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let children = ctx.tree.node(id).children.clone();
        let headers = ctx.tree.node(id).raw_children.clone();
        let n = self.labels.len().max(children.len());
        let sel = self.selected_index.min(n.saturating_sub(1));
        let header_total = n as Px * self.header_height;
        // 头部节点布局。
        for (i, hip) in headers.iter().enumerate() {
            let n = ctx.tree.node_mut(*hip);
            n.pos = (0.0, i as Px * self.header_height);
            n.actual = Size::new(w, self.header_height);
            n.visible = true;
            n.selected = i == sel;
        }
        // 内容面板：选中面板填满剩余区域。
        for (i, c) in children.iter().enumerate() {
            let n = ctx.tree.node_mut(*c);
            if i == sel {
                n.visible = true;
                n.pos = (0.0, header_total);
                n.actual = Size::new(w, (h - header_total).max(0.0));
            } else {
                n.visible = false;
                n.actual = Size::new(0.0, 0.0);
            }
        }
        // 绘制头部条（背景 + 标签 + 展开/收起三角）。
        let mut ops: Vec<DrawOp> = Vec::new();
        for i in 0..n {
            let y = i as Px * self.header_height;
            let selected = i == sel;
            let fill = if selected { 0xFFE8F0FA } else { 0xFFF2F2F2 };
            ops.push(DrawOp::Rect {
                x: 0.0,
                y,
                w,
                h: self.header_height,
                fill: Some(fill),
                border: Some((0xFFB0B0B0, 1.0)),
            });
            let label = self
                .labels
                .get(i)
                .cloned()
                .or_else(|| ctx.tree.node(id).text.clone().into())
                .unwrap_or_default();
            let m = SimpleFontMetrics.measure(&label, self.header_font_size);
            ops.push(DrawOp::Text {
                pivot_x: 0.0,
                pivot_y: 0.0,
                offset_x: 8.0,
                offset_y: y + (self.header_height - m.h) * 0.5,
                text: label,
                w: (w - 30.0).max(0.0),
                h: m.h,
                size: self.header_font_size,
                color: 0xFF222222,
                angle_deg: 0.0,
            });
            let cx = w - 12.0;
            let cy = y + self.header_height * 0.5;
            if selected {
                ops.push(DrawOp::Polygon {
                    points: vec![(cx - 4.0, cy + 2.0), (cx + 4.0, cy + 2.0), (cx, cy - 3.0)],
                    color: 0xFF555555,
                });
            } else {
                ops.push(DrawOp::Polygon {
                    points: vec![(cx - 2.0, cy - 4.0), (cx + 3.0, cy), (cx - 2.0, cy + 4.0)],
                    color: 0xFF555555,
                });
            }
        }
        self.last_header_height = self.header_height;
        let _ = StyleValue::Bool(true);
        ctx.tree.node_mut(id).custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let hh = self.header_height.max(1.0);
        if ev.local_y < 0.0 {
            return;
        }
        let idx = (ev.local_y / hh).floor() as usize;
        let panel_count = ctx.tree.node(id).children.len().max(self.labels.len());
        if idx < panel_count {
            let sel = self.selected_index.min(panel_count.saturating_sub(1));
            if sel != idx {
                self.selected_index = idx;
                self.changes += 1;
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
    fn accordion_switches_panels_on_header_click() {
        let mut root = UiRoot::new(300.0, 220.0);
        let acc = root.mount(
            Some(Box::new(Accordion::new().with_labels(["One", "Two", "Three"]))),
            None,
        );
        root.tree.node_mut(acc).explicit = Size::new(200.0, 180.0);
        let p0 = root.mount(Some(Box::new(crate::mx::containers::Canvas::new())), Some(acc));
        let p1 = root.mount(Some(Box::new(crate::mx::containers::Canvas::new())), Some(acc));
        let p2 = root.mount(Some(Box::new(crate::mx::containers::Canvas::new())), Some(acc));
        root.tree.node_mut(p0).explicit = Size::new(50.0, 40.0);
        root.tree.node_mut(p1).explicit = Size::new(50.0, 40.0);
        root.tree.node_mut(p2).explicit = Size::new(50.0, 40.0);
        root.validate();
        assert!(root.tree.node(p0).visible);
        assert!(!root.tree.node(p1).visible);
        // 点击第二个头部（y = 22+5）。
        root.dispatch(Event::with_pointer(EventKind::Click, acc, 10.0, 27.0));
        root.flush_events();
        root.validate();
        let a = root
            .component(acc)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<Accordion>())
            .unwrap();
        assert_eq!(a.selected_index, 1);
        assert!(!root.tree.node(p0).visible);
        assert!(root.tree.node(p1).visible);
        assert_eq!(root.tree.node(p1).pos, (0.0, 3.0 * 22.0));
    }

    #[test]
    fn accordion_header_measures_and_clicks() {
        let mut root = UiRoot::new(200.0, 100.0);
        let id = root.mount(Some(Box::new(AccordionHeader::new("Section"))), None);
        root.tree.node_mut(id).explicit = Size::new(180.0, 22.0);
        root.validate();
        assert!(root.tree.node(id).measured.w > 20.0);
        root.pointer_up(10.0, 10.0);
        let h = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|x| x.downcast_ref::<AccordionHeader>())
            .unwrap();
        assert_eq!(h.clicks, 1);
    }
}
