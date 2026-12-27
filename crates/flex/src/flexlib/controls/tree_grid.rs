//! flexlib.controls.{TreeGrid, TreeGridColumn}：最小树形表格（表头 + 行）。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const HEADER_HEIGHT: Px = 22.0;
pub const ROW_HEIGHT: Px = 20.0;
pub const DEFAULT_COL_WIDTH: Px = 90.0;
/// Legacy `TreeGrid` 的 `indentation` 样式默认值（`setStyle("indentation", 18)`）。
pub const DEFAULT_INDENTATION: Px = 18.0;

pub struct TreeGridColumn {
    pub header_text: String,
    pub data_field: String,
    pub width: Px,
    pub height: Px,
}

impl TreeGridColumn {
    pub fn new(header_text: impl Into<String>, data_field: impl Into<String>) -> Self {
        Self {
            header_text: header_text.into(),
            data_field: data_field.into(),
            width: f32::NAN,
            height: HEADER_HEIGHT,
        }
    }
    pub fn with_width(mut self, w: Px) -> Self {
        self.width = w;
        self
    }
    pub fn measured_size(&self) -> Size {
        let tw = SimpleFontMetrics.measure(&self.header_text, 12.0).w + 16.0;
        let w = if self.width.is_finite() { self.width } else { tw.max(60.0) };
        Size::new(w, self.height)
    }
}

impl Default for TreeGridColumn {
    fn default() -> Self {
        Self::new("", "")
    }
}

