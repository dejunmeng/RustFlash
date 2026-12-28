//! `Scrollbar.as` 的 Rust 移植（数据模型部分）。
//!
//! 原版用 `Shape` 绘制轨道与滑块；本 crate 保留尺寸、位置、滑块矩形与
//! 拖动计算，视觉绘制交给未来渲染层。`scrollFunction` 回调改为记录
//! [`Scrollbar::last_scroll_value`]，由宿主按需读取。

#[derive(Clone, Debug)]
pub struct Scrollbar {
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    position_fraction: f64,
    slider_size_fraction: f64,
    is_vertical: bool,
    drag_offset: i32,
    pub alpha: f64,
    pub dragging_allowed: bool,
    pub slider_x: f64,
    pub slider_y: f64,
    pub slider_w: f64,
    pub slider_h: f64,
    pub slider_visible: bool,
    pub base_color: i32,
    pub slider_color: i32,
    pub corner_radius: i32,
    pub look3d: bool,
    /// 上一次拖动产生的滚动比例（原版 `scrollFunction(positionFraction)`）。
    pub last_scroll_value: Option<f64>,
}

pub const COLOR: i32 = 12303807;
pub const SLIDER_COLOR: i32 = 9606295;
pub const CORNER_RADIUS: i32 = 9;

impl Default for Scrollbar {
    fn default() -> Self {
        Self::new(10.0, 10.0)
    }
}

impl Scrollbar {
    /// 对应 `new Scrollbar(width, height, scrollFunction)`（省略回调）。
    pub fn new(width: f64, height: f64) -> Self {
        let mut s = Self {
            x: 0.0,
            y: 0.0,
            w: 0.0,
            h: 0.0,
            position_fraction: 0.0,
            slider_size_fraction: 0.1,
            is_vertical: false,
            drag_offset: 0,
            alpha: 0.5,
            dragging_allowed: true,
            slider_x: 0.0,
            slider_y: 0.0,
            slider_w: 0.0,
            slider_h: 0.0,
            slider_visible: true,
            base_color: COLOR,
            slider_color: SLIDER_COLOR,
            corner_radius: CORNER_RADIUS,
            look3d: false,
            last_scroll_value: None,
        };
        s.set_width_height(width, height);
        s
    }

    pub fn scroll_value(&self) -> f64 {
        self.position_fraction
    }

    pub fn slider_size(&self) -> f64 {
        self.slider_size_fraction
    }

    pub fn is_vertical(&self) -> bool {
        self.is_vertical
    }

    /// 对应 `update(position, sliderSize=0)`。
    pub fn update(&mut self, position: f64, slider_size: f64) -> bool {
        let pos = as3_clamp01(position);
        let size = as3_clamp01(slider_size);
        if pos != self.position_fraction || size != self.slider_size_fraction {
            self.position_fraction = pos;
            self.slider_size_fraction = size;
            self.draw_slider();
            self.slider_visible = self.slider_size_fraction < 1.0;
        }
        self.slider_visible
    }

    pub fn update_default(&mut self, position: f64) -> bool {
        self.update(position, 0.0)
    }

    pub fn set_width_height(&mut self, width: f64, height: f64) {
        self.w = width;
        self.h = height;
        self.draw_slider();
    }

    fn draw_slider(&mut self) {
        // 原版通过 base Shape 的 bounds 判断方向；width/height 即轨道 w/h。
        self.is_vertical = self.h > self.w;
        if self.is_vertical {
            let track = self.h;
            let sw = self.w;
            let sh = (self.slider_size_fraction * track).max(10.0).min(track);
            self.slider_x = 0.0;
            self.slider_y = self.position_fraction * (self.h - sh);
            self.slider_w = sw;
            self.slider_h = sh;
        } else {
            let track = self.w;
            let sw = (self.slider_size_fraction * track).max(10.0).min(track);
            let sh = self.h;
            self.slider_x = self.position_fraction * (self.w - sw);
            self.slider_y = 0.0;
            self.slider_w = sw;
            self.slider_h = sh;
        }
    }

