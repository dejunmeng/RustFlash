//! mx.containers.Grid / GridRow / GridItem：网格布局容器族。
//!
//! 对齐 Flex SDK `Grid.as` / `GridRow.as` / `GridItem.as`：
//! - `Grid.horizontalGap`（默认 8）/ `verticalGap`（默认 6）。
//! - 子节点必须为 `GridRow`；`GridRow` 的子节点必须为 `GridItem`。
//! - `GridItem.colSpan`（默认 1）/ `rowSpan`（默认 1）：跨列 / 跨行。
//! - 行高取该行各项的最大首选高度；列宽取各项最大首选宽度。
//! - 跨行/跨列项占据组合空间；被跨行占用的单元格跳过。
//! - 整体测量 = 列宽总和 + 间隙；行高总和 + 间隙。

use crate::core::{
    BuildCtx, Component, LayoutCtx, NodeId, Px, Size,
};

/// `mx.containers.GridItem`：网格单元，可跨行/跨列。
#[derive(Clone, Debug)]
pub struct GridItem {
    pub col_span: usize,
    pub row_span: usize,
}

impl Default for GridItem {
    fn default() -> Self {
        Self::new()
    }
}

impl GridItem {
    pub fn new() -> Self {
        Self {
            col_span: 1,
            row_span: 1,
        }
    }
    pub fn with_spans(mut self, col_span: usize, row_span: usize) -> Self {
        self.col_span = col_span.max(1);
        self.row_span = row_span.max(1);
        self
    }
}

/// 节点样式覆盖键：GridItem 跨列数。
pub const GRID_COL_SPAN: &str = "grid_col_span";
/// 节点样式覆盖键：GridItem 跨行数。
pub const GRID_ROW_SPAN: &str = "grid_row_span";
/// 节点样式覆盖键：GridRow 显式行高。
pub const GRID_ROW_HEIGHT: &str = "grid_row_height";

fn write_grid_meta(tree: &mut crate::core::Tree, id: NodeId) {
    let _ = tree;
    let _ = id;
}

impl Component for GridItem {
    fn class_name(&self) -> &'static str {
        "mx.containers.GridItem"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.commit_properties(id, ctx);
        ctx.tree.node_mut(id).include_in_layout = true;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.style_overrides.insert(
            GRID_COL_SPAN.to_string(),
            crate::core::StyleValue::Number(self.col_span.max(1) as f32),
        );
        n.style_overrides.insert(
            GRID_ROW_SPAN.to_string(),
            crate::core::StyleValue::Number(self.row_span.max(1) as f32),
        );
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// `mx.containers.GridRow`：网格行（子节点为 `GridItem`）。
#[derive(Clone, Debug)]
pub struct GridRow {
    /// 显式行高（None 使用该行项的首选高度）。
    pub height: Option<Px>,
    pub clip_content: bool,
}

impl Default for GridRow {
    fn default() -> Self {
        Self::new()
    }
}

impl GridRow {
    pub fn new() -> Self {
        Self {
            height: None,
            clip_content: false,
        }
    }
}

impl Component for GridRow {
    fn class_name(&self) -> &'static str {
        "mx.containers.GridRow"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.commit_properties(id, ctx);
        ctx.tree.node_mut(id).include_in_layout = true;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        match self.height {
            Some(h) => {
                n.style_overrides.insert(
                    GRID_ROW_HEIGHT.to_string(),
                    crate::core::StyleValue::Number(h),
                );
            }
            None => {
                n.style_overrides.remove(GRID_ROW_HEIGHT);
            }
        }
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let mut w = 0.0f32;
        let mut h = self.height.unwrap_or(0.0);
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            let s = n.explicit_or_measured();
            w += s.w;
            h = h.max(s.h);
        }
        Size::new(w, h)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 网格布局计算结果（供 measure / updateDisplayList 复用）。
#[derive(Clone, Debug, Default)]
pub struct GridMetrics {
    pub cols: usize,
    pub rows: usize,
    pub col_widths: Vec<Px>,
    pub row_heights: Vec<Px>,
}

#[derive(Clone, Debug)]
pub struct Grid {
    pub horizontal_gap: Px,
    pub vertical_gap: Px,
}

impl Default for Grid {
    fn default() -> Self {
        Self::new()
    }
}

impl Grid {
    /// Flex `Grid` 样式默认值：horizontalGap=8, verticalGap=6。
    pub fn new() -> Self {
        Self {
            horizontal_gap: 8.0,
            vertical_gap: 6.0,
        }
    }
    pub fn with_gaps(mut self, h: Px, v: Px) -> Self {
        self.horizontal_gap = h;
        self.vertical_gap = v;
        self
    }

