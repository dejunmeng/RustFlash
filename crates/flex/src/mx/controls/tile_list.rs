//! mx.controls.TileList：瓦片式列表（`dataProvider` + 固定瓦片尺寸网格）。
//!
//! 对齐 Flex SDK `mx.controls.TileList` / `TileBase` 核心语义：
//! - `direction`：`"horizontal"`（默认，先填满行）/`"vertical"`（先填满列）。
//! - 瓦片尺寸：`column_width`（样式 `columnWidth`，默认 100）、`row_height`
//!   （样式 `rowHeight`，默认 50）。
//! - 行列约束：`max_rows` / `max_columns`（>0 生效），以及 `column_count`（>0 时显式列数）。
//! - `selected_index`/`selected_item`，`dataProvider` 项选中；点击按本地坐标换算索引。
//! - 事件：`change`、`itemClick`。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

/// Flex `TileList` 默认列宽（`columnWidth` 样式）。
pub const DEFAULT_COLUMN_WIDTH: Px = 100.0;
/// Flex `TileList` 默认行高（`rowHeight` 样式）。
pub const DEFAULT_ROW_HEIGHT: Px = 50.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileDirection {
    Horizontal,
    Vertical,
}

impl TileDirection {
    pub fn parse(s: &str) -> Self {
        match s.trim() {
            "vertical" => TileDirection::Vertical,
            _ => TileDirection::Horizontal,
        }
    }
    pub fn as_str(self) -> &'static str {
        match self {
            TileDirection::Horizontal => "horizontal",
            TileDirection::Vertical => "vertical",
        }
    }
}

#[derive(Clone, Debug)]
pub struct TileList {
    pub items: Vec<String>,
    pub selected_index: Option<usize>,
    pub column_width: Px,
    pub row_height: Px,
    pub direction: TileDirection,
    pub max_rows: usize,
    pub max_columns: usize,
    /// 显式列数（`columnCount`；>0 时优先于方向/空间推导）。
    pub column_count: usize,
    pub font_size: Px,
    pub clicks: usize,
    pub changes: usize,
    pub item_clicks: usize,
}

impl Default for TileList {
    fn default() -> Self {
        Self::new()
    }
}

impl TileList {
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
            selected_index: None,
            column_width: DEFAULT_COLUMN_WIDTH,
            row_height: DEFAULT_ROW_HEIGHT,
            direction: TileDirection::Horizontal,
            max_rows: 0,
            max_columns: 0,
            column_count: 0,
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
    pub fn with_size(mut self, column_width: Px, row_height: Px) -> Self {
        self.column_width = column_width.max(1.0);
        self.row_height = row_height.max(1.0);
        self
    }
    pub fn selected_item(&self) -> Option<&str> {
        self.selected_index
            .and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }

    /// 根据可用尺寸计算列数（与 TileBase 的推导一致）。
    pub fn columns_for(&self, avail_w: Px) -> usize {
        if self.column_count > 0 {
            return self.column_count;
        }
        let fit = ((avail_w / self.column_width.max(1.0)).floor() as usize).max(1);
        if self.max_columns > 0 {
            fit.min(self.max_columns)
        } else {
            fit
        }
    }

    /// 计算行数（考虑 `max_rows`）。
    pub fn rows_for(&self, avail_w: Px) -> usize {
        let cols = self.columns_for(avail_w).max(1);
        let mut rows = (self.items.len() + cols - 1) / cols;
        if self.max_rows > 0 {
            rows = rows.min(self.max_rows);
        }
        rows.max(1)
    }

    /// 索引 → (列, 行)。
    pub fn index_to_cell(&self, index: usize, avail_w: Px) -> (usize, usize) {
        let cols = self.columns_for(avail_w).max(1);
        match self.direction {
            TileDirection::Horizontal => (index % cols, index / cols),
            TileDirection::Vertical => {
                let mut rows = (self.items.len() + cols - 1) / cols;
                if self.max_rows > 0 && rows > self.max_rows {
                    rows = self.max_rows;
                }
                let rows = rows.max(1);
                (index / rows, index % rows)
            }
        }
    }

