//! `webcamui/Slider.as`：0..100 像素轨道加圆形滑块的数值滑块。
//!
//! 保留 AS3 的怪癖：
//! - `maxValue/minValue` setter 对非有限值忽略；
//! - `value` setter 仅在范围内且有限时更新并派发 UPDATE；
//! - `doDrag` 用 `x / 100 * maxValue` 而不是 `(x/100)*(max-min)+min`；
//! - 拖动轨道（非滑块）按下、松开在滑块上等状态由宿主传入坐标与目标标志。

use crate::flash::Point;
use super::slider_event::SliderEvent;

#[derive(Clone, Debug)]
pub struct Slider {
    pub max_value: f64,
    pub min_value: f64,
    pub thumb_x: f64,
    pub thumb_y: f64,
    pub x: f64,
    pub y: f64,
    pub visible: bool,
    pub ret_value: f64,
    pub dragging: bool,
    pub events: Vec<SliderEvent>,
    /// 轨道在全局坐标中的 x 偏移（对应 `_track.globalToLocal` 后的 x）。
    pub global_x: f64,
}

impl Slider {
    /// 对应 `new Slider(param1=100,param2=0)`。
    pub fn new(max_value: f64, min_value: f64) -> Self {
        Self {
            max_value,
            min_value,
            thumb_x: 100.0,
            thumb_y: 3.75,
            x: 0.0,
            y: 0.0,
            visible: true,
            ret_value: 0.0,
            dragging: false,
            events: Vec::new(),
            global_x: 0.0,
        }
    }

    pub fn max_value(&self) -> f64 {
        self.max_value
    }
    pub fn set_max_value(&mut self, v: f64) {
        if v.is_finite() {
            self.max_value = v;
        }
    }
    pub fn min_value(&self) -> f64 {
        self.min_value
    }
    pub fn set_min_value(&mut self, v: f64) {
        if v.is_finite() {
            self.min_value = v;
        }
    }

    pub fn value(&self) -> f64 {
        self.thumb_x / 100.0 * (self.max_value - self.min_value) + self.min_value
    }

    pub fn set_value(&mut self, v: f64) -> bool {
        if v.is_finite() && v <= self.max_value && v >= self.min_value {
            let span = self.max_value - self.min_value;
            self.thumb_x = if span == 0.0 {
                // AS3 除零得到 NaN/Inf；这里保持 NaN 语义
                (v - self.min_value) / span * 100.0
            } else {
                (v - self.min_value) / span * 100.0
            };
            self.events.push(SliderEvent::update());
            true
        } else {
            false
        }
    }

    /// 对应 `beginDrag(event)`；`on_track` 表示事件目标是轨道而非滑块。
    pub fn begin_drag(&mut self, on_track: bool, stage_x: f64) {
        self.dragging = true;
        self.ret_value = self.value();
        if on_track {
            self.do_drag(stage_x);
        }
    }

    /// 对应 `doDrag(event)`：`_track.globalToLocal(stagePoint).x / 100 * maxValue`。
    /// 这里 `stage_x` 为舞台坐标，`global_x` 为轨道全局 x（`globalToLocal` 得 `stage_x - global_x`）。
    pub fn do_drag(&mut self, stage_x: f64) {
        let local_x = stage_x - self.global_x;
        self.set_value(local_x / 100.0 * self.max_value);
    }

    /// 对应 `returnDrag(event)`：鼠标松开在滑块外则回退到拖动前的值。
    pub fn return_drag(&mut self, on_thumb: bool) {
        if !on_thumb {
            self.set_value(self.ret_value);
            self.dragging = false;
        }
    }

    /// 对应 `endDrag(event)`：在滑块上松开时先 doDrag 再派发 UPDATE 并结束。
    pub fn end_drag(&mut self, on_thumb: bool, stage_x: f64) {
        if on_thumb {
            self.do_drag(stage_x);
            self.dragging = false;
            self.events.push(SliderEvent::update());
        }
    }

    pub fn take_events(&mut self) -> Vec<SliderEvent> {
        std::mem::take(&mut self.events)
    }

    /// 供测试/宿主读取轨道与滑块几何（轨道 100×5，圆半径 7.5）。
    pub fn track_rect(&self) -> (f64, f64, f64, f64) {
        (self.x, self.y, self.x + 100.0, self.y + 5.0)
    }

    pub fn thumb_pos(&self) -> Point {
        Point::new(self.x + self.thumb_x, self.y + self.thumb_y)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn value_setter_bounds_and_events() {
        let mut s = Slider::new(20.0, 0.05);
        assert!(s.set_value(1.0));
        assert!((s.value() - 1.0).abs() < 1e-9);
        assert_eq!(s.take_events().len(), 1);
        // 超出范围无效、不派发
        assert!(!s.set_value(21.0));
        assert!(!s.set_value(0.0));
        assert!(!s.set_value(f64::NAN));
        assert!(s.take_events().is_empty());
        // min/max setter 忽略 NaN/Inf
        s.set_max_value(f64::INFINITY);
        assert_eq!(s.max_value(), 20.0);
        s.set_min_value(f64::NAN);
        assert_eq!(s.min_value(), 0.05);
    }

    #[test]
    fn drag_track_quirk_and_return_behavior() {
        let mut s = Slider::new(20.0, 0.05);
        s.global_x = 10.0;
        s.set_value(1.0);
        s.take_events();
        s.begin_drag(true, 60.0); // local x=50 -> 50/100*20=10
        assert!((s.value() - 10.0).abs() < 1e-9);
        // set_value 按 (v-min)/(max-min)*100 换算，含 min=0.05 偏移
        let expected_thumb = (10.0 - 0.05) / (20.0 - 0.05) * 100.0;
        assert!((s.thumb_x - expected_thumb).abs() < 1e-9);
        assert!(!s.take_events().is_empty());
        // 鼠标松开在轨道 -> 回退到 beginDrag 前的 1.0
        s.return_drag(false);
        assert!((s.value() - 1.0).abs() < 1e-9);
        assert!(!s.dragging);
        // 在滑块上结束 -> doDrag + 额外 UPDATE
        s.begin_drag(false, 0.0);
        s.take_events();
        s.end_drag(true, 10.0 + 25.0); // local25 -> value=25/100*20=5
        assert!((s.value() - 5.0).abs() < 1e-9);
        // doDrag -> value setter 派发一次，endDrag 结束又派发一次（原版行为）
        assert_eq!(s.take_events().len(), 2);
    }
}
