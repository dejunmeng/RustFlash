//! mx.controls.Tree：树形控件（分层数据、展开/折叠、选择）。
//!
//! 对齐 Flex SDK `mx.controls.Tree` / `ListBase` 的核心语义：
//! - `items`（树形数据）、`show_root`（是否显示根）、`open_items`（展开状态）。
//! - `expandItem(item, open, animate)` / `expandChildrenOf(item, open)` /
//!   `isItemOpen(item)` / `isItemVisible(item)` / `getItemIndex(item)` /
//!   `getParentItem(item)`。
//! - `selected_index`（展平可见行序号）/`selected_item`。
//! - 行高 `row_height`（默认 16，Flex `ListBase` 由样式决定）；缩进 `indent`（默认 17）。
//! - 点击展开三角（行首 `indent` 区域）切换展开；点击行选中并派发 `change`/`itemClick`。
//! - 键盘/程序化：`select(index)`、`selected_label()`。
//!
//! 行节点：每个可见行创建一个 `mx.controls.Label` 子节点（供布局/命中/测试检查），
//! 展开三角与图标由节点 `custom_draw` 绘制。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};

/// Flex `Tree` 默认行高。
pub const ROW_HEIGHT: Px = 16.0;
/// Flex `Tree` 默认缩进（`indentation` 样式 = 17）。
pub const INDENT: Px = 17.0;

/// 树节点数据。
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TreeItem {
    pub label: String,
    pub children: Vec<TreeItem>,
    pub expanded: bool,
    pub enabled: bool,
    pub data: Option<String>,
}

impl TreeItem {
    pub fn new(label: impl Into<String>) -> Self {
        Self {
            label: label.into(),
            children: Vec::new(),
            expanded: false,
            enabled: true,
            data: None,
        }
    }
    pub fn with_children(mut self, children: Vec<TreeItem>) -> Self {
        self.children = children;
        self
    }
    pub fn expanded(mut self) -> Self {
        self.expanded = true;
        self
    }
    pub fn disabled(mut self) -> Self {
        self.enabled = false;
        self
    }
    pub fn is_branch(&self) -> bool {
        !self.children.is_empty()
    }
}

/// 展平后的可见行。
#[derive(Clone, Debug, PartialEq)]
pub struct TreeRow {
    pub label: String,
    /// 层级（根为 0；`show_root=false` 时根的孩子们为 0）。
    pub level: usize,
    pub branch: bool,
    pub open: bool,
    pub enabled: bool,
    /// 在该行节点上的路径（用于展开/折叠/选中定位）。
    pub path: Vec<usize>,
}

#[derive(Clone, Debug)]
pub struct Tree {
    pub items: Vec<TreeItem>,
    pub show_root: bool,
    pub row_height: Px,
    pub indent: Px,
    pub selected_index: Option<usize>,
    pub font_size: Px,
    pub enabled: bool,
    pub clicks: usize,
    pub changes: usize,
    pub item_clicks: usize,
    pub expand_events: usize,
    pub collapse_events: usize,
    pub scroll_position: Px,
}

impl Default for Tree {
    fn default() -> Self {
        Self::new()
    }
}