    /// 本地坐标 → 索引（`None` 表示落在瓦片之外或越界）。
    pub fn index_at(&self, local_x: Px, local_y: Px, avail_w: Px) -> Option<usize> {
        if local_x < 0.0 || local_y < 0.0 {
            return None;
        }
        let col = (local_x / self.column_width.max(1.0)).floor() as usize;
        let row = (local_y / self.row_height.max(1.0)).floor() as usize;
        let cols = self.columns_for(avail_w).max(1);
        let idx = match self.direction {
            TileDirection::Horizontal => row * cols + col,
            TileDirection::Vertical => {
                let mut rows = (self.items.len() + cols - 1) / cols;
                if self.max_rows > 0 && rows > self.max_rows {
                    rows = self.max_rows;
                }
                let rows = rows.max(1);
                if col >= cols || row >= rows {
                    return None;
                }
                col * rows + row
            }
        };
        if idx < self.items.len() {
            Some(idx)
        } else {
            None
        }
    }

    /// 选中索引（程序化）；返回是否变化。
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

impl Component for TileList {
    fn class_name(&self) -> &'static str {
        "mx.controls.TileList"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        let mut cell_w = self.column_width;
        for (i, item) in self.items.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Label");
            let m = SimpleFontMetrics.measure(item, self.font_size);
            let (col, row) = self.index_to_cell(i, self.column_width * self.items.len().max(1) as Px);
            let cn = ctx.tree.node_mut(child);
            cn.text = item.clone();
            cn.pos = (col as Px * cell_w, row as Px * self.row_height);
            cn.explicit = Size::new(cell_w, self.row_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            let _ = m;
            cn.selected = self.selected_index == Some(i);
            ctx.tree.add_child(id, child);
        }
        let _ = &mut cell_w;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree.node_mut(id).text = self.selected_item().unwrap_or("").to_string();
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let cols = self.columns_for(DEFAULT_COLUMN_WIDTH * 2.0).max(1);
        let rows = (self.items.len() + cols - 1) / cols;
        Size::new(cols as Px * self.column_width, rows.max(1) as Px * self.row_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let (col, row) = self.index_to_cell(i, w);
            let n = ctx.tree.node_mut(c);
            n.pos = (col as Px * self.column_width, row as Px * self.row_height);
            n.actual = Size::new(self.column_width, self.row_height);
            n.selected = self.selected_index == Some(i);
            n.background_color = if self.selected_index == Some(i) {
                Some(crate::core::Color(0xFFD0E4FF))
            } else {
                None
            };
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click {
            return;
        }
        self.clicks += 1;
        let w = ctx.tree.node(id).actual.w;
        if let Some(idx) = self.index_at(ev.local_x, ev.local_y, w) {
            self.item_clicks += 1;
            if self.selected_index != Some(idx) {
                self.selected_index = Some(idx);
                self.changes += 1;
            }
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn tile_list_grid_layout_and_click_selection() {
        let mut root = UiRoot::new(400.0, 300.0);
        let id = root.mount(
            Some(Box::new(
                TileList::new()
                    .with_items(["A", "B", "C", "D"])
                    .with_size(100.0, 50.0),
            )),
            None,
        );
        root.tree.node_mut(id).explicit = Size::new(200.0, 200.0);
        root.validate();
        // 200 宽 → 2 列；索引 3 位于第 1 行第 1 列 → (100, 50)。
        root.pointer_up(120.0, 60.0);
        let tl = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<TileList>())
            .unwrap();
        assert_eq!(tl.selected_index, Some(3));
        assert_eq!(tl.selected_item(), Some("D"));
    }

    #[test]
    fn tile_list_vertical_direction_fills_columns_first() {
        let mut v = TileList::new()
            .with_items(["A", "B", "C", "D", "E"])
            .with_size(100.0, 50.0);
        v.direction = TileDirection::Vertical;
        // 可用宽 200 → 2 列；垂直方向先填列：rows = ceil(5/2) = 3。
        assert_eq!(v.index_to_cell(0, 200.0), (0, 0));
        assert_eq!(v.index_to_cell(1, 200.0), (0, 1));
        assert_eq!(v.index_to_cell(3, 200.0), (1, 0));
        assert_eq!(v.index_at(100.0, 0.0, 200.0), Some(3));
    }
}
