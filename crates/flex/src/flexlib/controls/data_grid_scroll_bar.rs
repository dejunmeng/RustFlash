//! `flexlib.controls.DataGridScrollBar`：数据表格使用的垂直滚动条。
//!
//! 样式与 DragScrollingCanvas 的覆盖式滚动条一致：6px 圆角轨道和拇指，
//! 不画独立箭头按钮。拇指大小仍由“可见行数 / 总行数”决定，轨道支持翻页、
//! 拇指支持拖动，几何计算同时供 Demo 的指针消息使用。

use crate::core::{
    BuildCtx, Component, Event, EventKind, LayoutCtx, NodeId, Px, Size, StyleValue,
};

/// 与 DragScrollingCanvas 一致的滚动条总宽度（6px 滚条 + 两侧留白）。
pub const DATA_GRID_SCROLL_BAR_WIDTH: Px = 10.0;
/// 与 DragScrollingCanvas 一致的滚条厚度。
pub const DATA_GRID_SCROLL_BAR_THICKNESS: Px = 6.0;
/// 与 DragScrollingCanvas 一致的最小拇指长度。
pub const DATA_GRID_SCROLL_BAR_MIN_THUMB_SIZE: Px = 14.0;
/// 覆盖式滚动条相对控件边缘的留白。
pub const DATA_GRID_SCROLL_BAR_TRACK_INSET: Px = 2.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct DataGridScrollBarGeometry {
    pub track_y: Px,
    pub track_height: Px,
    pub thumb_y: Px,
    pub thumb_height: Px,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DataGridScrollBarClick {
    PageUp,
    PageDown,
    Thumb,
    None,
}

#[derive(Clone, Debug)]
pub struct DataGridScrollBar {
    /// 最大偏移（以行数为单位，通常为 `content_size - viewport_size`）。
    pub maximum: Px,
    pub value: Px,
    /// 内容总行数，用于计算拇指比例。
    pub content_size: Px,
    /// 视口行数。
    pub viewport_size: Px,
    pub min_thumb_size: Px,
    pub clicks: usize,
}

impl DataGridScrollBar {
    pub fn new() -> Self {
        Self {
            maximum: 100.0,
            value: 0.0,
            content_size: 100.0,
            viewport_size: 10.0,
            min_thumb_size: DATA_GRID_SCROLL_BAR_MIN_THUMB_SIZE,
            clicks: 0,
        }
    }

    pub fn with_range(
        mut self,
        maximum: Px,
        value: Px,
        content_size: Px,
        viewport_size: Px,
    ) -> Self {
        self.maximum = maximum.max(0.0);
        self.content_size = content_size.max(0.0);
        self.viewport_size = viewport_size.max(0.0);
        self.set_value(value);
        self
    }

    pub fn set_value(&mut self, value: Px) -> bool {
        let next = if value.is_nan() {
            0.0
        } else {
            value.clamp(0.0, self.maximum)
        };
        if (next - self.value).abs() <= f32::EPSILON {
            return false;
        }
        self.value = next;
        true
    }

    /// 计算当前高度下的轨道和拇指矩形（均为控件局部坐标）。
    /// 与 DragScrollingCanvas 一样，轨道两端不占用箭头按钮的高度。
    pub fn geometry(&self, height: Px) -> DataGridScrollBarGeometry {
        let inset = DATA_GRID_SCROLL_BAR_TRACK_INSET.min((height * 0.5).max(0.0));
        let track_y = inset;
        let track_height = (height - inset * 2.0).max(0.0);
        let content_size = self.content_size.max(self.viewport_size).max(1.0);
        let visible_ratio = (self.viewport_size / content_size).clamp(0.0, 1.0);
        let min_thumb = self.min_thumb_size.max(1.0).min(track_height);
        let thumb_height = if self.maximum <= 0.0 || track_height <= 0.0 {
            track_height
        } else {
            (track_height * visible_ratio).max(min_thumb).min(track_height)
        };
        let travel = (track_height - thumb_height).max(0.0);
        let ratio = if self.maximum > 0.0 {
            (self.value.clamp(0.0, self.maximum) / self.maximum).clamp(0.0, 1.0)
        } else {
            0.0
        };
        DataGridScrollBarGeometry {
            track_y,
            track_height,
            thumb_y: track_y + ratio * travel,
            thumb_height,
        }
    }

    /// 将指针中心换算为滚动偏移；drag 时使用指针 center 而非拇指左上角。
    pub fn value_at_y(&self, y: Px, height: Px) -> Px {
        let geometry = self.geometry(height);
        let travel = (geometry.track_height - geometry.thumb_height).max(0.0);
        if self.maximum <= 0.0 || travel <= 0.0 {
            return 0.0;
        }
        let desired_top = (y - geometry.thumb_height * 0.5)
            .clamp(geometry.track_y, geometry.track_y + travel);
        self.maximum * ((desired_top - geometry.track_y) / travel).clamp(0.0, 1.0)
    }

    pub fn click_at(&self, y: Px, height: Px) -> DataGridScrollBarClick {
        if self.maximum <= 0.0 {
            return DataGridScrollBarClick::None;
        }
        let geometry = self.geometry(height);
        if geometry.track_height <= 0.0
            || y < geometry.track_y
            || y > geometry.track_y + geometry.track_height
        {
            return DataGridScrollBarClick::None;
        }
        if y < geometry.thumb_y {
            DataGridScrollBarClick::PageUp
        } else if y >= geometry.thumb_y + geometry.thumb_height {
            DataGridScrollBarClick::PageDown
        } else {
            DataGridScrollBarClick::Thumb
        }
    }

    fn scroll_by(&mut self, delta: Px) -> bool {
        self.set_value(self.value + delta)
    }
}

impl Default for DataGridScrollBar {
    fn default() -> Self {
        Self::new()
    }
}

impl Component for DataGridScrollBar {
    fn class_name(&self) -> &'static str {
        "flexlib.controls.DataGridScrollBar"
    }

    fn create_children(&mut self, id: NodeId, ctx: &mut BuildCtx) {
        let n = ctx.tree.node_mut(id);
        n.button_mode = true;
        n.mouse_children = false;
    }

    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        Size::new(DATA_GRID_SCROLL_BAR_WIDTH, 100.0)
    }

    fn update_display_list(&mut self, id: NodeId, ctx: &mut LayoutCtx, w: Px, h: Px) {
        let geometry = self.geometry(h);
        let n = ctx.tree.node_mut(id);
        n.actual = Size::new(w, h);
        n.style_overrides.insert("scrollTrackY".into(), StyleValue::Number(geometry.track_y));
        n.style_overrides.insert("scrollTrackH".into(), StyleValue::Number(geometry.track_height));
        n.style_overrides.insert("scrollThumbY".into(), StyleValue::Number(geometry.thumb_y));
        n.style_overrides.insert("scrollThumbH".into(), StyleValue::Number(geometry.thumb_height));
        n.style_overrides.insert("scrollEnabled".into(), StyleValue::Bool(self.maximum > 0.0));
    }

    fn on_event(&mut self, id: NodeId, ctx: &mut BuildCtx, ev: &Event) {
        if ev.kind != EventKind::Click {
            return;
        }
        let height = ctx.tree.node(id).actual.h;
        match self.click_at(ev.local_y, height) {
            DataGridScrollBarClick::PageUp => {
                self.scroll_by(-self.viewport_size);
            }
            DataGridScrollBarClick::PageDown => {
                self.scroll_by(self.viewport_size);
            }
            DataGridScrollBarClick::Thumb => {
                self.set_value(self.value_at_y(ev.local_y, height));
            }
            DataGridScrollBarClick::None => return,
        }
        self.clicks += 1;
        ctx.tree.node_mut(id).dirty.insert(crate::core::DirtyFlags::ALL);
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
    fn geometry_uses_drag_canvas_overlay_metrics() {
        let bar = DataGridScrollBar::new().with_range(100.0, 50.0, 200.0, 20.0);
        let geometry = bar.geometry(116.0);
        assert_eq!(geometry.track_y, 2.0);
        assert_eq!(geometry.track_height, 112.0);
        assert_eq!(geometry.thumb_height, 14.0, "large datasets need a visible minimum thumb");
        assert!((geometry.thumb_y - 51.0).abs() < 0.001);

        let full = DataGridScrollBar::new().with_range(0.0, 0.0, 20.0, 20.0);
        let geometry = full.geometry(116.0);
        assert_eq!(geometry.thumb_height, geometry.track_height);
    }

    #[test]
    fn pointer_regions_and_value_mapping_match_overlay_geometry() {
        let mut bar = DataGridScrollBar::new().with_range(100.0, 0.0, 1000.0, 10.0);
        let geometry = bar.geometry(116.0);
        assert_eq!(bar.click_at(-1.0, 116.0), DataGridScrollBarClick::None);
        assert_eq!(bar.click_at(geometry.thumb_y + 1.0, 116.0), DataGridScrollBarClick::Thumb);
        assert_eq!(bar.click_at(geometry.track_y + geometry.track_height - 1.0, 116.0), DataGridScrollBarClick::PageDown);
        let bottom_thumb_center = geometry.track_y + geometry.track_height
            - geometry.thumb_height * 0.5;
        assert!((bar.value_at_y(bottom_thumb_center, 116.0) - 100.0).abs() < 0.001);
        bar.scroll_by(1.0);
        assert_eq!(bar.value, 1.0);
        bar.scroll_by(-100.0);
        assert_eq!(bar.value, 0.0);
    }
}
