//! mx.controls.Slider / HSlider / VSlider：标准 Flex 滑块行为。
//!
//! 行为对齐 Flex SDK `mx.controls.Slider`：
//! - 线性映射 `value = minimum + fraction * (maximum - minimum)`。
//! - `snapInterval > 0` 时数值吸附到 `minimum + round((v-min)/snap)*snap`。
//! - `tickInterval > 0` 在轨道上绘制刻度；`labels` 绘制标签。
//! - `allowTrackClick`（默认 true）点击轨道直接跳到对应数值。
//! - `enabled = false` 忽略交互。
//! - 事件：`change`（数值被用户改变）；`thumbPress`/`thumbRelease`/`trackClick` 以计数体现。

use crate::core::{
    BuildCtx, Component, DrawOp, DrawScene, Event, EventKind, LayoutCtx, NodeId, Px,
    SimpleFontMetrics, Size, TextMeasurer,
};

/// 滑块轨道端点留白（thumb 半径）。
pub const THUMB_SIZE: Px = 12.0;

#[derive(Clone, Debug)]
pub struct Slider {
    pub vertical: bool,
    pub minimum: Px,
    pub maximum: Px,
    pub value: Px,
    /// 0 表示不吸附。
    pub snap_interval: Px,
    /// 0 表示不绘制刻度。
    pub tick_interval: Px,
    pub labels: Vec<String>,
    pub allow_track_click: bool,
    pub live_dragging: bool,
    pub enabled: bool,
    pub font_size: Px,
    /// `mx.controls.Slider`（基类）时的类名覆盖；子类为 None 时按 vertical 决定。
    pub class_override: Option<&'static str>,
    // 运行时状态
    pub clicks: usize,
    pub changes: usize,
    pub thumb_presses: usize,
    pub thumb_releases: usize,
    pub track_clicks: usize,
    pub dragging: bool,
}

impl Default for Slider {
    fn default() -> Self {
        Self::new(false)
    }
}

impl Slider {
    pub fn new(vertical: bool) -> Self {
        Self {
            vertical,
            minimum: 0.0,
            maximum: 10.0,
            value: 0.0,
            snap_interval: 0.0,
            tick_interval: 0.0,
            labels: Vec::new(),
            allow_track_click: true,
            live_dragging: false,
            enabled: true,
            font_size: 10.0,
            class_override: None,
            clicks: 0,
            changes: 0,
            thumb_presses: 0,
            thumb_releases: 0,
            track_clicks: 0,
            dragging: false,
        }
    }
    pub fn h() -> Self {
        Self::new(false)
    }
    pub fn v() -> Self {
        Self::new(true)
    }
    /// 基类 `mx.controls.Slider`。
    pub fn base(vertical: bool) -> Self {
        let mut s = Self::new(vertical);
        s.class_override = Some("mx.controls.Slider");
        s
    }
    pub fn with_range(mut self, minimum: Px, maximum: Px) -> Self {
        self.minimum = minimum;
        self.maximum = maximum;
        self.value = self.value.clamp(minimum, maximum);
        self
    }
    pub fn with_value(mut self, value: Px) -> Self {
        self.value = self.snap(value);
        self
    }
    pub fn with_snap_interval(mut self, step: Px) -> Self {
        self.snap_interval = step;
        self
    }
    pub fn with_tick_interval(mut self, step: Px) -> Self {
        self.tick_interval = step;
        self
    }
    pub fn with_labels(mut self, labels: Vec<String>) -> Self {
        self.labels = labels;
        self
    }

    /// 数值范围（`maximum - minimum`）。
    pub fn span(&self) -> Px {
        self.maximum - self.minimum
    }

    /// 当前值对应的归一化位置 `[0, 1]`。
    pub fn fraction(&self) -> Px {
        let span = self.span();
        if span.abs() < f32::EPSILON {
            0.0
        } else {
            ((self.value - self.minimum) / span).clamp(0.0, 1.0)
        }
    }

