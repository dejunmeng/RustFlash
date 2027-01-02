//! mx.core.ScrollControlBase：可滚动控件的基类行为（滚动策略、位置、viewMetrics）。
//!
//! 对齐 Flex SDK `ScrollControlBase.as`：
//! - `horizontalScrollPolicy`/`verticalScrollPolicy`：默认 `ScrollPolicy::Off`。
//! - `horizontalScrollPosition`/`verticalScrollPosition`（默认 0，夹紧到 `0..=max*`）。
//! - `maxHorizontalScrollPosition`/`maxVerticalScrollPosition`。
//! - `liveScrolling`（默认 true）、`showScrollTips`（默认 false）。
//! - `viewMetrics()`：边框 + 激活滚动条所占边距（`EdgeMetrics`）。
//! - 滚动条厚度样式 `scrollBarThickness`（默认 16）。

use crate::core::{
    BuildCtx, Component, EdgeMetrics, Event, EventKind, LayoutCtx, NodeId, Px, ScrollPolicy, Size,
};

/// 滚动条厚度（Flex 默认 16）。
pub const SCROLLBAR_THICKNESS: Px = 16.0;

#[derive(Clone, Debug)]
pub struct ScrollControlBase {
    pub horizontal_scroll_policy: ScrollPolicy,
    pub vertical_scroll_policy: ScrollPolicy,
    pub horizontal_scroll_position: Px,
    pub vertical_scroll_position: Px,
    pub max_horizontal_scroll_position: Px,
    pub max_vertical_scroll_position: Px,
    pub live_scrolling: bool,
    pub scroll_bar_thickness: Px,
    /// 内容总尺寸（由子类/调用方设置，用于推导最大值）。
    pub content_size: Size,
    /// 各边边框（`borderMetrics`）。
    pub border: EdgeMetrics,
    pub horizontal_scroll_count: usize,
    pub vertical_scroll_count: usize,
}

impl Default for ScrollControlBase {
    fn default() -> Self {
        Self::new()
    }
}

impl ScrollControlBase {
    pub fn new() -> Self {
        Self {
            horizontal_scroll_policy: ScrollPolicy::Off,
            vertical_scroll_policy: ScrollPolicy::Off,
            horizontal_scroll_position: 0.0,
            vertical_scroll_position: 0.0,
            max_horizontal_scroll_position: 0.0,
            max_vertical_scroll_position: 0.0,
            live_scrolling: true,
            scroll_bar_thickness: SCROLLBAR_THICKNESS,
            content_size: Size::default(),
            border: EdgeMetrics::default(),
            horizontal_scroll_count: 0,
            vertical_scroll_count: 0,
        }
    }
    pub fn with_policies(mut self, h: ScrollPolicy, v: ScrollPolicy) -> Self {
        self.horizontal_scroll_policy = h;
        self.vertical_scroll_policy = v;
        self
    }

    /// 是否需要显示水平滚动条（按策略与内容尺寸）。
    pub fn shows_horizontal_scrollbar(&self, viewport_w: Px) -> bool {
        match self.horizontal_scroll_policy {
            ScrollPolicy::On => true,
            ScrollPolicy::Off => false,
            ScrollPolicy::Auto => self.content_size.w > viewport_w,
        }
    }
    /// 是否需要显示垂直滚动条。
    pub fn shows_vertical_scrollbar(&self, viewport_h: Px) -> bool {
        match self.vertical_scroll_policy {
            ScrollPolicy::On => true,
            ScrollPolicy::Off => false,
            ScrollPolicy::Auto => self.content_size.h > viewport_h,
        }
    }

    /// `viewMetrics`：边框 + 滚动条厚度。
    pub fn view_metrics(&self, viewport_w: Px, viewport_h: Px) -> EdgeMetrics {
        let mut m = self.border;
        if self.shows_vertical_scrollbar(viewport_h) {
            m.right += self.scroll_bar_thickness;
        }
        if self.shows_horizontal_scrollbar(viewport_w) {
            m.bottom += self.scroll_bar_thickness;
        }
        m
    }

