//! flexlib.controls.{DragScrollingCanvas, ButtonScrollingCanvas}：滚动画布最小实现。

use crate::core::{BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size};

/// 画布滚动状态：内容宽高、视口尺寸、偏移与滚动步长。
#[derive(Clone, Debug)]
pub struct ScrollCanvasState {
    pub content_width: Px,
    pub content_height: Px,
    pub viewport_width: Px,
    pub viewport_height: Px,
    pub offset_x: Px,
    pub offset_y: Px,
    pub scroll_step: Px,
    pub clicks: usize,
    pub scroll_count: usize,
}

impl Default for ScrollCanvasState {
    fn default() -> Self {
        Self {
            content_width: 0.0,
            content_height: 0.0,
            viewport_width: 0.0,
            viewport_height: 0.0,
            offset_x: 0.0,
            offset_y: 0.0,
            scroll_step: 20.0,
            clicks: 0,
            scroll_count: 0,
        }
    }
}

impl ScrollCanvasState {
    pub fn max_offset_x(&self) -> Px {
        (self.content_width - self.viewport_width).max(0.0)
    }
    pub fn max_offset_y(&self) -> Px {
        (self.content_height - self.viewport_height).max(0.0)
    }
    /// 按增量滚动（自动夹紧到内容范围），返回是否实际移动。
    pub fn scroll_by(&mut self, dx: Px, dy: Px) -> bool {
        let nx = (self.offset_x + dx).clamp(0.0, self.max_offset_x());
        let ny = (self.offset_y + dy).clamp(0.0, self.max_offset_y());
        let moved = (nx - self.offset_x).abs() > f32::EPSILON
            || (ny - self.offset_y).abs() > f32::EPSILON;
        self.offset_x = nx;
        self.offset_y = ny;
        if moved {
            self.scroll_count += 1;
        }
        moved
    }
    pub fn scroll_to(&mut self, x: Px, y: Px) -> bool {
        let nx = x.clamp(0.0, self.max_offset_x());
        let ny = y.clamp(0.0, self.max_offset_y());
        let moved = (nx - self.offset_x).abs() > f32::EPSILON
            || (ny - self.offset_y).abs() > f32::EPSILON;
        self.offset_x = nx;
        self.offset_y = ny;
        if moved {
            self.scroll_count += 1;
        }
        moved
    }
    pub fn measure_canvas(&self) -> Size {
        Size::new(
            self.content_width.max(80.0),
            self.content_height.max(40.0),
        )
    }
    pub fn setup_node(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = true;
    }
    pub fn layout_canvas(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.viewport_width = w;
        self.viewport_height = h;
        // 夹紧偏移，再平移子节点
        self.offset_x = self.offset_x.clamp(0.0, self.max_offset_x());
        self.offset_y = self.offset_y.clamp(0.0, self.max_offset_y());
        let ox = self.offset_x;
        let oy = self.offset_y;
        for c in ctx.tree.node(id).children.clone() {
            let n = ctx.tree.node_mut(c);
            n.pos = (-ox, -oy);
        }
        let n = ctx.tree.node_mut(id);
        n.actual = Size::new(w, h);
        n.style_overrides.insert("scrollX".into(), crate::core::StyleValue::Number(self.offset_x));
        n.style_overrides.insert("scrollY".into(), crate::core::StyleValue::Number(self.offset_y));
        n.style_overrides.insert("contentW".into(), crate::core::StyleValue::Number(self.content_width.max(self.viewport_width + 1.0)));
        n.style_overrides.insert("contentH".into(), crate::core::StyleValue::Number(self.content_height.max(self.viewport_height + 1.0)));
    }
    pub fn click_step(&mut self, w: Px, h: Px) {
        self.viewport_width = w;
        self.viewport_height = h;
        // 点击向右推进一个步长，超出则回到 0
        if self.max_offset_x() > 0.0 {
            let mut nx = self.offset_x + self.scroll_step;
            if nx > self.max_offset_x() {
                nx = 0.0;
            }
            self.offset_x = nx;
            self.scroll_count += 1;
        } else if self.max_offset_y() > 0.0 {
            let mut ny = self.offset_y + self.scroll_step;
            if ny > self.max_offset_y() {
                ny = 0.0;
            }
            self.offset_y = ny;
            self.scroll_count += 1;
        }
    }
}

pub struct DragScrollingCanvas {
    pub state: ScrollCanvasState,
}