    /// 计算网格列宽/行高（读取树中 GridRow/GridItem 的 span 与首选尺寸）。
    pub fn compute_metrics(&self, tree: &crate::core::Tree, id: NodeId) -> GridMetrics {
        let rows: Vec<NodeId> = tree.node(id).children.clone();
        let rows: Vec<NodeId> = rows
            .into_iter()
            .filter(|r| {
                let n = tree.node(*r);
                n.visible && n.include_in_layout
            })
            .collect();
        let num_rows = rows.len();
        let mut num_cols = 0usize;

        // 1. 计算列数并收集项（行、起始列按顺序排布，跳过被跨行占用的格子）。
        struct Placed {
            node: NodeId,
            row: usize,
            col: usize,
            col_span: usize,
            row_span: usize,
        }
        // 先确定列数（各行 item 的 colSpan 总和的最大值）。
        for &r in &rows {
            let mut sum = 0usize;
            for item in tree.node(r).children.clone() {
                let cs = spans_of(tree.node(item)).0;
                sum += cs;
            }
            num_cols = num_cols.max(sum);
        }
        if num_cols == 0 {
            return GridMetrics::default();
        }
        let mut occupied = vec![vec![false; num_cols]; num_rows];
        let mut placed: Vec<Placed> = Vec::new();
        for (ri, &r) in rows.iter().enumerate() {
            let comps: Vec<NodeId> = tree
                .node(r)
                .children
                .iter()
                .copied()
                .filter(|c| {
                    let n = tree.node(*c);
                    n.visible && n.include_in_layout
                })
                .collect();
            let mut scan_col = 0usize;
            for item in comps {
                let (cs, rs) = spans_of(tree.node(item));
                // 找到该行下一个空闲列。
                let mut col = scan_col;
                while col < num_cols && occupied[ri][col] {
                    col += 1;
                }
                if col >= num_cols {
                    col = num_cols.saturating_sub(1);
                }
                let cs = cs.min(num_cols - col).max(1);
                let rs = rs.min(num_rows - ri).max(1);
                for dr in 0..rs {
                    for dc in 0..cs {
                        occupied[ri + dr][col + dc] = true;
                    }
                }
                placed.push(Placed {
                    node: item,
                    row: ri,
                    col,
                    col_span: cs,
                    row_span: rs,
                });
                scan_col = col + cs;
            }
        }

        // 2. 列宽：取覆盖该列的项“首选宽度 / span”的最大值。
        let mut col_widths = vec![0.0f32; num_cols];
        for p in &placed {
            let node = tree.node(p.node);
            let pref = preferred_w(node);
            let per = if p.col_span > 0 {
                pref / p.col_span as Px
            } else {
                pref
            };
            for dc in 0..p.col_span {
                if let Some(slot) = col_widths.get_mut(p.col + dc) {
                    *slot = slot.max(per);
                }
            }
        }
        // 3. 行高：GridRow 显式高度优先，否则取该行项首选高度的最大值。
        let mut row_heights = vec![0.0f32; num_rows];
        for (ri, &r) in rows.iter().enumerate() {
            let row_h = row_height_of(tree.node(r));
            row_heights[ri] = row_h.unwrap_or(0.0);
        }
        for p in &placed {
            let node = tree.node(p.node);
            let pref = preferred_h(node);
            let per = if p.row_span > 0 {
                pref / p.row_span as Px
            } else {
                pref
            };
            for dr in 0..p.row_span {
                if let Some(slot) = row_heights.get_mut(p.row + dr) {
                    *slot = slot.max(per);
                }
            }
        }
        // 「凡有 GridItem 的行/列至少 0」已自然满足（无项时为 0）。
        let _ = &placed;
        GridMetrics {
            cols: num_cols,
            rows: num_rows,
            col_widths,
            row_heights,
        }
    }

