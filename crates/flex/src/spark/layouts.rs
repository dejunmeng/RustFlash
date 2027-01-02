//! spark.layouts.*：Spark 布局（Basic / Vertical / Horizontal / Tile / Form /
//! Constraint）。
//!
//! 对齐 Flex 4 Spark 布局语义：
//! - `BasicLayout`：不做排列（子项按各自 `x`/`y` 定位）。
//! - `VerticalLayout`/`HorizontalLayout`：按 `gap` 依次堆叠，支持
//!   `horizontalAlign`/`verticalAlign` 与 `paddingLeft/Top/Right/Bottom`。
//! - `TileLayout`：按 `columnWidth`/`rowHeight`/`requestedColumnCount` 网格排列，
//!   支持 `horizontalGap`/`verticalGap`/`orientation`。
//! - `FormLayout`：单列竖排（FormItem 内部由 `FormItemLayout` 排标签与内容）。
//! - `ConstraintLayout`：行/列定义（`ConstraintRow`/`ConstraintColumn`，
//!   固定尺寸或百分比），子项通过 `style_overrides` 的 `layoutRow`/
//!   `layoutColumn` 指定所在网格。

use crate::core::{EdgeMetrics, HAlign, NodeId, Px, Size, Tree, VAlign};

/// 布局种类（对应各 Spark 布局类）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LayoutKind {
    Basic,
    Vertical,
    Horizontal,
    Tile,
    Form,
    Constraint,
}

impl LayoutKind {
    pub fn class_name(self) -> &'static str {
        match self {
            LayoutKind::Basic => "spark.layouts.BasicLayout",
            LayoutKind::Vertical => "spark.layouts.VerticalLayout",
            LayoutKind::Horizontal => "spark.layouts.HorizontalLayout",
            LayoutKind::Tile => "spark.layouts.TileLayout",
            LayoutKind::Form => "spark.layouts.FormLayout",
            LayoutKind::Constraint => "spark.layouts.ConstraintLayout",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "vertical" | "VerticalLayout" => LayoutKind::Vertical,
            "horizontal" | "HorizontalLayout" => LayoutKind::Horizontal,
            "tile" | "TileLayout" => LayoutKind::Tile,
            "form" | "FormLayout" => LayoutKind::Form,
            "constraint" | "ConstraintLayout" => LayoutKind::Constraint,
            _ => LayoutKind::Basic,
        }
    }
}

/// 布局方向（`TileLayout.orientation`）。
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileOrientation {
    Rows,
    Columns,
}

/// 布局参数（Spark 布局类的公共属性集合）。
#[derive(Clone, Debug)]
pub struct Layout {
    pub kind: LayoutKind,
    /// 主轴间距（`gap`）。
    pub gap: Px,
    pub h_gap: Px,
    pub v_gap: Px,
    pub columns: usize,
    pub column_width: Px,
    pub row_height: Px,
    pub requested_column_count: usize,
    pub requested_row_count: usize,
    pub orientation: TileOrientation,
    pub padding: EdgeMetrics,
    pub h_align: HAlign,
    pub v_align: VAlign,
    pub constraint: ConstraintLayout,
}

impl Default for Layout {
    fn default() -> Self {
        Self::basic()
    }
}

impl Layout {
    fn base(kind: LayoutKind) -> Self {
        Self {
            kind,
            gap: 6.0,
            h_gap: 6.0,
            v_gap: 6.0,
            columns: 0,
            column_width: 0.0,
            row_height: 0.0,
            requested_column_count: 0,
            requested_row_count: 0,
            orientation: TileOrientation::Rows,
            padding: EdgeMetrics::default(),
            h_align: HAlign::Left,
            v_align: VAlign::Top,
            constraint: ConstraintLayout::new(),
        }
    }
    pub fn basic() -> Self {
        Self::base(LayoutKind::Basic)
    }
    pub fn vertical() -> Self {
        let mut l = Self::base(LayoutKind::Vertical);
        l.h_align = HAlign::Left;
        l
    }
    pub fn horizontal() -> Self {
        Self::base(LayoutKind::Horizontal)
    }
    pub fn tile() -> Self {
        Self::base(LayoutKind::Tile)
    }
    pub fn form() -> Self {
        Self::base(LayoutKind::Form)
    }
    pub fn constraint(c: ConstraintLayout) -> Self {
        let mut l = Self::base(LayoutKind::Constraint);
        l.constraint = c;
        l
    }
    pub fn of_kind(kind: LayoutKind) -> Self {
        Self::base(kind)
    }
    pub fn with_gap(mut self, gap: Px) -> Self {
        self.gap = gap;
        self.h_gap = gap;
        self.v_gap = gap;
        self
    }
    pub fn with_gaps(mut self, h_gap: Px, v_gap: Px) -> Self {
        self.h_gap = h_gap;
        self.v_gap = v_gap;
        self
    }
    pub fn with_padding(mut self, p: EdgeMetrics) -> Self {
        self.padding = p;
        self
    }
    pub fn with_columns(mut self, columns: usize) -> Self {
        self.columns = columns;
        self.requested_column_count = columns;
        self
    }
    pub fn with_cell_size(mut self, w: Px, h: Px) -> Self {
        self.column_width = w;
        self.row_height = h;
        self
    }
    pub fn with_align(mut self, h: HAlign, v: VAlign) -> Self {
        self.h_align = h;
        self.v_align = v;
        self
    }

