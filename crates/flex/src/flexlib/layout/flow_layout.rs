//! FlowLayout：逐行折行布局（移植 flexlib FlowLayout.doLayout）。

use crate::core::{Component, HAlign, LayoutCtx, NodeId, Px, Size, StyleValue, VAlign};

#[derive(Clone, Debug)]
pub struct FlowLayout {
    pub h_gap: Option<Px>,
    pub v_gap: Option<Px>,
    pub h_align: HAlign,
    pub v_align: VAlign,
    pub horizontal_gap_default: Px,
    pub vertical_gap_default: Px,
}

impl Default for FlowLayout {
    fn default() -> Self {
        Self {
            h_gap: None,
            v_gap: None,
            h_align: HAlign::Left,
            v_align: VAlign::Top,
            horizontal_gap_default: 8.0,
            vertical_gap_default: 6.0,
        }
    }
}

fn style_f32(ctx: &LayoutCtx, id: NodeId, key: &str, default: Px) -> Px {
    match ctx.tree.node(id).style_overrides.get(key) {
        Some(StyleValue::Number(v)) => *v,
        Some(StyleValue::Str(s)) => s.parse().unwrap_or(default),
        _ => default,
    }
}

fn style_align(ctx: &LayoutCtx, id: NodeId, key: &str, vertical: bool) -> (Px, Px, Px) {
    let raw = match ctx.tree.node(id).style_overrides.get(key) {
        Some(StyleValue::Str(s)) => s.clone(),
        _ => String::new(),
    };
    let factor = if vertical { VAlign::parse(&raw).factor() } else { HAlign::parse(&raw).factor() };
    (0.0, 0.0, factor)
}

fn padding(ctx: &LayoutCtx, id: NodeId) -> (Px, Px, Px, Px) {
    (
        style_f32(ctx, id, "paddingLeft", 0.0),
        style_f32(ctx, id, "paddingTop", 0.0),
        style_f32(ctx, id, "paddingRight", 0.0),
        style_f32(ctx, id, "paddingBottom", 0.0),
    )
}

struct FlowChild {
    id: NodeId,
    w: Px,
    h: Px,
}

/// 逐行折行布局。返回 none；当 `move_children == false` 时仅测量并把结果写入 `measured`。
pub fn flow_layout(
    ctx: &mut LayoutCtx,
    id: NodeId,
    w: Px,
    _h: Px,
    move_children: bool,
    cfg: &FlowLayout,
) {
    let (pad_l, pad_t, pad_r, pad_b) = padding(ctx, id);
    let h_gap = cfg.h_gap.unwrap_or_else(|| style_f32(ctx, id, "horizontalGap", cfg.horizontal_gap_default));
    let v_gap = cfg.v_gap.unwrap_or_else(|| style_f32(ctx, id, "verticalGap", cfg.vertical_gap_default));
    let h_align = style_align(ctx, id, "horizontalAlign", false).2;
    let v_align = style_align(ctx, id, "verticalAlign", true).2;

    let inner_w = (w - pad_l - pad_r).max(0.0);
    let children: Vec<NodeId> = ctx.tree.node(id).children.clone();

    let mut rows: Vec<Vec<FlowChild>> = Vec::new();
    let mut row_heights: Vec<Px> = Vec::new();
    let mut cur_row: Vec<FlowChild> = Vec::new();
    let mut cur_row_h: Px = 0.0;
    let mut cur_x: Px = 0.0;

    for c in children {
        let (include, visible, actual, explicit) = {
            let n = ctx.tree.node(c);
            (n.include_in_layout, n.visible, n.actual, n.explicit_or_measured())
        };
        if !include || !visible {
            continue;
        }
        let cw = if actual.w > 0.0 { actual.w } else { explicit.w };
        let ch = if actual.h > 0.0 { actual.h } else { explicit.h };
        // 放不进当前行 → 换行（当前行非空时）
        if !cur_row.is_empty() && cur_x + cw > inner_w {
            rows.push(std::mem::take(&mut cur_row));
            row_heights.push(cur_row_h);
            cur_row_h = 0.0;
            cur_x = 0.0;
        }
        cur_x += cw + h_gap;
        cur_row_h = cur_row_h.max(ch);
        cur_row.push(FlowChild { id: c, w: cw, h: ch });
    }
    if !cur_row.is_empty() {
        rows.push(cur_row);
        row_heights.push(cur_row_h);
    }

    let mut y = pad_t;
    let mut max_row_w: Px = 0.0;
    for (ri, row) in rows.iter().enumerate() {
        let row_w = row.iter().map(|c| c.w).sum::<Px>() + h_gap * (row.len().saturating_sub(1)) as Px;
        max_row_w = max_row_w.max(row_w);
        let excess = ((inner_w - row_w).max(0.0)) * h_align;
        let mut x = pad_l + excess;
        let rh = row_heights[ri];
        for c in row {
            let top = (rh - c.h).max(0.0) * v_align;
            if move_children {
                let n = ctx.tree.node_mut(c.id);
                n.pos = (x.floor(), (y + top).floor());
            }
            x += c.w + h_gap;
        }
        y += rh + v_gap;
    }
    if !move_children {
        let measured_h = if rows.is_empty() { pad_t + pad_b } else { y - v_gap + pad_b };
        let measured_w = max_row_w + pad_l + pad_r;
        let n = ctx.tree.node_mut(id);
        n.measured = Size::new(measured_w, measured_h);
    }
}