    /// 项在网格中的 (行, 列, 跨列, 跨行) 定位（与 compute_metrics 一致）。
    fn placed_items(
        &self,
        tree: &crate::core::Tree,
        id: NodeId,
    ) -> Vec<(NodeId, usize, usize, usize, usize)> {
        let rows: Vec<NodeId> = tree
            .node(id)
            .children
            .iter()
            .copied()
            .filter(|r| {
                let n = tree.node(*r);
                n.visible && n.include_in_layout
            })
            .collect();
        let num_rows = rows.len();
        let mut num_cols = 0usize;
        for &r in &rows {
            let mut sum = 0usize;
            for item in tree.node(r).children.clone() {
                let cs = spans_of(tree.node(item)).0;
                sum += cs;
            }
            num_cols = num_cols.max(sum);
        }
        if num_cols == 0 || num_rows == 0 {
            return Vec::new();
        }
        let mut occupied = vec![vec![false; num_cols]; num_rows];
        let mut out = Vec::new();
        for (ri, &r) in rows.iter().enumerate() {
            let comps: Vec<NodeId> = tree
                .node(r)
                .children
                .iter()
                .copied()
                .filter(|c| {
                    let n = tree.node(*c);
                    n.visible && n.include_in_layout
                })
                .collect();
            let mut scan_col = 0usize;
            for item in comps {
                let (cs, rs) = spans_of(tree.node(item));
                let mut col = scan_col;
                while col < num_cols && occupied[ri][col] {
                    col += 1;
                }
                if col >= num_cols {
                    col = num_cols.saturating_sub(1);
                }
                let cs = cs.min(num_cols - col).max(1);
                let rs = rs.min(num_rows - ri).max(1);
                for dr in 0..rs {
                    for dc in 0..cs {
                        occupied[ri + dr][col + dc] = true;
                    }
                }
                out.push((item, ri, col, cs, rs));
                scan_col = col + cs;
            }
        }
        out
    }
}

/// 读取 GridItem 的 (colSpan, rowSpan)。
fn spans_of(n: &crate::core::Node) -> (usize, usize) {
    let read = |key: &str| -> usize {
        match n.style_overrides.get(key) {
            Some(crate::core::StyleValue::Number(v)) => (*v as usize).max(1),
            _ => 1,
        }
    };
    (read(GRID_COL_SPAN), read(GRID_ROW_SPAN))
}

/// 读取 GridRow 的显式行高。
fn row_height_of(n: &crate::core::Node) -> Option<Px> {
    match n.style_overrides.get(GRID_ROW_HEIGHT) {
        Some(crate::core::StyleValue::Number(v)) => Some(*v),
        _ => None,
    }
}

fn preferred_w(n: &crate::core::Node) -> Px {
    if n.explicit.w.is_finite() {
        n.explicit.w
    } else if n.measured.w > 0.0 {
        n.measured.w
    } else {
        0.0
    }
}

fn preferred_h(n: &crate::core::Node) -> Px {
    if n.explicit.h.is_finite() {
        n.explicit.h
    } else if n.measured.h > 0.0 {
        n.measured.h
    } else {
        0.0
    }
}

impl Component for Grid {
    fn class_name(&self) -> &'static str {
        "mx.containers.Grid"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).include_in_layout = true;
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let m = self.compute_metrics(ctx.tree, id);
        if m.cols == 0 || m.rows == 0 {
            return Size::default();
        }
        let w: Px = m.col_widths.iter().sum::<Px>()
            + self.horizontal_gap * (m.cols.saturating_sub(1)) as Px;
        let h: Px = m.row_heights.iter().sum::<Px>()
            + self.vertical_gap * (m.rows.saturating_sub(1)) as Px;
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let m = self.compute_metrics(ctx.tree, id);
        if m.cols == 0 || m.rows == 0 {
            return;
        }
        // 列/行起点。
        let mut col_x = vec![0.0f32; m.cols];
        for c in 1..m.cols {
            col_x[c] = col_x[c - 1] + m.col_widths[c - 1] + self.horizontal_gap;
        }
        let mut row_y = vec![0.0f32; m.rows];
        for r in 1..m.rows {
            row_y[r] = row_y[r - 1] + m.row_heights[r - 1] + self.vertical_gap;
        }
        // 行节点覆盖整个网格宽度。
        for (ri, r) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            if ri >= m.rows {
                continue;
            }
            let n = ctx.tree.node_mut(r);
            n.pos = (0.0, row_y[ri]);
            n.actual = Size::new(
                w.max(col_x.last().copied().unwrap_or(0.0) + m.col_widths.last().copied().unwrap_or(0.0)),
                m.row_heights[ri],
            );
        }
        // 项定位（含跨行/跨列）。
        for (item, row, col, cs, rs) in self.placed_items(ctx.tree, id) {
            let x = col_x[col];
            let y = row_y[row];
            let mut cw = 0.0f32;
            for dc in 0..cs {
                cw += m.col_widths.get(col + dc).copied().unwrap_or(0.0);
            }
            cw += self.horizontal_gap * (cs.saturating_sub(1)) as Px;
            let mut ch = 0.0f32;
            for dr in 0..rs {
                ch += m.row_heights.get(row + dr).copied().unwrap_or(0.0);
            }
            ch += self.vertical_gap * (rs.saturating_sub(1)) as Px;
            // 项的父是 GridRow；相对父坐标 = 减去行起点。
            let row_y0 = row_y[row];
            let n = ctx.tree.node_mut(item);
            n.pos = (x, 0.0);
            n.actual = Size::new(cw, ch);
            let _ = row_y0;
            let _ = y;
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

    fn mount_item(root: &mut UiRoot, row: NodeId, cs: usize, rs: usize, w: f32, h: f32) -> NodeId {
        let id = root.mount(
            Some(Box::new(GridItem::new().with_spans(cs, rs))),
            Some(row),
        );
        root.tree.node_mut(id).explicit = Size::new(w, h);
        id
    }

    #[test]
    fn grid_lays_out_rows_and_columns() {
        let mut root = UiRoot::new(400.0, 300.0);
        let grid = root.mount(Some(Box::new(Grid::new())), None);
        let r1 = root.mount(Some(Box::new(GridRow::new())), Some(grid));
        let a = mount_item(&mut root, r1, 1, 1, 40.0, 10.0);
        let b = mount_item(&mut root, r1, 1, 1, 60.0, 20.0);
        let r2 = root.mount(Some(Box::new(GridRow::new())), Some(grid));
        let c = mount_item(&mut root, r2, 1, 1, 30.0, 15.0);
        let d = mount_item(&mut root, r2, 1, 1, 50.0, 15.0);
        root.validate();
        // 列宽：max(40,30)=40, max(60,50)=60；行高：max(10,20)=20, 15。
        assert_eq!(root.tree.node(r1).actual.h, 20.0);
        assert_eq!(root.tree.node(r2).actual.h, 15.0);
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (40.0 + 8.0, 0.0));
        assert_eq!(root.tree.node(c).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(r2).pos, (0.0, 20.0 + 6.0));
        // 测量宽 = 40 + 8 + 60 = 108，高 = 20 + 6 + 15 = 41。
        assert_eq!(root.tree.node(grid).measured, Size::new(108.0, 41.0));
        let _ = (c, d);
    }

    #[test]
    fn grid_item_spans_multiple_columns() {
        let mut root = UiRoot::new(400.0, 300.0);
        let grid = root.mount(Some(Box::new(Grid::new().with_gaps(4.0, 4.0))), None);
        let r1 = root.mount(Some(Box::new(GridRow::new())), Some(grid));
        let a = mount_item(&mut root, r1, 2, 1, 100.0, 10.0);
        let r2 = root.mount(Some(Box::new(GridRow::new())), Some(grid));
        let b = mount_item(&mut root, r2, 1, 1, 40.0, 10.0);
        let d = mount_item(&mut root, r2, 1, 1, 40.0, 10.0);
        root.validate();
        // 跨 2 列：列宽各 50（100/2）。第二行两个 40 → 列宽仍 50/50。
        assert_eq!(root.tree.node(a).actual.w, 100.0 + 4.0); // 50+4+50
        assert_eq!(root.tree.node(b).pos, (0.0, 0.0));
        assert_eq!(root.tree.node(d).pos, (50.0 + 4.0, 0.0));
        // 测量宽 = 50+4+50 = 104。
        assert_eq!(root.tree.node(grid).measured.w, 104.0);
    }
}