impl Tree {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            show_root: true,
            row_height: ROW_HEIGHT,
            indent: INDENT,
            selected_index: None,
            font_size: 12.0,
            enabled: true,
            clicks: 0,
            changes: 0,
            item_clicks: 0,
            expand_events: 0,
            collapse_events: 0,
            scroll_position: 0.0,
        }
    }
    pub fn with_items(mut self, items: Vec<TreeItem>) -> Self {
        self.items = items;
        self
    }
    pub fn with_show_root(mut self, show: bool) -> Self {
        self.show_root = show;
        self
    }
    pub fn with_row_height(mut self, h: Px) -> Self {
        self.row_height = h.max(1.0);
        self
    }

    /// 展平可见行（`showRoot=false` 时跳过根层，其子节点作为顶层显示）。
    pub fn visible_rows(&self) -> Vec<TreeRow> {
        let mut out = Vec::new();
        for (i, item) in self.items.iter().enumerate() {
            if self.show_root {
                self.collect_rows(item, 0, vec![i], &mut out, true);
            } else {
                // 隐藏根节点（Flex 中根被视为恒展开，直接展示其子节点）。
                for (ci, child) in item.children.iter().enumerate() {
                    self.collect_rows(child, 0, vec![i, ci], &mut out, true);
                }
            }
        }
        out
    }

    fn collect_rows(
        &self,
        item: &TreeItem,
        level: usize,
        path: Vec<usize>,
        out: &mut Vec<TreeRow>,
        visible: bool,
    ) {
        if visible {
            out.push(TreeRow {
                label: item.label.clone(),
                level,
                branch: item.is_branch(),
                open: item.expanded,
                enabled: item.enabled,
                path: path.clone(),
            });
        }
        let child_level = if visible { level + 1 } else { level };
        if item.expanded {
            for (ci, child) in item.children.iter().enumerate() {
                let mut child_path = path.clone();
                child_path.push(ci);
                self.collect_rows(child, child_level, child_path, out, true);
            }
        }
    }

    /// 按路径定位可变节点。
    fn item_mut(&mut self, path: &[usize]) -> Option<&mut TreeItem> {
        let (&first, rest) = path.split_first()?;
        let mut cur = self.items.get_mut(first)?;
        for &idx in rest {
            cur = cur.children.get_mut(idx)?;
        }
        Some(cur)
    }

    /// 按路径定位只读节点。
    pub fn item_at_path(&self, path: &[usize]) -> Option<&TreeItem> {
        let (&first, rest) = path.split_first()?;
        let mut cur = self.items.get(first)?;
        for &idx in rest {
            cur = cur.children.get(idx)?;
        }
        Some(cur)
    }

    /// 某路径是否已展开。
    pub fn is_item_open(&self, path: &[usize]) -> bool {
        self.item_at_path(path).is_some_and(|it| it.expanded)
    }

    /// 某路径是否可见（可被展平到行列表）。
    pub fn is_item_visible(&self, path: &[usize]) -> bool {
        self.visible_rows().iter().any(|r| r.path == path)
    }

    /// 节点在展平可见行中的索引。
    pub fn get_item_index(&self, path: &[usize]) -> Option<usize> {
        self.visible_rows().iter().position(|r| r.path == path)
    }

    /// 父节点路径（`None` 表示顶层）。
    pub fn get_parent_item<'a>(&self, path: &'a [usize]) -> Option<&'a [usize]> {
        if path.len() <= 1 {
            None
        } else {
            Some(&path[..path.len() - 1])
        }
    }

    /// 展开/折叠指定路径（对应 `expandItem(item, open, animate)`）。
    pub fn expand_item(&mut self, path: &[usize], open: bool) -> bool {
        let Some(item) = self.item_mut(path) else {
            return false;
        };
        if !item.is_branch() {
            return false;
        }
        if item.expanded == open {
            return false;
        }
        item.expanded = open;
        if open {
            self.expand_events += 1;
        } else {
            self.collapse_events += 1;
        }
        true
    }

    /// 递归展开/折叠指定路径的所有后代（对应 `expandChildrenOf(item, open)`）。
    pub fn expand_children_of(&mut self, path: &[usize], open: bool) -> usize {
        fn walk(item: &mut TreeItem, open: bool, count: &mut usize) {
            if !item.children.is_empty() {
                if item.expanded != open {
                    item.expanded = open;
                    *count += 1;
                }
                for child in &mut item.children {
                    walk(child, open, count);
                }
            }
        }
        let Some(item) = self.item_mut(path) else {
            return 0;
        };
        let mut count = 0;
        walk(item, open, &mut count);
        count
    }

    /// 选中展平行索引（程序化）；返回是否变化。
    pub fn select(&mut self, index: Option<usize>) -> bool {
        let rows = self.visible_rows();
        let next = index.filter(|i| *i < rows.len());
        if next != self.selected_index {
            self.selected_index = next;
            self.changes += 1;
            true
        } else {
            false
        }
    }

    pub fn selected_row(&self) -> Option<TreeRow> {
        let rows = self.visible_rows();
        self.selected_index.and_then(|i| rows.get(i).cloned())
    }

    pub fn selected_label(&self) -> Option<String> {
        self.selected_row().map(|r| r.label)
    }

    pub fn row_at(&self, local_y: Px) -> Option<usize> {
        let rows = self.visible_rows();
        let y = local_y + self.scroll_position;
        if y < 0.0 || self.row_height <= 0.0 {
            return None;
        }
        let idx = (y / self.row_height).floor() as usize;
        (idx < rows.len()).then_some(idx)
    }
}