    pub fn drag_begin(&mut self, stage_x: f64, stage_y: f64) {
        if self.is_vertical {
            let slider_global_y = self.y + self.slider_y;
            let offset = (stage_y - slider_global_y).trunc() as i32;
            self.drag_offset = offset.max(5).min(self.slider_h as i32 - 5);
        } else {
            let slider_global_x = self.x + self.slider_x;
            let offset = (stage_x - slider_global_x).trunc() as i32;
            self.drag_offset = offset.max(5).min(self.slider_w as i32 - 5);
        }
        self.drag_move(stage_x, stage_y);
    }

    pub fn drag_move(&mut self, stage_x: f64, stage_y: f64) {
        let local_x = stage_x - self.x;
        let local_y = stage_y - self.y;
        if self.is_vertical {
            let range = self.h - self.slider_h;
            self.position_fraction = (local_y - self.drag_offset as f64) / range;
        } else {
            let range = self.w - self.slider_w;
            self.position_fraction = (local_x - self.drag_offset as f64) / range;
        }
        self.position_fraction = as3_max(0.0, as3_min(self.position_fraction, 1.0));
        self.draw_slider();
        self.last_scroll_value = Some(self.position_fraction);
    }

    pub fn take_scroll_value(&mut self) -> Option<f64> {
        self.last_scroll_value.take()
    }

    /// 对应 `allowDragging(param1)`。
    pub fn allow_dragging(&mut self, allow: bool) {
        self.dragging_allowed = allow;
    }
}

/// AS3 `Math.max(0, Math.min(v, 1))`：NaN 传播（Rust f64::min 会忽略 NaN）。
fn as3_clamp01(v: f64) -> f64 {
    if v.is_nan() {
        return f64::NAN;
    }
    v.max(0.0).min(1.0)
}

fn as3_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

fn as3_max(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.max(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrollbar_update_and_drag_horizontal() {
        let mut s = Scrollbar::new(100.0, 10.0);
        assert!(!s.is_vertical());
        assert_eq!(s.slider_w, 10.0); // 默认 0.1 * 100
        assert_eq!(s.slider_h, 10.0);
        assert!(s.update(0.5, 0.2));
        assert_eq!(s.scroll_value(), 0.5);
        assert_eq!(s.slider_w, 20.0);
        assert_eq!(s.slider_x, 0.5 * (100.0 - 20.0));
        // sliderSizeFraction == 1 -> slider.visible = false（update 返回可见性）
        assert!(!s.update(0.5, 1.0));
        assert!(!s.slider_visible);
        // 限定到 [0,1]
        s.update(2.0, -1.0);
        assert_eq!(s.scroll_value(), 1.0);
        assert_eq!(s.slider_size(), 0.0);
        // 水平拖动：滑块宽 10，范围 90
        s.update(0.0, 0.1);
        s.drag_begin(5.0, 0.0);
        // 初始滑块位于 x=0，拖动偏移 = 5；拖到 stageX=50 -> (50-5)/90=0.5
        s.drag_move(50.0, 0.0);
        assert!((s.scroll_value() - 0.5).abs() < 1e-9);
        assert_eq!(s.last_scroll_value, Some(s.scroll_value()));
        assert_eq!(s.take_scroll_value(), Some(s.scroll_value()));
        assert!(s.take_scroll_value().is_none());
    }

    #[test]
    fn scrollbar_vertical_geometry() {
        let mut s = Scrollbar::new(10.0, 100.0);
        assert!(s.is_vertical());
        s.update(0.25, 0.2);
        assert_eq!(s.slider_h, 20.0);
        assert_eq!(s.slider_w, 10.0);
        assert_eq!(s.slider_y, 0.25 * 80.0);
        // NaN 传播
        s.update(f64::NAN, 0.2);
        assert!(s.scroll_value().is_nan());
    }
}
