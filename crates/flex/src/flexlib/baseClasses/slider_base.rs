//! flexlib.baseClasses.SliderBase：minimum/maximum/value 与值↔位置映射（无皮肤依赖）。

use crate::core::{Component, LayoutCtx, NodeId, Px, Size};

pub const DEFAULT_THUMB_SIZE: Px = 12.0;

#[derive(Clone, Debug)]
pub struct SliderBase {
    pub minimum: Px,
    pub maximum: Px,
    pub value: Px,
    pub snap_interval: Px,
    pub live_dragging: bool,
    pub enabled: bool,
    /// 多滑块的值列表（Legacy `values`）；单滑块时与 `value` 同步。
    pub values: Vec<Px>,
    pub labels: Vec<String>,
    pub tick_interval: Px,
    pub tick_values: Vec<Px>,
    pub direction: String,
    pub allow_thumb_overlap: bool,
    pub allow_track_click: bool,
    pub show_data_tip: bool,
    pub data_tip_format_function: Option<String>,
    pub slider_thumb_class: Option<String>,
    pub slider_data_tip_class: Option<String>,
}

impl SliderBase {
    pub fn new(minimum: Px, maximum: Px, value: Px) -> Self {
        let mut s = Self {
            minimum,
            maximum,
            value,
            snap_interval: 0.0,
            live_dragging: true,
            enabled: true,
            values: Vec::new(),
            labels: Vec::new(),
            tick_interval: 0.0,
            tick_values: Vec::new(),
            direction: "horizontal".to_string(),
            allow_thumb_overlap: false,
            allow_track_click: true,
            show_data_tip: true,
            data_tip_format_function: None,
            slider_thumb_class: None,
            slider_data_tip_class: None,
        };
        s.value = s.clamp(value);
        s.values = vec![s.value];
        s
    }

    pub fn thumb_count(&self) -> usize {
        self.values.len().max(1)
    }

    pub fn set_thumb_count(&mut self, count: usize) {
        let count = count.max(1);
        self.values.resize_with(count, || self.value);
        self.value = self.values[0];
    }

    pub fn get_thumb_at(&self, index: usize) -> Option<Px> {
        self.values.get(index).copied()
    }

    pub fn set_thumb_value_at(&mut self, index: usize, value: Px) -> bool {
        if index >= self.values.len() {
            return false;
        }
        let nv = self.clamp(value);
        if (nv - self.values[index]).abs() <= f32::EPSILON {
            return false;
        }
        self.values[index] = nv;
        if index == 0 {
            self.value = nv;
        }
        true
    }

    pub fn set_values(&mut self, values: Vec<Px>) {
        if values.is_empty() {
            return;
        }
        self.values = values.iter().map(|&v| self.clamp(v)).collect();
        self.value = self.values[0];
    }
    pub fn range(&self) -> Px {
        (self.maximum - self.minimum).max(0.0)
    }
    pub fn clamp(&self, v: Px) -> Px {
        if v.is_nan() {
            return self.minimum;
        }
        v.max(self.minimum).min(self.maximum.max(self.minimum))
    }
    /// 设置 value（夹紧 + 可选 snap），返回是否发生变化。
    pub fn set_value(&mut self, v: Px) -> bool {
        let mut nv = self.clamp(v);
        if self.snap_interval > 0.0 {
            let steps = ((nv - self.minimum) / self.snap_interval).round();
            nv = self.clamp(self.minimum + steps * self.snap_interval);
        }
        if (nv - self.value).abs() > f32::EPSILON {
            self.value = nv;
            if let Some(first) = self.values.first_mut() {
                *first = nv;
            }
            true
        } else {
            false
        }
    }
    /// value -> 0..track_len 位置（垂直与水平都按 min→max 递增，垂直为自上而下）。
    pub fn value_to_position(&self, v: Px, track_len: Px) -> Px {
        if track_len <= 0.0 {
            return 0.0;
        }
        let r = self.range();
        if r <= 0.0 {
            return 0.0;
        }
        let clamped = self.clamp(v);
        ((clamped - self.minimum) / r * track_len).clamp(0.0, track_len)
    }
    /// 0..track_len 位置 -> value。
    pub fn position_to_value(&self, pos: Px, track_len: Px) -> Px {
        if track_len <= 0.0 {
            return self.minimum;
        }
        let p = pos.clamp(0.0, track_len);
        self.clamp(self.minimum + p / track_len * self.range())
    }
    pub fn step(&mut self, delta: Px) -> bool {
        self.set_value(self.value + delta)
    }
    pub fn measure_slider(&self, vertical: bool, thumb: Px) -> Size {
        let thick = (thumb + 6.0).max(18.0);
        let length = 100.0 + thumb;
        if vertical {
            Size::new(thick, length)
        } else {
            Size::new(length, thick)
        }
    }
}

impl Default for SliderBase {
    fn default() -> Self {
        Self::new(0.0, 100.0, 0.0)
    }
}

impl Component for SliderBase {
    fn class_name(&self) -> &'static str {
        "flexlib.baseClasses.SliderBase"
    }
    fn measure(&mut self, _id: NodeId, _ctx: &mut LayoutCtx) -> Size {
        self.measure_slider(false, DEFAULT_THUMB_SIZE)
    }
    fn as_any(&self) -> Option<&dyn std::any::Any> {
        Some(self)
    }
    fn as_any_mut(&mut self) -> Option<&mut dyn std::any::Any> {
        Some(self)
    }
}