    /// 按 `snapInterval` 吸附并夹紧到 `[minimum, maximum]`。
    pub fn snap(&self, v: Px) -> Px {
        let mut v = v.clamp(self.minimum.min(self.maximum), self.maximum.max(self.minimum));
        if self.snap_interval > 0.0 {
            let step = self.snap_interval;
            let steps = ((v - self.minimum) / step).round();
            v = self.minimum + steps * step;
            // 避免浮点误差越过边界。
            v = v.clamp(self.minimum.min(self.maximum), self.maximum.max(self.minimum));
        }
        v
    }

    /// 轨道长度与起点（沿滚动轴，已扣除 thumb 半径）。
    pub fn track_bounds(&self, w: Px, h: Px) -> (Px, Px) {
        let margin = THUMB_SIZE * 0.5;
        if self.vertical {
            (margin, (h - THUMB_SIZE).max(0.0))
        } else {
            (margin, (w - THUMB_SIZE).max(0.0))
        }
    }

    /// 本地坐标 → 数值。
    pub fn value_from_local(&self, local_x: Px, local_y: Px, w: Px, h: Px) -> Px {
        let (start, len) = self.track_bounds(w, h);
        let fraction = if len <= 0.0 {
            0.0
        } else if self.vertical {
            // 垂直滑块：底部为最小值。
            ((h - THUMB_SIZE * 0.5 - local_y) / len).clamp(0.0, 1.0)
        } else {
            ((local_x - start) / len).clamp(0.0, 1.0)
        };
        self.snap(self.minimum + fraction * self.span())
    }

    /// thumb 中心位置（本地坐标）。
    pub fn thumb_center(&self, w: Px, h: Px) -> (Px, Px) {
        let (start, len) = self.track_bounds(w, h);
        let f = self.fraction();
        if self.vertical {
            (w * 0.5, h - THUMB_SIZE * 0.5 - f * len)
        } else {
            (start + f * len, h * 0.5)
        }
    }

    /// thumb 矩形。
    pub fn thumb_rect(&self, w: Px, h: Px) -> (Px, Px, Px, Px) {
        let (cx, cy) = self.thumb_center(w, h);
        (
            cx - THUMB_SIZE * 0.5,
            cy - THUMB_SIZE * 0.5,
            THUMB_SIZE,
            THUMB_SIZE,
        )
    }

    pub fn hit_thumb(&self, local_x: Px, local_y: Px, w: Px, h: Px) -> bool {
        let (x, y, tw, th) = self.thumb_rect(w, h);
        local_x >= x && local_x < x + tw && local_y >= y && local_y < y + th
    }

    /// 由用户交互设置数值；返回是否发生变化。
    pub fn set_value_from_user(&mut self, v: Px) -> bool {
        let next = self.snap(v);
        if (next - self.value).abs() > 1e-6 {
            self.value = next;
            self.changes += 1;
            true
        } else {
            false
        }
    }