    /// 布局测量：内容尺寸 + padding。
    pub fn measure(&self, tree: &Tree, id: NodeId) -> Size {
        let kids = visible_children(tree, id);
        let pad = self.padding;
        match self.kind {
            LayoutKind::Basic => {
                let mut w = 0.0f32;
                let mut h = 0.0f32;
                for c in kids {
                    let n = tree.node(c);
                    let sz = child_size(n);
                    w = w.max(n.pos.0 + sz.w);
                    h = h.max(n.pos.1 + sz.h);
                }
                Size::new(w + pad.horizontal(), h + pad.vertical())
            }
            LayoutKind::Vertical | LayoutKind::Form => {
                let mut main = 0.0f32;
                let mut cross = 0.0f32;
                for (i, c) in kids.iter().enumerate() {
                    let sz = child_size(tree.node(*c));
                    main += sz.h;
                    cross = cross.max(sz.w);
                    if i > 0 {
                        main += self.gap;
                    }
                }
                Size::new(cross + pad.horizontal(), main + pad.vertical())
            }
            LayoutKind::Horizontal => {
                let mut main = 0.0f32;
                let mut cross = 0.0f32;
                for (i, c) in kids.iter().enumerate() {
                    let sz = child_size(tree.node(*c));
                    main += sz.w;
                    cross = cross.max(sz.h);
                    if i > 0 {
                        main += self.gap;
                    }
                }
                Size::new(main + pad.horizontal(), cross + pad.vertical())
            }
            LayoutKind::Tile => self.tile_measure(tree, &kids),
            LayoutKind::Constraint => Size::new(
                self.constraint.total_width() + pad.horizontal(),
                self.constraint.total_height() + pad.vertical(),
            ),
        }
    }

    fn tile_columns(&self, count: usize, avail_w: Px, cell_w: Px) -> usize {
        if self.requested_column_count > 0 {
            return self.requested_column_count.max(1);
        }
        if self.columns > 0 {
            return self.columns;
        }
        if avail_w > 0.0 && cell_w > 0.0 {
            let c = ((avail_w + self.h_gap) / (cell_w + self.h_gap)).floor() as usize;
            return c.max(1).min(count.max(1));
        }
        1
    }

    fn tile_cells(&self, tree: &Tree, kids: &[NodeId]) -> (usize, Px, Px) {
        let mut cw = self.column_width;
        let mut rh = self.row_height;
        for c in kids {
            let sz = child_size(tree.node(*c));
            if cw <= 0.0 {
                cw = cw.max(sz.w);
            }
            if rh <= 0.0 {
                rh = rh.max(sz.h);
            }
        }
        if cw <= 0.0 {
            cw = 80.0;
        }
        if rh <= 0.0 {
            rh = 24.0;
        }
        let cols = self.tile_columns(kids.len(), 0.0, cw);
        (cols.max(1), cw, rh)
    }

    fn tile_measure(&self, tree: &Tree, kids: &[NodeId]) -> Size {
        let (cols, cw, rh) = self.tile_cells(tree, kids);
        let rows = if kids.is_empty() {
            0
        } else {
            kids.len().div_ceil(cols)
        };
        let w = cols as f32 * cw + (cols.saturating_sub(1)) as f32 * self.h_gap;
        let h = rows as f32 * rh + (rows.saturating_sub(1)) as f32 * self.v_gap;
        Size::new(w + self.padding.horizontal(), h + self.padding.vertical())
    }