impl DragScrollingCanvas {
    pub fn new() -> Self {
        Self { state: ScrollCanvasState::default() }
    }
    pub fn with_content(mut self, w: Px, h: Px) -> Self {
        self.state.content_width = w;
        self.state.content_height = h;
        self
    }
    pub fn scroll_by(&mut self, dx: Px, dy: Px) -> bool {
        self.state.scroll_by(dx, dy)
    }
    pub fn offset(&self) -> (Px, Px) {
        (self.state.offset_x, self.state.offset_y)
    }
    pub fn clicks(&self) -> usize {
        self.state.clicks
    }
}

impl Default for DragScrollingCanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for DragScrollingCanvas {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.DragScrollingCanvas"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.state.setup_node(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.state.measure_canvas()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.state.layout_canvas(id, ctx, w, h);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.state.clicks += 1;
            let (w, h) = {
                let n = ctx.tree.node(id);
                (n.actual.w, n.actual.h)
            };
            self.state.click_step(w, h);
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

pub struct ButtonScrollingCanvas {
    pub state: ScrollCanvasState,
    pub button_clicks: usize,
    pub scroll_speed: Px,
    pub scroll_jump: Px,
    pub button_width: Px,
    pub children: Vec<String>,
    pub start_scroll_event: String,
    pub stop_scroll_event: String,
}

impl ButtonScrollingCanvas {
    pub const DEFAULT_BUTTON_WIDTH: Px = 50.0;

    pub fn new() -> Self {
        Self {
            state: ScrollCanvasState::default(),
            button_clicks: 0,
            scroll_speed: 10.0,
            scroll_jump: 10.0,
            button_width: Self::DEFAULT_BUTTON_WIDTH,
            children: Vec::new(),
            start_scroll_event: "startScrolling".to_string(),
            stop_scroll_event: "stopScrolling".to_string(),
        }
    }
    pub fn with_content(mut self, w: Px, h: Px) -> Self {
        self.state.content_width = w;
        self.state.content_height = h;
        self
    }
    pub fn initialize(&mut self) {
        self.state.scroll_step = self.scroll_jump;
    }
    pub fn add_child(&mut self, child: impl Into<String>) -> usize {
        self.children.push(child.into());
        self.children.len() - 1
    }
    pub fn add_child_at(&mut self, child: impl Into<String>, index: usize) {
        let index = index.min(self.children.len());
        self.children.insert(index, child.into());
    }
    pub fn get_child_at(&self, index: usize) -> Option<&str> {
        self.children.get(index).map(|s| s.as_str())
    }
    pub fn get_child_by_name(&self, name: &str) -> Option<usize> {
        self.children.iter().position(|c| c == name)
    }
    pub fn get_child_index(&self, name: &str) -> Option<usize> {
        self.get_child_by_name(name)
    }
    pub fn get_children(&self) -> &[String] {
        &self.children
    }
    pub fn horizontal_scroll_position(&self) -> Px {
        self.state.offset_x
    }
    pub fn set_horizontal_scroll_position(&mut self, v: Px) {
        self.state.offset_x = v.clamp(0.0, self.state.max_offset_x());
    }
    pub fn vertical_scroll_position(&self) -> Px {
        self.state.offset_y
    }
    pub fn set_vertical_scroll_position(&mut self, v: Px) {
        self.state.offset_y = v.clamp(0.0, self.state.max_offset_y());
    }
    pub fn max_horizontal_scroll_position(&self) -> Px {
        self.state.max_offset_x()
    }
    pub fn max_vertical_scroll_position(&self) -> Px {
        self.state.max_offset_y()
    }
    pub fn scroll_by(&mut self, dx: Px, dy: Px) -> bool {
        self.state.scroll_by(dx, dy)
    }
    pub fn offset(&self) -> (Px, Px) {
        (self.state.offset_x, self.state.offset_y)
    }
    pub fn clicks(&self) -> usize {
        self.state.clicks
    }
}

impl Default for ButtonScrollingCanvas {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for ButtonScrollingCanvas {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.ButtonScrollingCanvas"
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.state.setup_node(id, ctx);
        ctx.tree.node_mut(id).style_overrides.insert("scrollButtons".into(), crate::core::StyleValue::Bool(true));
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.state.measure_canvas()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.state.layout_canvas(id, ctx, w, h);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind == EventKind::Click {
            self.state.clicks += 1;
            self.button_clicks += 1;
            let (w, h) = {
                let n = ctx.tree.node(id);
                (n.actual.w, n.actual.h)
            };
            self.state.click_step(w, h);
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