impl Component for TreeGridColumn {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.TreeGridColumn"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = self.header_text.clone();
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.header_text.clone();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measured_size()
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

pub struct TreeGrid {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    /// 每行的树深度（0 = 根级）；与 `rows` 等长，默认全 0。
    pub depths: Vec<usize>,
    pub selected_row: Option<usize>,
    pub clicks: usize,
    pub column_widths: Vec<Px>,
    pub header_height: Px,
    pub row_height: Px,
    pub col_width: Px,
    /// 每层缩进量（Legacy `indentation` 样式，默认 18）。
    pub indentation: Px,
    /// 已展开的分支行索引（Legacy `_openItems`）。
    pub open_items: std::collections::HashSet<usize>,
    pub show_root: bool,
    pub has_root: bool,
    /// 行 → (关闭图标, 打开图标)（Legacy `itemIcons`）。
    pub item_icons: Vec<(String, String)>,
    /// 最近一次 `dispatchTreeEvent` 的事件类型。
    pub last_tree_event: Option<String>,
}

impl TreeGrid {
    pub fn new() -> Self {
        Self {
            columns: Vec::new(),
            rows: Vec::new(),
            depths: Vec::new(),
            selected_row: None,
            clicks: 0,
            column_widths: Vec::new(),
            header_height: HEADER_HEIGHT,
            row_height: ROW_HEIGHT,
            col_width: DEFAULT_COL_WIDTH,
            indentation: DEFAULT_INDENTATION,
            open_items: std::collections::HashSet::new(),
            show_root: true,
            has_root: false,
            item_icons: Vec::new(),
            last_tree_event: None,
        }
    }
    pub fn with_depths(mut self, depths: Vec<usize>) -> Self {
        self.depths = depths;
        self
    }
    pub fn depth_of(&self, row: usize) -> usize {
        self.depths.get(row).copied().unwrap_or(0)
    }
    /// 行是否有子行（下一行深度更深）。
    pub fn is_branch(&self, row: usize) -> bool {
        self.depth_of(row + 1) > self.depth_of(row)
    }
    /// Legacy `initListData` 的缩进：`(depth - (showRoot ? 1 : 2)) * indentation`，
    /// 钳制为非负（根行不向左溢出）。
    pub fn indent_of(&self, row: usize) -> Px {
        let base = if self.show_root { 1 } else { 2 };
        (self.depth_of(row) as i32 - base).max(0) as Px * self.indentation
    }
    /// 行是否有同级兄弟（Legacy `!isLastItem`）：其后存在同深度行，
    /// 且中间行深度均更深（即未先出现更浅层级）。
    pub fn has_sibling(&self, row: usize) -> bool {
        let d = self.depth_of(row);
        for j in row + 1..self.rows.len() {
            let dj = self.depth_of(j);
            if dj == d {
                return true;
            }
            if dj < d {
                return false;
            }
        }
        false
    }
    /// 将一行对应的 `TreeGridListData` 字段写入行节点样式，供绘制器
    /// （树干线/披露图标定位）读取。
    fn apply_row_list_data(&self, tree: &mut crate::core::Tree, child: NodeId, row: usize) {
        let n = tree.node_mut(child);
        n.style_overrides.insert("depth".into(), crate::core::StyleValue::Number(self.depth_of(row) as Px));
        n.style_overrides.insert("indent".into(), crate::core::StyleValue::Number(self.indent_of(row)));
        n.style_overrides.insert("indentationGap".into(), crate::core::StyleValue::Number(self.indentation));
        n.style_overrides.insert("hasChildren".into(), crate::core::StyleValue::Bool(self.is_branch(row)));
        n.style_overrides.insert("hasSibling".into(), crate::core::StyleValue::Bool(self.has_sibling(row)));
        n.style_overrides.insert("open".into(), crate::core::StyleValue::Bool(self.is_item_open(row)));
    }
    pub fn is_item_open(&self, row: usize) -> bool {
        self.open_items.contains(&row)
    }
    pub fn open_item_at(&mut self, row: usize) {
        if row < self.rows.len() && self.is_branch(row) {
            self.open_items.insert(row);
        }
    }
    pub fn close_item_at(&mut self, row: usize) {
        self.open_items.remove(&row);
    }
    pub fn close_all_items(&mut self) {
        self.open_items.clear();
    }
    pub fn set_item_icon(&mut self, row: usize, closed: impl Into<String>, opened: impl Into<String>) {
        if row >= self.item_icons.len() {
            self.item_icons.resize_with(row + 1, || (String::new(), String::new()));
        }
        self.item_icons[row] = (closed.into(), opened.into());
    }
    /// 当前图标：展开用 opened，否则用 closed。
    pub fn item_to_icon(&self, row: usize) -> Option<String> {
        self.item_icons.get(row).map(|(closed, opened)| {
            if self.is_item_open(row) { opened.clone() } else { closed.clone() }
        })
    }
    pub fn dispatch_tree_event(&mut self, event_type: impl Into<String>) {
        self.last_tree_event = Some(event_type.into());
    }
    /// 按展开状态过滤可见行（关闭分支的子行隐藏）。
    pub fn visible_rows(&self) -> Vec<usize> {
        let mut out = Vec::new();
        let mut hidden_below: Option<usize> = None;
        for (i, _) in self.rows.iter().enumerate() {
            let depth = self.depth_of(i);
            if let Some(boundary) = hidden_below {
                if depth > boundary {
                    continue;
                }
                hidden_below = None;
            }
            out.push(i);
            if self.is_branch(i) && !self.is_item_open(i) {
                hidden_below = Some(depth);
            }
        }
        out
    }
    pub fn with_data(mut self, columns: Vec<String>, rows: Vec<Vec<String>>) -> Self {
        self.depths = vec![0; rows.len()];
        self.columns = columns;
        self.rows = rows;
        self
    }
    pub fn col_width(&self, i: usize) -> Px {
        self.column_widths
            .get(i)
            .copied()
            .filter(|w| w.is_finite() && *w > 0.0)
            .unwrap_or(self.col_width)
    }
    pub fn total_width(&self) -> Px {
        (0..self.columns.len()).map(|i| self.col_width(i)).sum()
    }
    pub fn select(&mut self, index: usize) -> bool {
        if index < self.rows.len() {
            self.selected_row = Some(index);
            true
        } else {
            false
        }
    }
    pub fn select_next(&mut self) {
        if self.rows.is_empty() {
            self.selected_row = None;
            return;
        }
        self.selected_row = Some(match self.selected_row {
            Some(i) => (i + 1) % self.rows.len(),
            None => 0,
        });
    }
    pub fn measure_grid(&self) -> Size {
        let w = self.total_width().max(60.0);
        let h = self.header_height + self.rows.len() as Px * self.row_height;
        Size::new(w, h)
    }
}

impl Default for TreeGrid {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for TreeGrid {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.TreeGrid"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
        // 表头子节点
        for (i, col) in self.columns.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.TreeGridColumn");
            let cw = self.col_width(i);
            let cn = ctx.tree.node_mut(child);
            cn.text = col.clone();
            cn.explicit = Size::new(cw, self.header_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            cn.button_mode = true;
            cn.mouse_children = false;
            cn.tab_enabled = false;
            ctx.tree.add_child(id, child);
        }
        // 行子节点（每行一个，单元格文本用 " | " 连接）
        for (ri, row) in self.rows.iter().enumerate() {
            let child = ctx.tree.add_node("flexlib.controls.TreeGridRow");
            let rn = ctx.tree.node_mut(child);
            rn.text = row.join(" | ");
            rn.explicit = Size::new(self.total_width(), self.row_height);
            rn.measured = rn.explicit;
            rn.actual = rn.explicit;
            rn.button_mode = true;
            rn.mouse_children = false;
            rn.tab_enabled = false;
            ctx.tree.add_child(id, child);
            self.apply_row_list_data(ctx.tree, child, ri);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_grid()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        let col_n = self.columns.len();
        let mut x = 0.0f32;
        let kids = ctx.tree.node(id).children.clone();
        let headers = kids.iter().take(col_n).copied().collect::<Vec<_>>();
        for (i, c) in headers.into_iter().enumerate() {
            let cw = self.col_width(i);
            let n = ctx.tree.node_mut(c);
            n.pos = (x, 0.0);
            n.actual = Size::new(cw, self.header_height);
            x += cw;
        }
        // 仅展开状态下的可见行参与布局（Legacy `visibleRows` 过滤）；
        // 折叠分支的子行隐藏，不占行高。
        let visible: std::collections::HashSet<usize> = self.visible_rows().into_iter().collect();
        let mut y = self.header_height;
        for (ri, c) in kids.into_iter().skip(col_n).enumerate() {
            let n = ctx.tree.node_mut(c);
            n.visible = visible.contains(&ri);
            if n.visible {
                n.pos = (0.0, y);
                n.actual = Size::new(w.max(self.total_width()), self.row_height);
                y += self.row_height;
            }
            n.selected = self.selected_row == Some(ri);
            // 深度/缩进/展开状态可能在创建后变化，每次布局都刷新样式。
            self.apply_row_list_data(ctx.tree, c, ri);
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

#[cfg(test)]
mod tests {
    use super::*;

    fn grid(depths: Vec<usize>) -> TreeGrid {
        TreeGrid::new()
            .with_data(
                vec!["name".into()],
                (0..depths.len()).map(|i| vec![format!("row{i}")]).collect(),
            )
            .with_depths(depths)
    }

    #[test]
    fn indent_follows_legacy_formula() {
        // showRoot=true（默认）：indent = (depth - 1) * 18，钳制非负。
        let g = grid(vec![1, 2, 2, 3]);
        assert_eq!(g.indent_of(0), 0.0);
        assert_eq!(g.indent_of(1), 18.0);
        assert_eq!(g.indent_of(3), 36.0);
        // showRoot=false：indent = (depth - 2) * 18。
        let mut g2 = grid(vec![2, 3]);
        g2.show_root = false;
        assert_eq!(g2.indent_of(0), 0.0);
        assert_eq!(g2.indent_of(1), 18.0);
        // 根级 depth 0 不向左溢出。
        assert_eq!(grid(vec![0]).indent_of(0), 0.0);
    }

    #[test]
    fn has_sibling_detects_same_depth_successor() {
        let g = grid(vec![1, 2, 2, 2, 3]);
        assert!(!g.has_sibling(0)); // 唯一的 depth-1 行（根）
        assert!(g.has_sibling(1)); // 其后有同深度 2
        assert!(g.has_sibling(2));
        assert!(!g.has_sibling(3)); // 其后只有更深的 3，无同深度
        assert!(!g.has_sibling(4)); // 最后一行
    }

    #[test]
    fn branch_detection_uses_next_depth() {
        let g = grid(vec![1, 2, 2, 2, 3]);
        assert!(g.is_branch(0));
        assert!(!g.is_branch(1));
        assert!(g.is_branch(3));
        assert!(!g.is_branch(4));
    }
}