    /// 布局：按当前可用尺寸设置子节点尺寸与位置。
    pub fn layout(&self, tree: &mut Tree, id: NodeId, w: Px, h: Px) {
        let kids = visible_children(tree, id);
        let pad = self.padding;
        let inner_w = (w - pad.horizontal()).max(0.0);
        let inner_h = (h - pad.vertical()).max(0.0);
        match self.kind {
            LayoutKind::Basic => {
                // 绝对定位：保留相对位置，仅叠加 padding（面板标题栏占用 padding.top）。
                if pad.left != 0.0 || pad.top != 0.0 {
                    for c in kids.iter() {
                        let n = tree.node_mut(*c);
                        n.pos = (n.pos.0 + pad.left, n.pos.1 + pad.top);
                    }
                }
            }
            LayoutKind::Vertical | LayoutKind::Form => {
                let mut main = 0.0f32;
                let mut sizes: Vec<Size> = Vec::with_capacity(kids.len());
                for (i, c) in kids.iter().enumerate() {
                    let mut sz = child_size(tree.node(*c));
                    // 竖向布局：子项宽度默认铺满（若未显式设置宽度）。
                    let n = tree.node(*c);
                    if n.percent.w.is_finite() && n.percent.w > 0.0 {
                        sz.w = inner_w * (n.percent.w / 100.0);
                    } else if n.explicit.w == 0.0 && n.measured.w == 0.0 {
                        sz.w = inner_w;
                    }
                    sizes.push(sz);
                    main += sz.h;
                    if i > 0 {
                        main += self.gap;
                    }
                }
                let mut cursor = pad.top + (inner_h - main).max(0.0) * self.v_align.factor();
                for (i, c) in kids.iter().enumerate() {
                    let sz = sizes[i];
                    if i > 0 {
                        cursor += self.gap;
                    }
                    let x = pad.left + (inner_w - sz.w).max(0.0) * self.h_align.factor();
                    let n = tree.node_mut(*c);
                    n.actual = sz;
                    n.pos = (x, cursor);
                    cursor += sz.h;
                }
            }
            LayoutKind::Horizontal => {
                let mut main = 0.0f32;
                let mut sizes: Vec<Size> = Vec::with_capacity(kids.len());
                for (i, c) in kids.iter().enumerate() {
                    let sz = child_size(tree.node(*c));
                    sizes.push(sz);
                    main += sz.w;
                    if i > 0 {
                        main += self.gap;
                    }
                }
                let mut cursor = pad.left + (inner_w - main).max(0.0) * self.h_align.factor();
                for (i, c) in kids.iter().enumerate() {
                    let sz = sizes[i];
                    if i > 0 {
                        cursor += self.gap;
                    }
                    let y = pad.top + (inner_h - sz.h).max(0.0) * self.v_align.factor();
                    let n = tree.node_mut(*c);
                    n.actual = sz;
                    n.pos = (cursor, y);
                    cursor += sz.w;
                }
            }
            LayoutKind::Tile => {
                let (mut cols, cw, rh) = self.tile_cells(tree, &kids);
                if self.requested_column_count == 0 && self.columns == 0 && self.column_width <= 0.0 {
                    cols = self.tile_columns(kids.len(), inner_w, cw);
                }
                for (i, c) in kids.iter().enumerate() {
                    let row = i / cols;
                    let col = i % cols;
                    let x = pad.left + col as f32 * (cw + self.h_gap);
                    let y = pad.top + row as f32 * (rh + self.v_gap);
                    let n = tree.node_mut(*c);
                    n.actual = Size::new(cw, rh);
                    n.pos = (x, y);
                }
            }
            LayoutKind::Constraint => {
                let rows = self.constraint.row_edges(inner_h);
                let cols = self.constraint.column_edges(inner_w);
                for c in kids.iter() {
                    let n = tree.node(*c);
                    let row = n
                        .style_overrides
                        .get("layoutRow")
                        .and_then(|v| v.as_f32())
                        .unwrap_or(0.0) as usize;
                    let col = n
                        .style_overrides
                        .get("layoutColumn")
                        .and_then(|v| v.as_f32())
                        .unwrap_or(0.0) as usize;
                    let (x0, x1) = cols.get(col).copied().unwrap_or((pad.left, inner_w));
                    let (y0, y1) = rows.get(row).copied().unwrap_or((pad.top, inner_h));
                    let n = tree.node_mut(*c);
                    n.pos = (x0, y0);
                    n.actual = Size::new((x1 - x0).max(0.0), (y1 - y0).max(0.0));
                }
            }
        }
    }
}

