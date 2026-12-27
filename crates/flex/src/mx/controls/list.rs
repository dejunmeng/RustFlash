//! mx.controls.List / DataGrid：最小列表与表格控件（非 AVM2）。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, SimpleFontMetrics, Size,
    TextMeasurer,
};

pub const ROW_HEIGHT: Px = 22.0;

#[derive(Default)]
pub struct List {
    pub items: Vec<String>,
    pub selected_index: Option<usize>,
    pub clicks: usize,
    pub row_height: Px,
    pub font_size: Px,
}

impl List {
    pub fn new() -> Self {
        Self { items: Vec::new(), selected_index: None, clicks: 0, row_height: ROW_HEIGHT, font_size: 12.0 }
    }
    pub fn selected_label(&self) -> Option<&str> {
        self.selected_index.and_then(|i| self.items.get(i).map(|s| s.as_str()))
    }
}

impl Component for List {
    fn class_name(&self) -> &'static str { "mx.controls.List" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        build_rows(&self.items, id, ctx, self.row_height, self.font_size);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let mw = self
            .items
            .iter()
            .map(|s| SimpleFontMetrics.measure(s, self.font_size).w + 12.0)
            .fold(80.0f32, f32::max);
        Size::new(mw, self.items.len().max(1) as Px * self.row_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, _h: Px) {
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            let n = ctx.tree.node_mut(c);
            n.pos = (0.0, i as Px * self.row_height);
            n.actual = Size::new(w, self.row_height);
            n.background_color = if self.selected_index == Some(i) {
                Some(crate::core::Color(0xFFD0E4FF))
            } else {
                None
            };
            n.selected = self.selected_index == Some(i);
        }
    }
    fn on_event(&mut self, id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.items.is_empty() {
                let row = (ev.local_y.max(0.0) / self.row_height.max(1.0)).floor() as usize;
                self.selected_index = Some(row.min(self.items.len() - 1));
            }
            let _ = id;
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}

fn build_rows(items: &[String], id: NodeId, ctx: &mut BuildCtx, row_height: Px, font_size: Px) {
    for (i, item) in items.iter().enumerate() {
        let child = ctx.tree.add_node("mx.controls.Label");
        let m = SimpleFontMetrics.measure(item, font_size);
        let cn = ctx.tree.node_mut(child);
        cn.text = item.clone();
        cn.pos = (0.0, i as Px * row_height);
        cn.explicit = Size::new(m.w + 8.0, row_height);
        cn.measured = cn.explicit;
        cn.actual = cn.explicit;
        ctx.tree.add_child(id, child);
    }
}

#[derive(Default)]
pub struct DataGrid {
    pub columns: Vec<String>,
    pub rows: Vec<Vec<String>>,
    pub selected_row: Option<usize>,
    pub clicks: usize,
    pub row_height: Px,
    pub col_width: Px,
}

impl DataGrid {
    pub fn new() -> Self {
        Self { columns: Vec::new(), rows: Vec::new(), selected_row: None, clicks: 0, row_height: ROW_HEIGHT, col_width: 90.0 }
    }
}

impl Component for DataGrid {
    fn class_name(&self) -> &'static str { "mx.controls.DataGrid" }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
        n.background_color = Some(crate::core::Color::WHITE);
        n.border_style = Some("solid".into());
        let mut y = 0.0f32;
        if !self.columns.is_empty() {
            let header = ctx.tree.add_node("mx.controls.Label");
            let hn = ctx.tree.node_mut(header);
            hn.text = self.columns.join(" | ");
            hn.pos = (0.0, 0.0);
            hn.explicit = Size::new(self.columns.len() as Px * self.col_width, self.row_height);
            hn.measured = hn.explicit;
            hn.actual = hn.explicit;
            ctx.tree.add_child(id, header);
            y += self.row_height;
        }
        for (ri, row) in self.rows.iter().enumerate() {
            let child = ctx.tree.add_node("mx.controls.Label");
            let cn = ctx.tree.node_mut(child);
            cn.text = row.join(" | ");
            cn.pos = (0.0, y + ri as Px * self.row_height);
            cn.explicit = Size::new(self.col_width * row.len().max(1) as Px, self.row_height);
            cn.measured = cn.explicit;
            cn.actual = cn.explicit;
            ctx.tree.add_child(id, child);
        }
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let cols = self.columns.len().max(1) as Px;
        let rows = self.rows.len() + usize::from(!self.columns.is_empty());
        Size::new(cols * self.col_width, rows.max(1) as Px * self.row_height)
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, _w: Px, _h: Px) {
        let offset = usize::from(!self.columns.is_empty());
        for (i, c) in ctx.tree.node(id).children.clone().into_iter().enumerate() {
            if i >= offset {
                let row = i - offset;
                ctx.tree.node_mut(c).background_color = if self.selected_row == Some(row) {
                    Some(crate::core::Color(0xFFD0E4FF))
                } else {
                    None
                };
                ctx.tree.node_mut(c).selected = self.selected_row == Some(row);
            }
        }
    }
    fn on_event(&mut self, _id: NodeId, _ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.clicks += 1;
            if !self.rows.is_empty() {
                let header = usize::from(!self.columns.is_empty());
                let at = (ev.local_y.max(0.0) / self.row_height.max(1.0)).floor() as usize;
                let row = at.saturating_sub(header).min(self.rows.len() - 1);
                self.selected_row = Some(row);
            }
        }
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> { Some(self) }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> { Some(self) }
}
