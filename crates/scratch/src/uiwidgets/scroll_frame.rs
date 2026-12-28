//! `uiwidgets/ScrollFrame.as` 的 Rust 移植：带惯性拖拽/滚轮/滚动条的滚动容器。
//!
//! 原版是 `Sprite` 并实现 `DragClient`，依赖 `stage`/`root.gh.setDragClient`
//! 与 `ENTER_FRAME`；Rust 侧把鼠标事件显式化为
//! `mouse_down`/`drag_begin`/`drag_move`/`drag_end`/`step`，惯性帧由宿主
//! 循环调用 [`ScrollFrame::step`]（`stepping` 表示仍在惯性动画中）。
//! `Scrollbar` 的滚动回调改为 [`ScrollFrame::sync_scrollbar_callbacks`]：
//! 宿主拖动滚动条后调用它把 `Scrollbar::take_scroll_value` 应用到内容偏移。
//!
//! 保留的怪癖：
//! - 构造 `setWidthHeight(100,100)` 时内容尚未创建，不会立即 `updateSize`；
//! - `showHScrollbar(false)`/`showVScrollbar(false)` 无论是否曾存在都会调用
//!   `fixLayout()` 并重排；
//! - `dragBegin` 中 `xOffset/yOffset` 是 `int`，赋值时向零截断；
//! - 拖拽惯性停止时 `step` 固定移除两条滚动条（`showHScrollbar(false)` /
//!   `showVScrollbar(false)`），即便 `dragScrolling=false`；
//! - `setContentsScale` 仅在内容为 `ScriptsPane` 时生效（顶层尚未移植，
//!   这里只记录 `contents_scale_requested`）。

use crate::uiwidgets::scrollbar::Scrollbar;
use super::scroll_frame_contents::ScrollFrameContents;

pub const DECAY_FACTOR: f64 = 0.95;
pub const STOP_THRESHOLD: f64 = 0.4;
pub const CORNER_RADIUS: i32 = 0;
pub const USE_FRAME: bool = false;
pub const DEFAULT_SCROLLBAR_THICKNESS: f64 = 9.0;
pub const DRAG_SCROLLBAR_THICKNESS: f64 = 3.0;
pub const MASK_COLOR: i32 = 65_280;

#[derive(Clone, Debug)]
pub struct ScrollFrame {
    pub contents: ScrollFrameContents,
    pub has_contents: bool,
    pub allow_horizontal_scrollbar: bool,
    pub drag_scrolling: bool,
    pub scrollbar_thickness: f64,
    pub shadow_frame_drawn: bool,
    pub shadow_frame_filters: Option<ScrollFrameShadowFilter>,
    pub h_scrollbar: Option<Scrollbar>,
    pub v_scrollbar: Option<Scrollbar>,
    pub x_offset: i32,
    pub y_offset: i32,
    pub x_history: Vec<f64>,
    pub y_history: Vec<f64>,
    pub x_velocity: f64,
    pub y_velocity: f64,
    pub scroll_wheel_horizontal: bool,
    pub scroll_wheel_enabled: bool,
    pub mask_width: f64,
    pub mask_height: f64,
    pub mask_fill_color: i32,
    pub mask_fill_alpha: f64,
    pub x: f64,
    pub y: f64,
    pub drag_client_requested: bool,
    pub contents_mouse_children: bool,
    pub stepping: bool,
    pub contents_scale_requested: Option<f64>,
}

/// `GlowFilter` 参数记录（`addShadowFrame`，当前 `useFrame=false` 未启用）。
#[derive(Clone, Debug, PartialEq)]
pub struct ScrollFrameShadowFilter {
    pub color: i32,
    pub blur_x: f64,
    pub blur_y: f64,
    pub alpha: f64,
    pub inner: bool,
    pub knockout: bool,
}