fn child_size(n: &crate::core::Node) -> Size {
    if n.actual.w > 0.0 || n.actual.h > 0.0 {
        n.actual
    } else {
        n.explicit_or_measured()
    }
}

fn visible_children(tree: &Tree, id: NodeId) -> Vec<NodeId> {
    tree.node(id)
        .children
        .iter()
        .copied()
        .filter(|c| {
            tree.is_alive(*c) && {
                let n = tree.node(*c);
                n.visible && n.include_in_layout
            }
        })
        .collect()
}

/// `spark.layouts.ConstraintRow`。
#[derive(Clone, Debug, Default)]
pub struct ConstraintRow {
    /// 固定高度（`NaN` 表示用百分比或自适应）。
    pub height: Px,
    /// 百分比高度（0..100）。
    pub percent_height: Px,
}

impl ConstraintRow {
    pub fn fixed(height: Px) -> Self {
        Self { height, percent_height: f32::NAN }
    }
    pub fn percent(percent: f32) -> Self {
        Self { height: f32::NAN, percent_height: percent }
    }
}

/// `spark.layouts.ConstraintColumn`。
#[derive(Clone, Debug, Default)]
pub struct ConstraintColumn {
    pub width: Px,
    pub percent_width: Px,
}

impl ConstraintColumn {
    pub fn fixed(width: Px) -> Self {
        Self { width, percent_width: f32::NAN }
    }
    pub fn percent(percent: f32) -> Self {
        Self { width: f32::NAN, percent_width: percent }
    }
}

/// `spark.layouts.ConstraintLayout`：行列网格。
#[derive(Clone, Debug, Default)]
pub struct ConstraintLayout {
    pub rows: Vec<ConstraintRow>,
    pub columns: Vec<ConstraintColumn>,
}

