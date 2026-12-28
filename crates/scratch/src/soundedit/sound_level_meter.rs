//! `SoundLevelMeter.as` 的 Rust 移植。
//!
//! 原版绘制外框与三层圆角进度条（红/黄/绿）；本 crate 保留电平衰减、
//! 三色高度计算，光栅化交给未来渲染层。

#[derive(Clone, Debug)]
pub struct SoundLevelMeter {
    pub x: f64,
    pub y: f64,
    pub w: i32,
    pub h: i32,
    pub recent_max: f64,
    pub last_level: f64,
    pub red_color: i32,
    pub yellow_color: i32,
    pub green_color: i32,
    pub corner_radius: i32,
    /// 最近一次 `drawBar` 计算的三层高度（红/黄/绿）。
    pub red_height: f64,
    pub yellow_height: f64,
    pub green_height: f64,
    /// 外框描边色（原版 `CSS.borderColor`）。
    pub border_color: i32,
}

impl SoundLevelMeter {
    /// 对应 `new SoundLevelMeter(w, h)`。
    pub fn new(w: i32, h: i32) -> Self {
        Self {
            x: 0.0,
            y: 0.0,
            w,
            h,
            recent_max: 0.0,
            last_level: 0.0,
            red_color: 16711680,
            yellow_color: 16776960,
            green_color: 65280,
            corner_radius: 3,
            red_height: 0.0,
            yellow_height: 0.0,
            green_height: 0.0,
            border_color: 6316128,
        }
    }

    pub fn clear(&mut self) {
        self.recent_max = 0.0;
        self.set_level(0.0);
    }

    pub fn set_level(&mut self, level: f64) {
        self.recent_max *= 0.85;
        // AS3 Math.max(level, recentMax)：NaN 时传播 NaN
        self.recent_max = if level.is_nan() || self.recent_max.is_nan() {
            f64::NAN
        } else {
            level.max(self.recent_max)
        };
        self.draw_bar(self.recent_max);
    }

    fn draw_bar(&mut self, level: f64) {
        self.last_level = level;
        let h = self.h as f64;
        self.red_height = (h - 1.0) * as3_min(level, 100.0) / 100.0;
        self.yellow_height = h * as3_min(level, 95.0) / 100.0;
        self.green_height = h * as3_min(level, 70.0) / 100.0;
    }
}

fn as3_min(a: f64, b: f64) -> f64 {
    if a.is_nan() || b.is_nan() {
        f64::NAN
    } else {
        a.min(b)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn level_meter_decay_and_bar_heights() {
        let mut m = SoundLevelMeter::new(12, 170);
        m.set_level(100.0);
        assert_eq!(m.recent_max, 100.0);
        assert!(((m.red_height - 169.0).abs()) < 1e-9);
        assert!(((m.yellow_height - 170.0 * 0.95).abs()) < 1e-9);
        assert!(((m.green_height - 170.0 * 0.7).abs()) < 1e-9);
        // 下一次电平较低：recentMax = 100 * 0.85 = 85
        m.set_level(10.0);
        assert!((m.recent_max - 85.0).abs() < 1e-9);
        assert!(((m.yellow_height - 170.0 * 0.85).abs()) < 1e-9);
        m.clear();
        assert_eq!(m.recent_max, 0.0);
        assert_eq!(m.red_height, 0.0);
        assert_eq!(m.yellow_height, 0.0);
        assert_eq!(m.green_height, 0.0);
    }
}