impl ScrollFrame {
    /// 对应 `new ScrollFrame(dragScrolling=false)`。
    pub fn new(drag_scrolling: bool) -> Self {
        let thickness = if drag_scrolling {
            DRAG_SCROLLBAR_THICKNESS
        } else {
            DEFAULT_SCROLLBAR_THICKNESS
        };
        let mut f = Self {
            contents: ScrollFrameContents::new(),
            has_contents: false,
            allow_horizontal_scrollbar: true,
            drag_scrolling,
            scrollbar_thickness: thickness,
            shadow_frame_drawn: false,
            shadow_frame_filters: None,
            h_scrollbar: None,
            v_scrollbar: None,
            x_offset: 0,
            y_offset: 0,
            x_history: Vec::new(),
            y_history: Vec::new(),
            x_velocity: 0.0,
            y_velocity: 0.0,
            scroll_wheel_horizontal: false,
            scroll_wheel_enabled: false,
            mask_width: 0.0,
            mask_height: 0.0,
            mask_fill_color: MASK_COLOR,
            mask_fill_alpha: 1.0,
            x: 0.0,
            y: 0.0,
            drag_client_requested: false,
            contents_mouse_children: true,
            stepping: false,
            contents_scale_requested: None,
        };
        // useFrame=false：不创建 shadowFrame。
        f.set_width_height(100.0, 100.0);
        f.set_contents(ScrollFrameContents::new());
        f.enable_scroll_wheel(Some("vertical"));
        f
    }

    /// 对应 `setWidthHeight(width, height)`。
    pub fn set_width_height(&mut self, width: f64, height: f64) {
        self.mask_width = width;
        self.mask_height = height;
        self.mask_fill_color = MASK_COLOR;
        self.mask_fill_alpha = 1.0;
        if self.shadow_frame_drawn {
            // shadowFrame 使用相同的 drawShape；这里只保留标记。
        }
        if self.has_contents {
            self.contents.parent_is_frame = true;
            self.contents.parent_visible_w = self.visible_w();
            self.contents.parent_visible_h = self.visible_h();
            self.contents.update_size();
            self.update_scrollbar_visibility();
        }
        self.fix_layout();
    }

    /// 对应 `setContents(param1)`。
    pub fn set_contents(&mut self, contents: ScrollFrameContents) {
        let mut c = contents;
        c.x = 0.0;
        c.y = 0.0;
        self.contents = c;
        self.has_contents = true;
        self.contents.parent_is_frame = true;
        self.contents.parent_visible_w = self.visible_w();
        self.contents.parent_visible_h = self.visible_h();
        self.contents.update_size();
        self.update_scrollbar_visibility();
        self.update_scrollbars();
    }

    /// 对应 `setContentsScale(percent)`：仅对 `ScriptsPane` 生效；当前只记录请求值。
    pub fn set_contents_scale(&mut self, percent: f64) {
        self.contents_scale_requested = Some(percent / 100.0);
    }

    /// 对应 `enableScrollWheel(direction)`。
    pub fn enable_scroll_wheel(&mut self, direction: Option<&str>) {
        // 原版先 removeEventListener，再按 "horizontal"/"vertical" 重新添加。
        match direction {
            Some("horizontal") => {
                self.scroll_wheel_enabled = true;
                self.scroll_wheel_horizontal = true;
            }
            Some("vertical") => {
                self.scroll_wheel_enabled = true;
                self.scroll_wheel_horizontal = false;
            }
            _ => {
                self.scroll_wheel_enabled = false;
            }
        }
    }

    /// 对应 `handleScrollWheel(event)`：`delta` 为鼠标滚轮增量。
    pub fn handle_scroll_wheel(&mut self, delta: f64) {
        if !self.scroll_wheel_enabled {
            return;
        }
        let d = 10.0 * delta;
        if self.scroll_wheel_horizontal {
            self.contents.x = 0.0_f64
                .min((self.contents.x + d).max(-self.max_scroll_h()));
        } else {
            self.contents.y = 0.0_f64
                .min((self.contents.y + d).max(-self.max_scroll_v()));
        }
        self.update_scrollbars();
    }

    pub fn show_h_scrollbar(&mut self, show: bool) {
        if self.h_scrollbar.is_some() {
            self.h_scrollbar = None;
        }
        if show {
            self.h_scrollbar =
                Some(Scrollbar::new(50.0, self.scrollbar_thickness));
        }
        self.fix_layout();
    }

    pub fn show_v_scrollbar(&mut self, show: bool) {
        if self.v_scrollbar.is_some() {
            self.v_scrollbar = None;
        }
        if show {
            self.v_scrollbar =
                Some(Scrollbar::new(self.scrollbar_thickness, 50.0));
        }
        self.fix_layout();
    }

    pub fn visible_w(&self) -> f64 {
        self.mask_width
    }

