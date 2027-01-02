//! flexlib.controls.sliderClasses.ExtendedSlider：无皮肤的最小可拖动 slider 内核。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size,
};
use crate::flexlib::baseClasses::SliderBase;
use crate::flexlib::controls::sliderClasses::SliderThumb;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum SliderKind {
    Horizontal,
    Vertical,
}

pub struct ExtendedSlider {
    pub base: SliderBase,
    pub kind: SliderKind,
    pub thumb_node: Option<NodeId>,
    pub thumb_size: (Px, Px),
    pub clicks: usize,
    pub drags: usize,
    pub dragging: bool,
    pub tick_ms: u32,
    pub class: &'static str,
    /// 拖动期间锁定滑块区域（Legacy `lockRegionsWhileDragging`）。
    pub lock_regions_while_dragging: bool,
    pub locked: bool,
    /// 拖动时指针相对 thumb 中心的偏移（按下点不在 thumb 中心时避免跳动）。
    pub drag_anchor: Px,
    /// `liveDragging = false` 时的待提交值（抬起才写入）。
    pub pending_value: Option<Px>,
}

impl ExtendedSlider {
    pub fn new(kind: SliderKind, class: &'static str) -> Self {
        let thumb_size = match kind {
            SliderKind::Horizontal => (12.0, 18.0),
            SliderKind::Vertical => (18.0, 12.0),
        };
        Self {
            base: SliderBase::default(),
            kind,
            thumb_node: None,
            thumb_size,
            clicks: 0,
            drags: 0,
            dragging: false,
            tick_ms: 0,
            class,
            lock_regions_while_dragging: false,
            locked: false,
            drag_anchor: 0.0,
            pending_value: None,
        }
    }
    pub fn horizontal() -> Self {
        Self::new(SliderKind::Horizontal, "flexlib.controls.sliderClasses.ExtendedSlider")
    }
    pub fn vertical() -> Self {
        Self::new(SliderKind::Vertical, "flexlib.controls.sliderClasses.ExtendedSlider")
    }
    pub fn is_vertical(&self) -> bool {
        self.kind == SliderKind::Vertical
    }
    pub fn value(&self) -> Px {
        self.base.value
    }
    pub fn range(&self) -> Px {
        self.base.range()
    }
    pub fn set_value(&mut self, v: Px) -> bool {
        self.base.set_value(v)
    }
    pub fn minimum(&self) -> Px {
        self.base.minimum
    }
    pub fn maximum(&self) -> Px {
        self.base.maximum
    }
    /// 轨道长度 = 总长度 - thumb 尺寸。
    pub fn track_len(&self, w: Px, h: Px) -> Px {
        match self.kind {
            SliderKind::Horizontal => (w - self.thumb_size.0).max(0.0),
            SliderKind::Vertical => (h - self.thumb_size.1).max(0.0),
        }
    }
    /// 值对应的 thumb 左上角位置（相对 slider 自身）。
    pub fn thumb_pos(&self, w: Px, h: Px) -> (Px, Px) {
        let tl = self.track_len(w, h);
        let p = self.base.value_to_position(self.base.value, tl);
        match self.kind {
            SliderKind::Horizontal => (p, ((h - self.thumb_size.1) * 0.5).max(0.0)),
            SliderKind::Vertical => (((w - self.thumb_size.0) * 0.5).max(0.0), p),
        }
    }
    pub fn value_to_position(&self, v: Px, track_len: Px) -> Px {
        self.base.value_to_position(v, track_len)
    }
    pub fn position_to_value(&self, pos: Px, track_len: Px) -> Px {
        self.base.position_to_value(pos, track_len)
    }
    /// 本地坐标点击 → 更新 value。
    pub fn click_at_local(&mut self, x: Px, y: Px, w: Px, h: Px) -> Px {
        let tl = self.track_len(w, h);
        let raw = match self.kind {
            SliderKind::Horizontal => x - self.thumb_size.0 * 0.5,
            SliderKind::Vertical => y - self.thumb_size.1 * 0.5,
        };
        let nv = self.base.position_to_value(raw, tl);
        self.base.set_value(nv);
        self.clicks += 1;
        self.base.value
    }
    /// 本地坐标拖动 → 更新 value。
    pub fn drag_to_local(&mut self, x: Px, y: Px, w: Px, h: Px) -> Px {
        self.dragging = true;
        let tl = self.track_len(w, h);
        let raw = match self.kind {
            SliderKind::Horizontal => x - self.thumb_size.0 * 0.5,
            SliderKind::Vertical => y - self.thumb_size.1 * 0.5,
        };
        let nv = self.base.position_to_value(raw, tl);
        self.base.set_value(nv);
        self.drags += 1;
        self.base.value
    }
    /// 增量拖动（像素沿主轴，正方向增大 value）。
    pub fn drag_by(&mut self, delta: Px, w: Px, h: Px) -> Px {
        let tl = self.track_len(w, h);
        let cur = self.base.value_to_position(self.base.value, tl);
        let nv = self.base.position_to_value(cur + delta, tl);
        self.base.set_value(nv);
        self.dragging = true;
        self.drags += 1;
        self.base.value
    }
    pub fn release(&mut self) {
        self.dragging = false;
        self.locked = false;
    }
    /// thumb 命中的局部矩形（本地坐标）。
    pub fn hit_thumb(&self, x: Px, y: Px, w: Px, h: Px) -> bool {
        let (tx, ty) = self.thumb_pos(w, h);
        let (tw, th) = self.thumb_size;
        x >= tx && x < tx + tw && y >= ty && y < ty + th
    }
    /// 本地坐标 → 数值（含拖动时的 grab 偏移）。
    fn pointer_to_value(&self, x: Px, y: Px, w: Px, h: Px) -> Px {
        let tl = self.track_len(w, h);
        let raw = match self.kind {
            SliderKind::Horizontal => x - self.drag_anchor - self.thumb_size.0 * 0.5,
            SliderKind::Vertical => y - self.drag_anchor - self.thumb_size.1 * 0.5,
        };
        self.base.position_to_value(raw, tl)
    }
    /// 按当前指针位置更新值；`live_dragging = false` 时缓存到抬起时生效。
    fn update_value_from_pointer(&mut self, x: Px, y: Px, w: Px, h: Px) -> bool {
        let nv = self.pointer_to_value(x, y, w, h);
        if self.base.live_dragging {
            self.base.set_value(nv)
        } else {
            self.pending_value = Some(nv);
            false
        }
    }
    fn mark_dirty(&self, id: NodeId, ctx: &mut BuildCtx) {
        ctx.tree
            .node_mut(id)
            .dirty
            .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        if let Some(t) = self.thumb_node {
            ctx.tree
                .node_mut(t)
                .dirty
                .insert(crate::core::DirtyFlags::DISPLAY_LIST);
        }
    }
    pub fn begin_drag(&mut self) {
        self.dragging = true;
        self.locked = self.lock_regions_while_dragging;
    }
    /// 拖动期间是否锁定区域（供宿主阻止其他交互）。
    pub fn regions_locked(&self) -> bool {
        self.locked
    }
    /// tick 简化：累计毫秒，返回是否已变化（供宿主重绘判断）。
    pub fn tick(&mut self, dt_ms: u32) -> bool {
        if dt_ms == 0 {
            return false;
        }
        self.tick_ms = self.tick_ms.saturating_add(dt_ms);
        true
    }
    pub fn measure_slider(&self) -> Size {
        let thumb = match self.kind {
            SliderKind::Horizontal => self.thumb_size.0,
            SliderKind::Vertical => self.thumb_size.1,
        };
        self.base.measure_slider(self.is_vertical(), thumb)
    }
    pub fn setup_node(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false; // 命中 slider 自身（thumb 不单独接收）
        let vertical = self.is_vertical();
        let thumb_class = "flexlib.controls.sliderClasses.SliderThumb";
        let thumb = ctx.tree.add_node(thumb_class);
        let thumb_w = if vertical { 18.0 } else { 12.0 };
        let thumb_h = if vertical { 12.0 } else { 18.0 };
        let tn = ctx.tree.node_mut(thumb);
        tn.explicit = Size::new(thumb_w, thumb_h);
        tn.measured = Size::new(thumb_w, thumb_h);
        tn.actual = Size::new(thumb_w, thumb_h);
        tn.button_mode = true;
        tn.mouse_children = false;
        ctx.tree.add_child(id, thumb);
        self.thumb_node = Some(thumb);
        let _ = SliderThumb::horizontal();
    }
    pub fn layout_node(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let (px, py) = self.thumb_pos(w, h);
        if let Some(t) = self.thumb_node {
            let n = ctx.tree.node_mut(t);
            n.pos = (px, py);
        }
        let n = ctx.tree.node_mut(id);
        n.actual = Size::new(w, h);
    }
    pub fn handle_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.base.enabled {
            return;
        }
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        match ev.kind {
            EventKind::MouseDown => {
                if self.hit_thumb(ev.local_x, ev.local_y, w, h) {
                    let (cx, cy) = match self.kind {
                        SliderKind::Horizontal => {
                            let (px, _) = self.thumb_pos(w, h);
                            (px + self.thumb_size.0 * 0.5, 0.0)
                        }
                        SliderKind::Vertical => {
                            let (_, py) = self.thumb_pos(w, h);
                            (0.0, py + self.thumb_size.1 * 0.5)
                        }
                    };
                    self.drag_anchor = match self.kind {
                        SliderKind::Horizontal => ev.local_x - cx,
                        SliderKind::Vertical => ev.local_y - cy,
                    };
                    self.pending_value = None;
                    self.begin_drag();
                    self.clicks += 1;
                } else if self.base.allow_track_click {
                    // 点轨道：thumb 跳到指针位置并继续拖动。
                    self.drag_anchor = 0.0;
                    self.pending_value = None;
                    self.begin_drag();
                    self.clicks += 1;
                    self.update_value_from_pointer(ev.local_x, ev.local_y, w, h);
                }
                self.mark_dirty(id, ctx);
            }
            EventKind::MouseMove => {
                if self.dragging {
                    let changed = self.update_value_from_pointer(ev.local_x, ev.local_y, w, h);
                    if changed || self.base.live_dragging {
                        self.mark_dirty(id, ctx);
                    }
                }
            }
            EventKind::MouseUp => {
                if self.dragging {
                    if let Some(v) = self.pending_value.take() {
                        self.base.set_value(v);
                    }
                    self.drags += 1;
                    self.release();
                    self.mark_dirty(id, ctx);
                }
            }
            EventKind::Click => {
                // 裸 Click（宿主未派发 MouseDown）：按指针位置跳转（trackClick）。
                if self.base.allow_track_click && !self.dragging {
                    self.drag_anchor = 0.0;
                    if self.update_value_from_pointer(ev.local_x, ev.local_y, w, h) {
                        self.clicks += 1;
                    }
                    if let Some(v) = self.pending_value.take() {
                        self.base.set_value(v);
                    }
                    self.mark_dirty(id, ctx);
                }
            }
            _ => {}
        }
    }
}

impl Component for ExtendedSlider {
    fn class_name(&self) -> &'static str {
        self.class
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        self.setup_node(id, ctx);
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_slider()
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        self.layout_node(id, ctx, w, h);
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        self.handle_event(id, ctx, ev);
    }
    fn wants_pointer_events(&self) -> bool {
        true
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