impl Component for Tree {
    fn class_name(&self) -> &'static str {
        "mx.controls.Tree"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        let rows = self.visible_rows();
        for (i, row) in rows.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Label");
            let cn = ctx.tree.node_mut(child);
            cn.text = row.label.clone();
            cn.explicit = Size::new(80.0, self.row_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.pos = (row.level as Px * self.indent + 16.0, i as Px * self.row_height);
            ctx.tree.add_child(id, child);
        }
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.selected_label().unwrap_or_default();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let rows = self.visible_rows();
        let w = rows
            .iter()
            .map(|r| {
                SimpleFontMetrics.measure(&r.label, self.font_size).w
                    + r.level as Px * self.indent
                    + 20.0
            })
            .fold(80.0f32, f32::max);
        Size::new(w, (rows.len().max(1) as Px) * self.row_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let rows = self.visible_rows();
        let children = ctx.tree.node(id).children.clone();
        // 行数与可见行不一致时重建子节点（展开/折叠后）。
        if children.len() != rows.len() {
            for c in &children {
                ctx.tree.remove_child(id, *c);
            }
            for (i, row) in rows.iter().enumerate() {
                let child = ctx.tree.add_node("mx.controls.Label");
                let cn = ctx.tree.node_mut(child);
                cn.text = row.label.clone();
                cn.explicit = Size::new(80.0, self.row_height);
                cn.measured = cn.explicit;
                cn.actual = cn.explicit;
                cn.pos = (
                    row.level as Px * self.indent + 16.0,
                    i as Px * self.row_height - self.scroll_position,
                );
                ctx.tree.add_child(id, child);
            }
        } else {
            for (i, (c, row)) in children.iter().zip(rows.iter()).enumerate() {
                let cn = ctx.tree.node_mut(*c);
                cn.text = row.label.clone();
                cn.pos = (
                    row.level as Px * self.indent + 16.0,
                    i as Px * self.row_height - self.scroll_position,
                );
                cn.actual = Size::new(
                    (w - row.level as Px * self.indent - 16.0).max(0.0),
                    self.row_height,
                );
                cn.selected = self.selected_index == Some(i);
                cn.background_color = if self.selected_index == Some(i) {
                    Some(crate::core::Color(0xFFD0E4FF))
                } else {
                    None
                };
                cn.visible = (i as Px * self.row_height - self.scroll_position) < h;
            }
        }
        // 展开三角 + 图标绘制。
        let mut ops: Vec<DrawOp> = Vec::new();
        for (i, row) in rows.iter().enumerate() {
            let y = i as Px * self.row_height - self.scroll_position;
            if y + self.row_height < 0.0 || y > h {
                continue;
            }
            let x = row.level as Px * self.indent;
            if row.branch {
                let cx = x + 6.0;
                let cy = y + self.row_height * 0.5;
                if row.open {
                    ops.push(DrawOp::Polygon {
                        points: vec![(cx - 4.0, cy - 2.0), (cx + 4.0, cy - 2.0), (cx, cy + 3.0)],
                        color: 0xFF555555,
                    });
                } else {
                    ops.push(DrawOp::Polygon {
                        points: vec![(cx - 2.0, cy - 4.0), (cx + 3.0, cy), (cx - 2.0, cy + 4.0)],
                        color: 0xFF555555,
                    });
                }
            }
        }
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(DrawScene::new(ops));
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled || ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let rows = self.visible_rows();
        let Some(row_idx) = self.row_at(ev.local_y) else {
            return;
        };
        let row = rows[row_idx].clone();
        if !row.enabled {
            return;
        }
        // 点击展开三角区域（行首缩进并覆盖三角所在区间）。
        let x = row.level as Px * self.indent;
        if row.branch && ev.local_x >= x && ev.local_x < x + 13.0 {
            let open = !row.open;
            if self.expand_item(&row.path, open) {
                ctx.tree
                    .node_mut(id)
                    .dirty
                    .insert(crate::core::DirtyFlags::ALL);
            }
            return;
        }
        self.item_clicks += 1;
        if self.selected_index != Some(row_idx) {
            self.selected_index = Some(row_idx);
            self.changes += 1;
        }
        ctx.tree
            .node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::ALL);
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