    pub fn visible_h(&self) -> f64 {
        self.mask_height
    }

    pub fn max_scroll_h(&self) -> f64 {
        0.0_f64.max(self.contents.width - self.visible_w())
    }

    pub fn max_scroll_v(&self) -> f64 {
        0.0_f64.max(self.contents.height - self.visible_h())
    }

    /// 对应 `updateScrollbars()`。
    pub fn update_scrollbars(&mut self) {
        let vis_w = self.visible_w();
        let vis_h = self.visible_h();
        let cx = self.contents.x;
        let cy = self.contents.y;
        let cw = self.contents.width;
        let ch = self.contents.height;
        let mh = self.max_scroll_h();
        let mv = self.max_scroll_v();
        if let Some(h) = self.h_scrollbar.as_mut() {
            h.update((-cx) / mh, vis_w / cw);
        }
        if let Some(v) = self.v_scrollbar.as_mut() {
            v.update((-cy) / mv, vis_h / ch);
        }
    }

    /// 对应 `updateScrollbarVisibility()`。
    pub fn update_scrollbar_visibility(&mut self) {
        if self.drag_scrolling {
            return;
        }
        let h_needed = self.visible_w() < self.contents.width && self.allow_horizontal_scrollbar;
        let h_exists = self.h_scrollbar.is_some();
        if h_needed != h_exists {
            self.show_h_scrollbar(h_needed);
        }
        let v_needed = self.visible_h() < self.contents.height;
        let v_exists = self.v_scrollbar.is_some();
        if v_needed != v_exists {
            self.show_v_scrollbar(v_needed);
        }
        self.update_scrollbars();
    }

    /// 对应私有 `setHScroll(positionFraction)`。
    pub fn set_h_scroll(&mut self, position: f64) {
        self.contents.x = (-position) * self.max_scroll_h();
        self.y_velocity = 0.0;
        self.x_velocity = 0.0;
    }

    /// 对应私有 `setVScroll(positionFraction)`。
    pub fn set_v_scroll(&mut self, position: f64) {
        self.contents.y = (-position) * self.max_scroll_v();
        self.y_velocity = 0.0;
        self.x_velocity = 0.0;
    }

    /// 把滚动条拖动产生的滚动比例回调到内容偏移（替代 `setHScroll`/`setVScroll` 函数回调）。
    pub fn sync_scrollbar_callbacks(&mut self) -> (Option<f64>, Option<f64>) {
        let hv = self
            .h_scrollbar
            .as_mut()
            .and_then(|s| s.take_scroll_value());
        let vv = self
            .v_scrollbar
            .as_mut()
            .and_then(|s| s.take_scroll_value());
        if let Some(p) = hv {
            self.set_h_scroll(p);
        }
        if let Some(p) = vv {
            self.set_v_scroll(p);
        }
        (hv, vv)
    }

    /// 对应私有 `fixLayout()`。
    pub fn fix_layout(&mut self) {
        let margin = 2.0;
        let mask_w = self.mask_width;
        let mask_h = self.mask_height;
        if let Some(h) = self.h_scrollbar.as_mut() {
            let hh = h.h;
            h.set_width_height(mask_w - 14.0, hh);
            h.x = margin;
            h.y = mask_h - h.h - margin;
        }
        if let Some(v) = self.v_scrollbar.as_mut() {
            let vw = v.w;
            v.set_width_height(vw, mask_h - 2.0 * margin);
            v.x = mask_w - v.w - margin;
            v.y = margin;
        }
        self.update_scrollbars();
    }

    /// 对应私有 `constrainScroll()`。
    pub fn constrain_scroll(&mut self) {
        let mh = self.max_scroll_h();
        let mv = self.max_scroll_v();
        self.contents.x = (-mh).max(self.contents.x.min(0.0));
        self.contents.y = (-mv).max(self.contents.y.min(0.0));
    }

    /// 对应 `mouseDown(event)`（`event.target == contents` 时为 true）。
    pub fn mouse_down(&mut self, shift_key: bool, target_is_contents: bool) {
        if shift_key || !self.drag_scrolling {
            return;
        }
        if target_is_contents {
            // 原版调用 Object(root).gh.setDragClient(this, event)
            self.drag_client_requested = true;
            self.contents_mouse_children = false;
        }
    }

