//! `WatcherFrame.as` 的 Rust 移植（监视器圆角框与可拖拽缩放手柄）。

#[derive(Clone, Debug)]
pub struct WatcherFrame {
    pub w: i32,
    pub h: i32,
    pub min_width: i32,
    pub min_height: i32,
    pub border_color: i32,
    pub border_width: i32,
    pub fill_color: i32,
    pub corner_radius: i32,
    /// 是否已添加右下角缩放手柄（原版 `resizer != null`）。
    pub resizer_visible: bool,
    /// 是否使用内凹 bevel 滤镜（原版构造参数 param4）。
    pub inset: bool,
}

impl WatcherFrame {
    /// 对应 `new WatcherFrame(borderColor, fillColor, cornerRadius, inset, borderWidth)`。
    pub fn new(
        border_color: i32,
        fill_color: i32,
        corner_radius: i32,
        inset: bool,
        border_width: i32,
    ) -> Self {
        let mut f = Self {
            w: 80,
            h: 60,
            min_width: 20,
            min_height: 20,
            border_color,
            border_width,
            fill_color,
            corner_radius,
            resizer_visible: false,
            inset,
        };
        // 原版构造末尾调用 setWidthHeight(80, 60)。
        f.set_width_height(80, 60);
        f
    }

    pub fn get_color(&self) -> i32 {
        self.fill_color
    }

    pub fn set_color(&mut self, color: i32) {
        self.fill_color = color;
        self.set_width_height(self.w, self.h);
    }

    pub fn show_resizer(&mut self) {
        self.resizer_visible = true;
    }

    pub fn hide_resizer(&mut self) {
        self.resizer_visible = false;
    }

    /// 对应 `setWidthHeight`：只更新尺寸/重绘状态，不 clamp（clamp 在 dragMove）。
    pub fn set_width_height(&mut self, w: i32, h: i32) {
        self.w = w;
        self.h = h;
    }

    /// 手柄在框内的本地位置（原版 `resizer.x = w - resizer.width` 等，形状宽约 10）。
    pub fn resizer_bounds(&self) -> Option<(i32, i32, i32, i32)> {
        if !self.resizer_visible {
            return None;
        }
        Some((self.w - 10, self.h - 10, 10, 10))
    }

    /// 对应 `dragMove`：计算新宽高并返回 `(w, h)`。
    ///
    /// 原版 `event.stageX + 3 - localToGlobal(0,0).x`；这里由调用方传入
    /// 指针全局坐标与父对象原点全局坐标。
    pub fn drag_move(&mut self, pointer_x: f64, pointer_y: f64, origin_x: f64, origin_y: f64) -> (i32, i32) {
        let nw = (pointer_x + 3.0 - origin_x).max(self.min_width as f64);
        let nh = (pointer_y + 3.0 - origin_y).max(self.min_height as f64);
        self.set_width_height(nw as i32, nh as i32);
        (self.w, self.h)
    }
}