    pub fn class_name_of(&self) -> &'static str {
        if let Some(c) = self.class_override {
            return c;
        }
        if self.vertical {
            "mx.controls.VSlider"
        } else {
            "mx.controls.HSlider"
        }
    }

    fn build_draw(&self, w: Px, h: Px) -> DrawScene {
        let mut ops: Vec<DrawOp> = Vec::new();
        let (start, len) = self.track_bounds(w, h);
        let tick_color = 0xFF9A9A9A;
        let track_color = 0xFFC8C8C8;
        let fill_color = 0xFF4A90D9;
        let thumb_fill = if self.dragging { 0xFF2F6FB0 } else { 0xFF5AA0E6 };
        let thumb_border = 0xFF2B5C92;

        if self.vertical {
            let cx = w * 0.5;
            ops.push(DrawOp::Line {
                x1: cx,
                y1: h - THUMB_SIZE * 0.5,
                x2: cx,
                y2: THUMB_SIZE * 0.5,
                width: 4.0,
                color: track_color,
            });
            let (tx, ty) = self.thumb_center(w, h);
            ops.push(DrawOp::Line {
                x1: cx,
                y1: h - THUMB_SIZE * 0.5,
                x2: cx,
                y2: ty,
                width: 4.0,
                color: fill_color,
            });
            // 刻度
            if self.tick_interval > 0.0 {
                let mut v = self.minimum;
                while v <= self.maximum + 1e-4 {
                    let f = if self.span().abs() < f32::EPSILON {
                        0.0
                    } else {
                        (v - self.minimum) / self.span()
                    };
                    let y = h - THUMB_SIZE * 0.5 - f.clamp(0.0, 1.0) * len;
                    ops.push(DrawOp::Line {
                        x1: cx - 4.0,
                        y1: y,
                        x2: cx + 4.0,
                        y2: y,
                        width: 1.0,
                        color: tick_color,
                    });
                    v += self.tick_interval;
                }
            }
            let (rx, ry, rw, rh) = self.thumb_rect(w, h);
            ops.push(DrawOp::RoundRect {
                x: rx,
                y: ry,
                w: rw,
                h: rh,
                radius: 3.0,
                fill: Some(thumb_fill),
                border: Some((thumb_border, 1.0)),
            });
            let _ = tx;
        } else {
            let cy = h * 0.5;
            ops.push(DrawOp::Line {
                x1: THUMB_SIZE * 0.5,
                y1: cy,
                x2: w - THUMB_SIZE * 0.5,
                y2: cy,
                width: 4.0,
                color: track_color,
            });
            let (tx, _ty) = self.thumb_center(w, h);
            ops.push(DrawOp::Line {
                x1: THUMB_SIZE * 0.5,
                y1: cy,
                x2: tx,
                y2: cy,
                width: 4.0,
                color: fill_color,
            });
            if self.tick_interval > 0.0 {
                let mut v = self.minimum;
                while v <= self.maximum + 1e-4 {
                    let f = if self.span().abs() < f32::EPSILON {
                        0.0
                    } else {
                        (v - self.minimum) / self.span()
                    };
                    let x = start + f.clamp(0.0, 1.0) * len;
                    ops.push(DrawOp::Line {
                        x1: x,
                        y1: cy - 4.0,
                        x2: x,
                        y2: cy + 4.0,
                        width: 1.0,
                        color: tick_color,
                    });
                    v += self.tick_interval;
                }
            }
            let (rx, ry, rw, rh) = self.thumb_rect(w, h);
            ops.push(DrawOp::RoundRect {
                x: rx,
                y: ry,
                w: rw,
                h: rh,
                radius: 3.0,
                fill: Some(thumb_fill),
                border: Some((thumb_border, 1.0)),
            });
        }
        // 标签
        if !self.labels.is_empty() && !self.vertical {
            let n = self.labels.len();
            let step = if n > 1 { len / (n - 1) as Px } else { 0.0 };
            for (i, label) in self.labels.iter().enumerate() {
                let x = if n > 1 {
                    start + step * i as Px
                } else {
                    start + len * 0.5
                };
                let m = SimpleFontMetrics.measure(label, self.font_size);
                ops.push(DrawOp::Text {
                    pivot_x: 0.0,
                    pivot_y: 0.0,
                    offset_x: x - m.w * 0.5,
                    offset_y: h - m.h,
                    text: label.clone(),
                    w: m.w + 2.0,
                    h: m.h,
                    size: self.font_size,
                    color: 0xFF333333,
                    angle_deg: 0.0,
                });
            }
        }
        DrawScene::new(ops)
    }
}

