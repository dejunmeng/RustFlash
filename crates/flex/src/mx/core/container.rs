//! mx.core.Container：子节点管理 + 盒式布局（vertical/horizontal）。

use super::uicomponent::{style_f32, UIComponent};
use crate::mx::states::{State, StateHost, Transition};
use crate::core::{
    BoxDirection, BuildCtx, Component, EdgeMetrics, HAlign, LayoutCtx, NodeId, Size, Tree, VAlign,
};

pub struct Container {
    pub direction: BoxDirection,
    pub h_gap: Option<f32>,
    pub v_gap: Option<f32>,
    pub h_align: HAlign,
    pub v_align: VAlign,
    pub class_name: &'static str,
    /// 状态集与当前状态（`mx.states.*`）。
    pub states: StateHost,
}

impl Container {
    pub fn new(direction: BoxDirection, class_name: &'static str) -> Self {
        Self {
            direction,
            h_gap: None,
            v_gap: None,
            h_align: HAlign::Left,
            v_align: VAlign::Top,
            class_name,
            states: StateHost::new(),
        }
    }
    pub fn with_state(mut self, s: State) -> Self {
        self.states = self.states.with_state(s);
        self
    }
    pub fn with_transition(mut self, t: Transition) -> Self {
        self.states = self.states.with_transition(t);
        self
    }
    /// 请求切换当前状态（下一次 `commitProperties` 生效）。
    pub fn set_state(&mut self, name: &str) -> bool {
        self.states.set_state(name)
    }
    pub fn current_state(&self) -> &str {
        self.states.current()
    }
}

pub fn gaps(tree: &Tree, id: NodeId, styles: &crate::core::StyleManager) -> (f32, f32) {
    (
        style_f32(tree, id, styles, "horizontalGap", 8.0),
        style_f32(tree, id, styles, "verticalGap", 6.0),
    )
}

pub fn padding_of_node(tree: &Tree, id: NodeId, styles: &crate::core::StyleManager) -> EdgeMetrics {
    super::uicomponent::padding(tree, id, styles)
}

/// 容器测量：主轴累加子节点尺寸 + gap，交叉轴取最大；加 padding。
pub fn box_measure(
    ctx: &mut LayoutCtx,
    id: NodeId,
    direction: BoxDirection,
    h_gap: f32,
    v_gap: f32,
) -> Size {
    let pad = super::uicomponent::padding(ctx.tree, id, ctx.styles);
    let children: Vec<NodeId> = ctx.tree.node(id).children.clone();
    let mut main = 0.0f32;
    let mut cross = 0.0f32;
    let mut count = 0usize;
    for c in children {
        let n = ctx.tree.node(c);
        if !n.visible || !n.include_in_layout {
            continue;
        }
        let s = n.actual;
        // 测量阶段优先使用显式/已测尺寸
        let w = if s.w > 0.0 { s.w } else { n.explicit_or_measured().w };
        let h = if s.h > 0.0 { s.h } else { n.explicit_or_measured().h };
        match direction {
            BoxDirection::Vertical => {
                main += h;
                cross = cross.max(w);
            }
            BoxDirection::Horizontal => {
                main += w;
                cross = cross.max(h);
            }
        }
        count += 1;
    }
    if count > 1 {
        match direction {
            BoxDirection::Vertical => main += v_gap * (count - 1) as f32,
            BoxDirection::Horizontal => main += h_gap * (count - 1) as f32,
        }
    }
    match direction {
        BoxDirection::Vertical => Size::new(cross + pad.horizontal(), main + pad.vertical()),
        BoxDirection::Horizontal => Size::new(main + pad.horizontal(), cross + pad.vertical()),
    }
}

