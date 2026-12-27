//! mx.containers.Tile：子节点按固定列数网格排列（简化实现）。

use crate::core::{Component, LayoutCtx, NodeId, Px, Size};

pub struct Tile {
    pub columns: usize,
    pub h_gap: Px,
    pub v_gap: Px,
}

fn tile_gaps(ctx: &LayoutCtx, id: NodeId, tile: &Tile) -> (Px, Px) {
    use crate::mx::core::uicomponent::style_f32;
    (
        style_f32(ctx.tree, id, ctx.styles, "horizontalGap", tile.h_gap),
        style_f32(ctx.tree, id, ctx.styles, "verticalGap", tile.v_gap),
    )
}

impl Default for Tile {
    fn default() -> Self {
        Self { columns: 2, h_gap: 6.0, v_gap: 6.0 }
    }
}

impl Tile {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Component for Tile {
    fn class_name(&self) -> &'static str {
        "mx.containers.Tile"
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (hg, vg) = tile_gaps(ctx, id, self);
        let cols = self.columns.max(1);
        let mut row_w = vec![0.0f32; cols];
        let mut row_h: Vec<f32> = Vec::new();
        let mut idx = 0usize;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            let s = n.explicit_or_measured();
            let r = idx / cols;
            let col = idx % cols;
            if row_h.len() <= r {
                row_h.push(0.0);
            }
            row_w[col] = row_w[col].max(s.w);
            row_h[r] = row_h[r].max(s.h);
            idx += 1;
        }
        let rows = row_h.len();
        let w: Px = row_w.iter().sum::<Px>() + hg * cols.saturating_sub(1) as Px;
        let h: Px = row_h.iter().sum::<Px>() + vg * rows.saturating_sub(1) as Px;
        Size::new(w, h)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let (hg, vg) = tile_gaps(ctx, id, self);
        let cols = self.columns.max(1);
        let mut col_w = vec![0.0f32; cols];
        let mut row_h: Vec<f32> = Vec::new();
        let mut items: Vec<NodeId> = Vec::new();
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node(c);
            if !n.visible || !n.include_in_layout {
                continue;
            }
            items.push(c);
            let s = n.actual;
            let r = (items.len() - 1) / cols;
            let col = (items.len() - 1) % cols;
            if row_h.len() <= r {
                row_h.push(0.0);
            }
            col_w[col] = col_w[col].max(s.w);
            row_h[r] = row_h[r].max(s.h);
        }
        let mut col_x = vec![0.0f32; cols];
        for i in 1..cols {
            col_x[i] = col_x[i - 1] + col_w[i - 1] + hg;
        }
        let mut row_y = vec![0.0f32; row_h.len()];
        for i in 1..row_h.len() {
            row_y[i] = row_y[i - 1] + row_h[i - 1] + vg;
        }
        for (i, c) in items.into_iter().enumerate() {
            let r = i / cols;
            let col = i % cols;
            ctx.tree.node_mut(c).pos = (col_x[col], row_y[r]);
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