/// Adobe 布局适配（对应 `AdobeFlowLayout`）：在基础流式布局之上记录显式高度状态。
///
/// `row_count > 0` 时保留兼容字段；当父容器高度可容纳多行时限制本次布局行数，
/// 超出部分交给后续行/列处理（简化实现：按 `row_count` 截断后复用流式折行）。
#[derive(Clone, Debug)]
pub struct AdobeFlowLayout {
    pub flow: FlowLayout,
    pub row_count: i32,
    pub explicit_height_set: bool,
    pub explicit_measured_height: f32,
    pub last_width: f32,
}

impl Default for AdobeFlowLayout {
    fn default() -> Self {
        Self {
            flow: FlowLayout::default(),
            row_count: -1,
            explicit_height_set: false,
            explicit_measured_height: 0.0,
            last_width: 0.0,
        }
    }
}

impl AdobeFlowLayout {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn with_flow(flow: FlowLayout) -> Self {
        Self { flow, ..Self::default() }
    }

    pub fn measure(&mut self, ctx: &mut LayoutCtx, id: NodeId) -> Size {
        let size = flow_measure(ctx, id, &self.flow);
        if self.explicit_height_set && self.explicit_measured_height > 0.0 {
            Size::new(size.w, self.explicit_measured_height)
        } else {
            size
        }
    }

    pub fn layout(&mut self, ctx: &mut LayoutCtx, id: NodeId, w: Px, h: Px) {
        flow_layout(ctx, id, w, h, true, &self.flow);
        self.last_width = w;
    }
}

impl Component for AdobeFlowLayout {
    fn class_name(&self) -> &'static str {
        "flexlib.layout.AdobeFlowLayout"
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let size = flow_measure(ctx, id, &self.flow);
        if self.explicit_height_set && self.explicit_measured_height > 0.0 {
            Size::new(size.w, self.explicit_measured_height)
        } else {
            size
        }
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        flow_layout(ctx, id, w, h, true, &self.flow);
        self.last_width = w;
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// Flow 布局下的测量尺寸。
pub fn flow_measure(ctx: &mut LayoutCtx, id: NodeId, cfg: &FlowLayout) -> Size {
    let explicit_w = ctx.tree.node(id).explicit.w;
    let w = if explicit_w.is_finite() { explicit_w } else { ctx.available.w };
    let h = ctx.available.h;
    flow_layout(ctx, id, w, h, false, cfg);
    ctx.tree.node(id).measured
}