/// 容器布局：设置子节点实际尺寸（处理 percent）与位置，支持对齐。
pub fn box_layout(
    ctx: &mut LayoutCtx,
    id: NodeId,
    w: f32,
    h: f32,
    direction: BoxDirection,
    h_gap: f32,
    v_gap: f32,
    h_align: HAlign,
    v_align: VAlign,
) {
    let pad = super::uicomponent::padding(ctx.tree, id, ctx.styles);
    let inner_w = (w - pad.horizontal()).max(0.0);
    let inner_h = (h - pad.vertical()).max(0.0);
    let children: Vec<NodeId> = ctx.tree.node(id).children.clone();

    // 主轴总长度，用于 Vertical 的 v_align / Horizontal 的 h_align。
    let mut total_main = 0.0f32;
    let mut total_count = 0usize;
    for &c in &children {
        let n = ctx.tree.node(c);
        if !n.visible || !n.include_in_layout {
            continue;
        }
        total_main += match direction {
            BoxDirection::Vertical => n.actual.h,
            BoxDirection::Horizontal => n.actual.w,
        };
        total_count += 1;
    }
    if total_count > 1 {
        total_main += match direction {
            BoxDirection::Vertical => v_gap,
            BoxDirection::Horizontal => h_gap,
        } * (total_count - 1) as f32;
    }

    // 先按主轴方向排布
    let mut cursor = match direction {
        BoxDirection::Vertical => pad.top + (inner_h - total_main).max(0.0) * v_align.factor(),
        BoxDirection::Horizontal => pad.left + (inner_w - total_main).max(0.0) * h_align.factor(),
    };
    let mut first = true;
    for c in children {
        let (visible, include, pct_w, pct_h, cur_sz) = {
            let n = ctx.tree.node(c);
            (n.visible, n.include_in_layout, n.percent.w, n.percent.h, n.actual)
        };
        if !include {
            continue;
        }
        if !visible {
            continue;
        }
        // percent 尺寸：按父容器可用区域换算，并遵守 min/max 约束
        if pct_w.is_finite() || pct_h.is_finite() {
            let n = ctx.tree.node_mut(c);
            if pct_w.is_finite() {
                let mut w = inner_w * (pct_w / 100.0);
                if n.min_size.w.is_finite() {
                    w = w.max(n.min_size.w);
                }
                if n.max_size.w.is_finite() {
                    w = w.min(n.max_size.w);
                }
                n.actual.w = w.max(0.0);
            }
            if pct_h.is_finite() {
                let mut h = inner_h * (pct_h / 100.0);
                if n.min_size.h.is_finite() {
                    h = h.max(n.min_size.h);
                }
                if n.max_size.h.is_finite() {
                    h = h.min(n.max_size.h);
                }
                n.actual.h = h.max(0.0);
            }
        }
        let sz = ctx.tree.node(c).actual;
        if !first {
            match direction {
                BoxDirection::Vertical => cursor += v_gap,
                BoxDirection::Horizontal => cursor += h_gap,
            }
        }
        first = false;
        match direction {
            BoxDirection::Vertical => {
                let x = pad.left + (inner_w - sz.w).max(0.0) * h_align.factor();
                let y = cursor;
                let n = ctx.tree.node_mut(c);
                n.pos = (x, y);
                cursor += sz.h;
            }
            BoxDirection::Horizontal => {
                let y = pad.top + (inner_h - sz.h).max(0.0) * v_align.factor();
                let x = cursor;
                let n = ctx.tree.node_mut(c);
                n.pos = (x, y);
                cursor += sz.w;
            }
        }
        let _ = cur_sz;
    }
}

impl Component for Container {
    fn class_name(&self) -> &'static str {
        self.class_name
    }
    fn post_validate(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.states.commit(ctx.tree, id, ctx.events);
    }
    fn measure(&mut self, id: NodeId, ctx: &mut LayoutCtx) -> Size {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_measure(ctx, id, self.direction, self.h_gap.unwrap_or(hg), self.v_gap.unwrap_or(vg))
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: f32, h: f32) {
        let (hg, vg) = gaps(ctx.tree, id, ctx.styles);
        box_layout(
            ctx,
            id,
            w,
            h,
            self.direction,
            self.h_gap.unwrap_or(hg),
            self.v_gap.unwrap_or(vg),
            self.h_align,
            self.v_align,
        );
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}

/// 便于其它模块复用 UIComponent 占位类型的方法。
pub fn ui_component_type(_u: &UIComponent) -> &'static str {
    "mx.core.UIComponent"
}