    /// 对应 `dragBegin(event)`；`mouse_x/y` 为 ScrollFrame 局部坐标。
    pub fn drag_begin(&mut self, mouse_x: f64, mouse_y: f64) {
        self.x_history = vec![mouse_x, mouse_x, mouse_x];
        self.y_history = vec![mouse_y, mouse_y, mouse_y];
        self.x_offset = (mouse_x - self.contents.x).trunc() as i32;
        self.y_offset = (mouse_y - self.contents.y).trunc() as i32;
        if self.visible_w() < self.contents.width {
            self.show_h_scrollbar(true);
        }
        if self.visible_h() < self.contents.height {
            self.show_v_scrollbar(true);
        }
        if let Some(h) = self.h_scrollbar.as_mut() {
            h.allow_dragging(false);
        }
        if let Some(v) = self.v_scrollbar.as_mut() {
            v.allow_dragging(false);
        }
        self.update_scrollbars();
        self.stepping = false;
    }

    /// 对应 `dragMove(event)`。
    pub fn drag_move(&mut self, mouse_x: f64, mouse_y: f64) {
        self.x_history.push(mouse_x);
        self.x_history.remove(0);
        self.y_history.push(mouse_y);
        self.y_history.remove(0);
        self.contents.x = mouse_x - self.x_offset as f64;
        self.contents.y = mouse_y - self.y_offset as f64;
        self.constrain_scroll();
        self.update_scrollbars();
    }

    /// 对应 `dragEnd(event)`：由最近 3 个位置估算速度；速度过小则清零。
    pub fn drag_end(&mut self) {
        let xv = if self.x_history.len() >= 3 {
            (self.x_history[2] - self.x_history[0]) / 1.5
        } else {
            0.0
        };
        let yv = if self.y_history.len() >= 3 {
            (self.y_history[2] - self.y_history[0]) / 1.5
        } else {
            0.0
        };
        self.x_velocity = xv;
        self.y_velocity = yv;
        if self.x_velocity.abs() < 2.0 && self.y_velocity.abs() < 2.0 {
            self.y_velocity = 0.0;
            self.x_velocity = 0.0;
        }
        self.stepping = true;
    }