    fn sample() -> Tree {
        Tree::new().with_items(vec![TreeItem::new("Root").with_children(vec![
            TreeItem::new("A").with_children(vec![TreeItem::new("A1"), TreeItem::new("A2")]),
            TreeItem::new("B"),
        ])])
    }

    #[test]
    fn tree_flattens_visible_rows() {
        let mut tree = sample();
        assert_eq!(tree.visible_rows().len(), 1); // 只有 Root
        assert!(tree.expand_item(&[0], true));
        let rows = tree.visible_rows();
        assert_eq!(rows.len(), 3); // Root, A, B
        assert_eq!(rows[1].label, "A");
        assert_eq!(rows[1].level, 1);
        assert!(tree.expand_item(&[0, 0], true));
        assert_eq!(tree.visible_rows().len(), 5);
        // showRoot=false：根的孩子们直接作为顶层
        tree.show_root = false;
        let rows = tree.visible_rows();
        assert_eq!(rows[0].label, "A");
        assert_eq!(rows[0].level, 0);
    }

    fn sample_expanded() -> Tree {
        Tree::new().with_items(vec![TreeItem::new("Root").expanded().with_children(vec![
            TreeItem::new("A").with_children(vec![TreeItem::new("A1"), TreeItem::new("A2")]),
            TreeItem::new("B"),
        ])])
    }

    #[test]
    fn tree_click_selects_row() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(Some(Box::new(sample_expanded().with_row_height(20.0))), None);
        root.tree.node_mut(id).explicit = Size::new(200.0, 200.0);
        root.validate();
        // 点击第二行（A）。
        root.dispatch(Event::with_pointer(EventKind::Click, id, 60.0, 30.0));
        root.flush_events();
        root.validate();
        let tree = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Tree>())
            .unwrap();
        assert_eq!(tree.selected_index, Some(1));
        assert_eq!(tree.selected_label().as_deref(), Some("A"));
    }

    #[test]
    fn tree_click_disclosure_toggles_expand() {
        let mut root = UiRoot::new(300.0, 200.0);
        let id = root.mount(Some(Box::new(sample().with_row_height(20.0))), None);
        root.tree.node_mut(id).explicit = Size::new(200.0, 200.0);
        root.validate();
        // 点击第一行标题三角（x < 13）。
        root.dispatch(Event::with_pointer(EventKind::Click, id, 4.0, 10.0));
        root.flush_events();
        root.validate();
        let tree = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Tree>())
            .unwrap();
        assert!(tree.is_item_open(&[0]));
        assert_eq!(tree.expand_events, 1);
    }

    #[test]
    fn expand_children_of_expands_subtree() {
        let mut tree = sample();
        tree.expand_item(&[0], true);
        let n = tree.expand_children_of(&[0], true);
        assert!(n >= 1);
        assert!(tree.is_item_open(&[0, 0]));
        // 全部可见行：Root, A, A1, A2, B
        assert_eq!(tree.visible_rows().len(), 5);
    }
}