impl ConstraintLayout {
    pub fn new() -> Self {
        Self::default()
    }
    pub fn with_rows(mut self, rows: Vec<ConstraintRow>) -> Self {
        self.rows = rows;
        self
    }
    pub fn with_columns(mut self, columns: Vec<ConstraintColumn>) -> Self {
        self.columns = columns;
        self
    }
    pub fn total_height(&self) -> Px {
        self.rows
            .iter()
            .filter(|r| r.height.is_finite())
            .map(|r| r.height)
            .sum()
    }
    pub fn total_width(&self) -> Px {
        self.columns
            .iter()
            .filter(|c| c.width.is_finite())
            .map(|c| c.width)
            .sum()
    }
    /// 解析每行 `(y0, y1)`。
    pub fn row_edges(&self, available: Px) -> Vec<(Px, Px)> {
        let fixed: Px = self
            .rows
            .iter()
            .filter(|r| r.height.is_finite())
            .map(|r| r.height)
            .sum();
        let pct_total: Px = self
            .rows
            .iter()
            .filter(|r| r.percent_height.is_finite())
            .map(|r| r.percent_height)
            .sum();
        let base = (available - fixed).max(0.0);
        let mut y = 0.0f32;
        let mut out = Vec::new();
        for r in &self.rows {
            let h = if r.height.is_finite() {
                r.height
            } else if r.percent_height.is_finite() {
                if pct_total > 0.0 {
                    base * (r.percent_height / pct_total)
                } else {
                    0.0
                }
            } else {
                (available - fixed).max(0.0) / self.rows.len().max(1) as f32
            };
            out.push((y, y + h));
            y += h;
        }
        out
    }
    /// 解析每列 `(x0, x1)`。
    pub fn column_edges(&self, available: Px) -> Vec<(Px, Px)> {
        let fixed: Px = self
            .columns
            .iter()
            .filter(|c| c.width.is_finite())
            .map(|c| c.width)
            .sum();
        let pct_total: Px = self
            .columns
            .iter()
            .filter(|c| c.percent_width.is_finite())
            .map(|c| c.percent_width)
            .sum();
        let base = (available - fixed).max(0.0);
        let mut x = 0.0f32;
        let mut out = Vec::new();
        for col in &self.columns {
            let w = if col.width.is_finite() {
                col.width
            } else if col.percent_width.is_finite() {
                if pct_total > 0.0 {
                    base * (col.percent_width / pct_total)
                } else {
                    0.0
                }
            } else {
                (available - fixed).max(0.0) / self.columns.len().max(1) as f32
            };
            out.push((x, x + w));
            x += w;
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    fn make_box(root: &mut UiRoot, parent: NodeId, w: f32, h: f32) -> NodeId {
        let id = root.mount(None, Some(parent));
        let n = root.tree.node_mut(id);
        n.explicit = Size::new(w, h);
        n.measured = Size::new(w, h);
        n.actual = Size::new(w, h);
        id
    }

    #[test]
    fn vertical_layout_stacks_and_aligns() {
        let mut root = UiRoot::new(300.0, 300.0);
        let parent = root.mount(None, None);
        let a = make_box(&mut root, parent, 50.0, 20.0);
        let b = make_box(&mut root, parent, 80.0, 30.0);
        let layout = Layout::vertical().with_gap(10.0).with_align(HAlign::Center, VAlign::Top);
        layout.layout(&mut root.tree, parent, 200.0, 200.0);
        // a: y=0, x=(200-50)/2=75; b: y=20+10=30, x=(200-80)/2=60.
        assert_eq!(root.tree.node(a).pos, (75.0, 0.0));
        assert_eq!(root.tree.node(b).pos, (60.0, 30.0));
        let m = layout.measure(&root.tree, parent);
        assert_eq!(m, Size::new(80.0, 60.0));
    }

    #[test]
    fn horizontal_layout_padding_and_align() {
        let mut root = UiRoot::new(300.0, 300.0);
        let parent = root.mount(None, None);
        let a = make_box(&mut root, parent, 40.0, 20.0);
        let b = make_box(&mut root, parent, 60.0, 10.0);
        let pad = EdgeMetrics { left: 5.0, top: 4.0, right: 5.0, bottom: 4.0 };
        let layout = Layout::horizontal()
            .with_gap(8.0)
            .with_padding(pad)
            .with_align(HAlign::Left, VAlign::Bottom);
        layout.layout(&mut root.tree, parent, 200.0, 100.0);
        let inner_h = 100.0 - 8.0;
        assert_eq!(root.tree.node(a).pos, (5.0, 4.0 + inner_h - 20.0));
        assert_eq!(root.tree.node(b).pos.0, 5.0 + 40.0 + 8.0);
    }

    #[test]
    fn tile_layout_uses_requested_columns() {
        let mut root = UiRoot::new(300.0, 300.0);
        let parent = root.mount(None, None);
        let mut kids = Vec::new();
        for i in 0..5 {
            kids.push(make_box(&mut root, parent, 40.0 + i as f32, 20.0 + i as f32));
        }
        let layout = Layout::tile().with_columns(3).with_cell_size(50.0, 25.0).with_gaps(4.0, 6.0);
        layout.layout(&mut root.tree, parent, 200.0, 200.0);
        // 第二行第一列。
        assert_eq!(root.tree.node(kids[3]).pos, (0.0, 25.0 + 6.0));
        // 第二列第一行。
        assert_eq!(root.tree.node(kids[1]).pos, (50.0 + 4.0, 0.0));
        assert_eq!(root.tree.node(kids[0]).actual, Size::new(50.0, 25.0));
        let m = layout.measure(&root.tree, parent);
        assert_eq!(m, Size::new(3.0 * 50.0 + 2.0 * 4.0, 2.0 * 25.0 + 6.0));
    }

    #[test]
    fn constraint_layout_places_to_grid_cells() {
        let mut root = UiRoot::new(300.0, 300.0);
        let parent = root.mount(None, None);
        let a = make_box(&mut root, parent, 10.0, 10.0);
        let b = make_box(&mut root, parent, 10.0, 10.0);
        root.tree.node_mut(b).style_overrides.insert("layoutRow".into(), crate::core::StyleValue::Number(1.0));
        root.tree.node_mut(b).style_overrides.insert("layoutColumn".into(), crate::core::StyleValue::Number(1.0));
        let cl = ConstraintLayout::new()
            .with_columns(vec![ConstraintColumn::fixed(60.0), ConstraintColumn::percent(50.0)])
            .with_rows(vec![ConstraintRow::fixed(30.0), ConstraintRow::percent(100.0)]);
        let layout = Layout::constraint(cl);
        layout.layout(&mut root.tree, parent, 200.0, 130.0);
        // 列：60 + 剩余 140 的 100% = 140 → 列1 (60, 200)。
        assert_eq!(root.tree.node(b).pos, (60.0, 30.0));
        assert_eq!(root.tree.node(b).actual, Size::new(140.0, 100.0));
        assert_eq!(root.tree.node(a).pos, (0.0, 0.0));
    }
}