    /// 根据视口与内容尺寸更新 `max*ScrollPosition`。
    pub fn update_max_positions(&mut self, viewport_w: Px, viewport_h: Px) {
        let vm = self.view_metrics(viewport_w, viewport_h);
        let content_w = (viewport_w - vm.horizontal()).max(0.0);
        let content_h = (viewport_h - vm.vertical()).max(0.0);
        self.max_horizontal_scroll_position = (self.content_size.w - content_w).max(0.0);
        self.max_vertical_scroll_position = (self.content_size.h - content_h).max(0.0);
        self.horizontal_scroll_position = self
            .horizontal_scroll_position
            .clamp(0.0, self.max_horizontal_scroll_position);
        self.vertical_scroll_position = self
            .vertical_scroll_position
            .clamp(0.0, self.max_vertical_scroll_position);
    }

    /// 设置滚动位置（夹紧到最大值）。
    pub fn set_scroll_position(&mut self, x: Px, y: Px) -> bool {
        let nx = x.clamp(0.0, self.max_horizontal_scroll_position.max(0.0));
        let ny = y.clamp(0.0, self.max_vertical_scroll_position.max(0.0));
        let changed = (nx - self.horizontal_scroll_position).abs() > 1e-6
            || (ny - self.vertical_scroll_position).abs() > 1e-6;
        self.horizontal_scroll_position = nx;
        self.vertical_scroll_position = ny;
        if changed {
            self.vertical_scroll_count += 1;
        }
        changed
    }

    /// 按增量滚动。
    pub fn scroll_by(&mut self, dx: Px, dy: Px) -> bool {
        self.set_scroll_position(
            self.horizontal_scroll_position + dx,
            self.vertical_scroll_position + dy,
        )
    }
}

impl Component for ScrollControlBase {
    fn class_name(&self) -> &'static str {
        "mx.core.ScrollControlBase"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.h_scroll = self.horizontal_scroll_policy;
        n.v_scroll = self.vertical_scroll_policy;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        self.update_max_positions(w, h);
        let n = ctx.tree.node_mut(id);
        n.h_scroll = self.horizontal_scroll_policy;
        n.v_scroll = self.vertical_scroll_policy;
        n.style_overrides.insert(
            "h_scroll_position".to_string(),
            crate::core::StyleValue::Number(self.horizontal_scroll_position),
        );
        n.style_overrides.insert(
            "v_scroll_position".to_string(),
            crate::core::StyleValue::Number(self.vertical_scroll_position),
        );
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::default()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.update_max_positions(w, h);
        // 子级按滚动偏移平移。
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node_mut(c);
            n.pos = (-self.horizontal_scroll_position, -self.vertical_scroll_position);
        }
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Scroll {
            return;
        }
        // Scroll 事件本地坐标作为滚动位移。
        if self.scroll_by(ev.local_x, ev.local_y) {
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

    #[test]
    fn scroll_control_policies_and_clamping() {
        let mut s = ScrollControlBase::new().with_policies(ScrollPolicy::Auto, ScrollPolicy::Auto);
        assert!(!s.shows_horizontal_scrollbar(100.0));
        s.content_size = Size::new(200.0, 300.0);
        assert!(s.shows_horizontal_scrollbar(100.0));
        assert!(s.shows_vertical_scrollbar(100.0));
        let vm = s.view_metrics(100.0, 100.0);
        // 内容视口 = 100-16 = 84；max = 200-84 = 116, 300-84 = 216。
        s.update_max_positions(100.0, 100.0);
        assert_eq!(vm.right, 16.0);
        assert_eq!(vm.bottom, 16.0);
        assert_eq!(s.max_horizontal_scroll_position, 116.0);
        assert_eq!(s.max_vertical_scroll_position, 216.0);
        // 设置越界值被夹紧。
        assert!(s.set_scroll_position(500.0, -20.0));
        assert_eq!(s.horizontal_scroll_position, 116.0);
        assert_eq!(s.vertical_scroll_position, 0.0);
        // 关闭策略 → 无滚动条。
        s.horizontal_scroll_policy = ScrollPolicy::Off;
        assert!(!s.shows_horizontal_scrollbar(100.0));
    }
}