    /// 对应私有 `step(event)`：惯性衰减、边界回弹停止与滚动条收尾。
    pub fn step(&mut self) {
        self.x_velocity = DECAY_FACTOR * self.x_velocity;
        self.y_velocity = DECAY_FACTOR * self.y_velocity;
        if self.x_velocity.abs() < STOP_THRESHOLD {
            self.x_velocity = 0.0;
        }
        if self.y_velocity.abs() < STOP_THRESHOLD {
            self.y_velocity = 0.0;
        }
        self.contents.x += self.x_velocity;
        self.contents.y += self.y_velocity;
        let mh = self.max_scroll_h();
        let mv = self.max_scroll_v();
        self.contents.x = (-mh).max(self.contents.x.min(0.0));
        self.contents.y = (-mv).max(self.contents.y.min(0.0));
        if self.contents.x > -1.0 || (self.contents.x - 1.0) < -mh {
            self.x_velocity = 0.0;
        }
        if self.contents.y > -1.0 || (self.contents.y - 1.0) < -mv {
            self.y_velocity = 0.0;
        }
        self.constrain_scroll();
        self.update_scrollbars();
        if self.x_velocity == 0.0 && self.y_velocity == 0.0 {
            if let Some(h) = self.h_scrollbar.as_mut() {
                h.allow_dragging(true);
            }
            if let Some(v) = self.v_scrollbar.as_mut() {
                v.allow_dragging(true);
            }
            self.show_h_scrollbar(false);
            self.show_v_scrollbar(false);
            self.contents_mouse_children = true;
            self.stepping = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::uiwidgets::scroll_frame_contents::FrameChild;

    #[test]
    fn constructor_scrollbars_wheel_and_layout() {
        let mut f = ScrollFrame::new(false);
        assert_eq!(f.scrollbar_thickness, 9.0);
        assert_eq!(f.mask_width, 100.0);
        assert_eq!(f.mask_height, 100.0);
        assert!(f.has_contents);
        // setContents 更新后内容尺寸至少为可见区 100x100
        assert_eq!((f.contents.width, f.contents.height), (100.0, 100.0));
        assert!(f.h_scrollbar.is_none());
        assert!(f.v_scrollbar.is_none());
        assert!(f.scroll_wheel_enabled);
        assert!(!f.scroll_wheel_horizontal);
        assert!(!f.drag_scrolling);

        // dragScrolling 时 thickness=3
        let f2 = ScrollFrame::new(true);
        assert_eq!(f2.scrollbar_thickness, 3.0);
        assert!(f2.drag_scrolling);

        // 大内容 -> 自动出现滚动条并布局
        let mut big = ScrollFrameContents::new();
        big.add_child(FrameChild::new("big", 0.0, 0.0, 200.0, 300.0));
        f.set_contents(big);
        assert_eq!((f.contents.width, f.contents.height), (210.0, 310.0));
        assert!(f.h_scrollbar.is_some());
        assert!(f.v_scrollbar.is_some());
        let h = f.h_scrollbar.as_ref().unwrap();
        assert_eq!(h.w, 100.0 - 14.0);
        assert_eq!(h.h, 9.0);
        assert_eq!((h.x, h.y), (2.0, 100.0 - 9.0 - 2.0));
        let v = f.v_scrollbar.as_ref().unwrap();
        assert_eq!(v.w, 9.0);
        assert_eq!(v.h, 100.0 - 4.0);
        assert_eq!((v.x, v.y), (100.0 - 9.0 - 2.0, 2.0));

        // 滚轮垂直滚动：delta=1 -> +10 clamp [-maxScrollV,0]
        f.handle_scroll_wheel(1.0);
        assert_eq!(f.contents.y, 0.0); // max(0+10, -110) 再 min(0) = 0
        f.handle_scroll_wheel(-2.0);
        assert_eq!(f.contents.y, -20.0);
        // 水平 enabled 后
        f.enable_scroll_wheel(Some("horizontal"));
        assert!(f.scroll_wheel_horizontal);
        f.handle_scroll_wheel(-3.0);
        assert_eq!(f.contents.x, -30.0);
        // 禁用后无效果
        f.enable_scroll_wheel(None);
        assert!(!f.scroll_wheel_enabled);
        f.handle_scroll_wheel(-5.0);
        assert_eq!(f.contents.x, -30.0);

        // allow_horizontal_scrollbar=false 时隐藏水平滚动条
        f.allow_horizontal_scrollbar = false;
        f.update_scrollbar_visibility();
        assert!(f.h_scrollbar.is_none());
        assert!(f.v_scrollbar.is_some());
    }

    #[test]
    fn scrollbar_callbacks_and_drag_inertia() {
        let mut f = ScrollFrame::new(true);
        let mut big = ScrollFrameContents::new();
        big.add_child(FrameChild::new("big", 0.0, 0.0, 400.0, 400.0));
        f.set_contents(big);
        assert!(f.h_scrollbar.is_none()); // dragScrolling 时不自动显示
        // 混动滚动条前手动 show
        f.show_h_scrollbar(true);
        f.show_v_scrollbar(true);
        let size = f.visible_w() / f.contents.width;
        let h = f.h_scrollbar.as_mut().unwrap();
        h.update(0.0, size);
        // 简单直接设置 last_scroll_value 模拟 Scrollbar 回调
        h.last_scroll_value = Some(0.5);
        f.v_scrollbar.as_mut().unwrap().last_scroll_value = Some(0.25);
        let (hv, vv) = f.sync_scrollbar_callbacks();
        assert_eq!((hv, vv), (Some(0.5), Some(0.25)));
        assert_eq!(f.contents.x, -0.5 * f.max_scroll_h());
        assert_eq!(f.contents.y, -0.25 * f.max_scroll_v());
        assert_eq!(f.x_velocity, 0.0);
        assert_eq!(f.y_velocity, 0.0);

        // 拖拽滚动
        f.enable_scroll_wheel(Some("vertical"));
        f.mouse_down(false, true);
        assert!(f.drag_client_requested);
        assert!(!f.contents_mouse_children);
        f.contents.x = 0.0;
        f.contents.y = 0.0;
        f.drag_begin(10.0, 20.0);
        // 显示两条滚动条并禁止其拖动
        assert!(f.h_scrollbar.is_some());
        assert!(f.v_scrollbar.is_some());
        assert!(!f.h_scrollbar.as_ref().unwrap().dragging_allowed);
        assert!(!f.v_scrollbar.as_ref().unwrap().dragging_allowed);
        assert_eq!((f.x_offset, f.y_offset), (10, 20));
        // 拖到 (30, 50)：内容 = mouse - offset = (20,30) -> constrain max( -max, min(...,0)) = 0
        f.drag_move(30.0, 50.0);
        assert_eq!((f.contents.x, f.contents.y), (0.0, 0.0));
        // 往下拖：mouse - offset 为负 -> 负偏移
        f.drag_move(5.0, 10.0);
        // 偏移由 xOffset=10 -> x=-5, yOffset=20 -> y=-10
        assert_eq!((f.contents.x, f.contents.y), (-5.0, -10.0));
        // 再拖一次形成速度：history 初始 [10,10,10] -> [10,10,30] -> [10,30,5]
        f.drag_move(30.0, 50.0);
        // xHistory [10,10,30]? 实际: begin [10,10,10]; move30 -> [10,10,30]; move5 -> [10,30,5]; move30 -> [30,5,30]
        // velocity = (30-30)/1.5=0, y = (50-10? let's not assert exact)
        f.drag_end();
        assert!(f.stepping);
        // xVelocity 为 0 但 yVelocity? if both <2 -> zero both and step ends immediately
        // 构造明确的大速度：
        let mut f2 = ScrollFrame::new(true);
        let mut big2 = ScrollFrameContents::new();
        big2.add_child(FrameChild::new("big", 0.0, 0.0, 400.0, 400.0));
        f2.set_contents(big2);
        f2.contents.x = -50.0;
        f2.contents.y = -50.0;
        f2.drag_begin(100.0, 100.0);
        // x_offset = 100 - (-50)=150; history [100,100,100]
        f2.drag_move(10.0, 10.0); // x=10-150=-140 -> clamp to -max
        // 通过直接设置 history 验证 dragEnd 速度计算
        f2.x_history = vec![0.0, 50.0, 60.0];
        f2.y_history = vec![0.0, 50.0, 60.0];
        f2.contents.x = -50.0;
        f2.contents.y = -50.0;
        f2.drag_end();
        assert!((f2.x_velocity - 40.0).abs() < 1e-9); // (60-0)/1.5 = 40
        assert!((f2.y_velocity - 40.0).abs() < 1e-9);
        assert!(f2.stepping);
        // 衰减一步：x=38, content x 在边界内
        let before = f2.contents.x;
        f2.step();
        assert!((f2.x_velocity - 38.0).abs() < 1e-9);
        assert!((f2.contents.x - (before + 38.0)).abs() < 1e-9 || f2.contents.x == 0.0);
        // 持续 step 直到停止（速度<0.4 -> 0 -> 收尾）
        let mut guard = 0;
        while f2.stepping && guard < 1000 {
            f2.step();
            guard += 1;
        }
        assert!(!f2.stepping);
        assert_eq!((f2.x_velocity, f2.y_velocity), (0.0, 0.0));
        assert!(f2.h_scrollbar.is_none());
        assert!(f2.v_scrollbar.is_none());
        assert!(f2.contents_mouse_children);
    }

    #[test]
    fn scrollbar_visibility_and_scale_request() {
        let mut f = ScrollFrame::new(false);
        let mut c = ScrollFrameContents::new();
        c.add_child(FrameChild::new("wide", 0.0, 0.0, 150.0, 20.0));
        f.set_contents(c);
        assert!(f.h_scrollbar.is_some());
        assert!(f.v_scrollbar.is_none());
        f.allow_horizontal_scrollbar = false;
        f.update_scrollbar_visibility();
        assert!(f.h_scrollbar.is_none());
        // 设置可见宽度变大 -> 无需滚动条
        f.set_width_height(500.0, 500.0);
        assert!(f.h_scrollbar.is_none());
        assert_eq!((f.contents.width, f.contents.height), (500.0, 500.0));
        // scale 只记录（非 ScriptsPane）
        f.set_contents_scale(50.0);
        assert_eq!(f.contents_scale_requested, Some(0.5));
        // mouse_down dragScrolling=false / shiftKey 不触发
        let mut f3 = ScrollFrame::new(false);
        f3.mouse_down(false, true);
        assert!(!f3.drag_client_requested);
        let mut f4 = ScrollFrame::new(true);
        f4.mouse_down(true, true);
        assert!(!f4.drag_client_requested);
    }
}