impl Component for Slider {
    fn class_name(&self) -> &'static str {
        self.class_name_of()
    }
    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }
    fn commit_properties(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.text = format!("{}", self.value);
        n.selected = self.dragging;
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        let label_h = if self.labels.is_empty() || self.vertical {
            0.0
        } else {
            SimpleFontMetrics
                .measure(self.labels.first().map(|s| s.as_str()).unwrap_or(""), self.font_size)
                .h
        };
        if self.vertical {
            Size::new(THUMB_SIZE.max(14.0), (100.0 + label_h).max(THUMB_SIZE))
        } else {
            Size::new(100.0, (THUMB_SIZE + label_h).max(14.0))
        }
    }
    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let scene = self.build_draw(w, h);
        let n = ctx.tree.node_mut(id);
        n.custom_draw = Some(scene);
        n.background_color = None;
    }
    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if !self.enabled {
            return;
        }
        let (w, h) = {
            let n = ctx.tree.node(id);
            (n.actual.w, n.actual.h)
        };
        match ev.kind {
            EventKind::MouseDown => {
                if self.hit_thumb(ev.local_x, ev.local_y, w, h) {
                    self.thumb_presses += 1;
                    self.dragging = true;
                    self.clicks += 1;
                } else if self.allow_track_click {
                    self.track_clicks += 1;
                    self.clicks += 1;
                    self.dragging = true;
                    let v = self.value_from_local(ev.local_x, ev.local_y, w, h);
                    self.set_value_from_user(v);
                }
                ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
            }
            EventKind::MouseMove => {
                if self.dragging && self.live_dragging {
                    let v = self.value_from_local(ev.local_x, ev.local_y, w, h);
                    if self.set_value_from_user(v) {
                        ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
                    }
                }
            }
            EventKind::MouseUp => {
                if self.dragging {
                    self.dragging = false;
                    self.thumb_releases += 1;
                    ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
                }
            }
            EventKind::Click => {
                self.clicks += 1;
                if self.allow_track_click {
                    if self.hit_thumb(ev.local_x, ev.local_y, w, h) {
                        self.thumb_presses += 1;
                    } else {
                        self.track_clicks += 1;
                        let v = self.value_from_local(ev.local_x, ev.local_y, w, h);
                        self.set_value_from_user(v);
                    }
                } else if self.hit_thumb(ev.local_x, ev.local_y, w, h) {
                    self.thumb_presses += 1;
                }
                ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
            }
            EventKind::Change | EventKind::PropertyChange => {
                let v = self.value_from_local(ev.local_x, ev.local_y, w, h);
                self.set_value_from_user(v);
                ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::DISPLAY_LIST);
            }
            _ => {}
        }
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

/// `mx.controls.HSlider`：水平滑块。
pub type HSlider = Slider;
/// `mx.controls.VSlider`：垂直滑块。
pub type VSlider = Slider;

#[cfg(test)]
mod tests {
    use super::*;
    use crate::core::UiRoot;

    #[test]
    fn slider_value_tracks_clicks() {
        let mut root = UiRoot::new(200.0, 100.0);
        let id = root.mount(Some(Box::new(Slider::h().with_range(0.0, 100.0))), None);
        root.tree.node_mut(id).explicit = Size::new(100.0, 14.0);
        root.validate();
        // 轨道 [6, 94]，中点 50 → 50。
        root.pointer_up(50.0, 7.0);
        let s = root
            .component(id)
            .and_then(|c| c.as_any())
            .and_then(|a| a.downcast_ref::<Slider>())
            .unwrap();
        assert!((s.value - 50.0).abs() < 5.0, "value={}", s.value);
        assert!(s.track_clicks >= 1);
    }

    #[test]
    fn slider_snaps_to_interval() {
        let s = Slider::h().with_range(0.0, 10.0).with_snap_interval(2.0);
        assert_eq!(s.snap(3.2), 4.0);
        assert_eq!(s.snap(2.6), 2.0);
        assert_eq!(s.snap(99.0), 10.0);
        assert_eq!(s.snap(-5.0), 0.0);
    }

    #[test]
    fn vertical_slider_is_bottom_to_top() {
        let s = Slider::v().with_range(0.0, 10.0);
        // 高度 100，底端 → 0；顶端 → 10。
        let lo = s.value_from_local(6.0, 94.0, 12.0, 100.0);
        let hi = s.value_from_local(6.0, 6.0, 12.0, 100.0);
        assert!(lo < 0.5, "lo={lo}");
        assert!(hi > 9.5, "hi={hi}");
    }
}
