//! `webcamui/WebCamPane.as`：摄像头拍照/去背景面板。
//!
//! 原版继承 `DialogBox`，内含 320×240 的 `Video`（摄像头实时画面）、
//! 同尺寸 `BitmapData` 照片、`_cloneBitmap` 叠加层、复选框「Remove Background」、
//! 阈值滑块与 Save/Close 按钮。没有 Flash 显示列表、`Camera`/`Video`、
//! `ShaderFilter`/AGAL、`BlurFilter`、`BitmapData.draw` 时，本移植保留以下模型：
//!
//! - `Video` 用可注入的 `video_frame: Option<BitmapData>` 表示；`draw(video)`
//!   在有帧时把帧内容复制到照片，无帧时保持照片不变（无摄像头设备的空操作）；
//! - 阈值实验 `threshold5/6/8` 用 CPU 近似：`floodFill` 为 4 邻域连通填充，
//!   `_pictureContainer` 绘制简化为把 `_cloneBitmap` 以 source-over 合成到照片上；
//! - `threshold0` 按 Flash `BitmapData.threshold` 语义（掩码比较 + `copySource`）
//!   实现；`theshold1/2/3/4/7` 中反编译未赋值的局部变量（`range`、`hMult`、
//!   `distance`、`blur` 等）按 JavaScript/AS3 `undefined` 参与运算得到 `NaN`
//!   或恒假比较，原样保留为几乎/完全不改变像素的路径（见各方法注释）；
//! - `ShaderFilter` 参数数组保留为字段 `rgb_shader_upper_limit/lower_limit/
//!   replacement`，`InspiritCannyEdgeDetector` 用 CPU Canny 近似（见 `inspirit`）。
//!
//! 保留的怪癖：
//! - 构造末尾 `_slider.value = 0.3` 生效（0.1..0.33 范围），但监听器在此之后才添加；
//! - `takePicture` 中 `_slider.value = 6` 超出 `Slider(0.33, 0.02)` 范围，被
//!   Slider setter 忽略（不改变滑块位置也不派发 UPDATE）；
//! - `threshold0` 的掩码 `12632256`（`0xC0C0C0`）只比较 R/G 高两位与 B 高位；
//! - `threshold5/6/7/8` 的第二次 `floodFill(picWidth, 0, 0)` 的 x 等于位图宽度，
//!   越界无效，原样保留；
//! - 构造函数没有调用 `fixLayout()`，由 `Scratch.openCameraDialog` 调用。

use std::ops::{Deref, DerefMut};

use crate::css::{self, TextFormatSpec};
use crate::flash::{BitmapData, Rectangle};
use crate::uiwidgets::{Button, DialogBox, DialogWidget};
use crate::watchers::{approx_text_height, approx_text_width};
use super::camera_button::CameraButton;
use super::check_box::CheckBox;
use super::color_utils::ColorUtils;
use super::inspirit::InspiritCannyEdgeDetector;
use super::slider::Slider;
use super::web_cam_pane_rgb_threshold_filter::WebCamPaneRgbThresholdFilter;
use super::web_cam_pane_state::WebCamPaneState;

/// 照片/摄像头画面尺寸（`new BitmapData(320, 240, true)` / `new Video(320,240)`）。
pub const PICTURE_WIDTH: u32 = 320;
pub const PICTURE_HEIGHT: u32 = 240;
/// `_container` 高度近似：滑块 `y=265`、局部 y 从 -3.75 到 +11.25（圆心
/// `thumb_y=3.75`、半径 7.5），底边 `265 + 11.25 = 276.25`。
pub const CONTAINER_HEIGHT: f64 = 265.0 + 3.75 + 7.5;
/// `_container` 宽度（照片/摄像头 320 宽；滑块仅到 x≈107.5）。
pub const CONTAINER_WIDTH: f64 = 320.0;

/// 兼容旧占位 API 的摄像头面板状态枚举（`WebCamPaneState` 的字符串常量见对应模块）。
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WebCamState {
    Camera,
    Picture,
}

/// 对应 `WebCamPane`；`Deref` 到内部 [`DialogBox`] 以模拟继承。
#[derive(Clone, Debug)]
pub struct WebCamPane {
    pub dialog: DialogBox,
    /// 原版 `RGBThresholdFilter:Class` 资源占位。
    pub rgb_threshold_filter: WebCamPaneRgbThresholdFilter,
    /// `_rgbShader.data.upperLimit.value`（`threshold6` 后为 `[r,g,b]`，0..1）。
    pub rgb_shader_upper_limit: Option<[f64; 3]>,
    /// `_rgbShader.data.lowerLimit.value`。
    pub rgb_shader_lower_limit: Option<[f64; 3]>,
    /// `_rgbShader.data.replacement.value`（`threshold6` 后为 `[0,0,0,254/255]`）。
    pub rgb_shader_replacement: Option<[f64; 4]>,
    /// 原版 `_cameraButton:CameraButton`（字段存在但构造未初始化）。
    pub camera_button: Option<CameraButton>,
    /// `_cloneBitmap.bitmapData`。
    pub clone_bitmap: Option<BitmapData>,
    /// `_cloneBitmap.blendMode`（构造为 `BlendMode.ALPHA` = `"alpha"`）。
    pub clone_bitmap_blend_mode: String,
    /// 是否已调用 `dispose()` 释放 `clone_bitmap`（原版阈值方法末尾会 dispose，
    /// 但 `_cloneBitmap.bitmapData` 仍保留引用）。
    pub clone_bitmap_disposed: bool,
    /// `_container` 画布尺寸（布局用）。
    pub container: DialogWidget,
    /// `_picture.bitmapData`（getter `picture`）。
    pub picture_data: BitmapData,
    /// `_picture.visible`。
    pub picture_visible: bool,
    /// `_originalData`（`takePicture` 时保存的照片副本）。
    pub original_data: Option<BitmapData>,
    /// `_rect = new Rectangle(0, 0, 320, 240)`。
    pub rect: Rectangle,
    /// `_state`（初始未赋值，对应 null）。
    pub state: Option<String>,
    /// `_video` 尺寸与 `smoothing`。
    pub video_width: u32,
    pub video_height: u32,
    pub video_smoothing: bool,
    /// `_video.attachCamera(Camera.getCamera())` 的附着状态。
    pub video_camera_attached: bool,
    /// `_video.visible`。
    pub video_visible: bool,
    /// 无 `Camera` 时的当前摄像头帧（由宿主注入）。
    pub video_frame: Option<BitmapData>,
    /// `_checkBox`。
    pub check_box: CheckBox,
    pub check_box_visible: bool,
    /// `_label`（`Resources.makeLabel("Remove Background", new TextFormat(CSS.font,10,0,true))`）。
    pub label_text: String,
    pub label_format: TextFormatSpec,
    pub label_x: f64,
    pub label_y: f64,
    pub label_width: f64,
    pub label_height: f64,
    pub label_visible: bool,
    /// `_slider = new Slider(0.33, 0.02)`。
    pub slider: Slider,
    pub slider_visible: bool,
    /// `_edgeDetector`。
    pub edge_detector: Option<InspiritCannyEdgeDetector>,
    /// 原版 `_saveFunc:Function`（改为动作标识）。
    pub save_func: Option<String>,
    /// 每次 `savePicture()` 调用次数。
    pub save_count: u32,
    /// `savePicture()` 传给 `_saveFunc` 的快照列表。
    pub saved_bitmaps: Vec<BitmapData>,
    /// 回调事件（`_saveFunc` 动作标识）。
    pub callback_events: Vec<String>,
    /// `closeDialog()` 是否已执行。
    pub closed: bool,
    /// `_pictureContainer` 子对象顺序（picture, cloneBitmap）记录。
    pub picture_container_children: Vec<String>,
    /// Save 按钮在 `dialog.buttons` 中的下标（0）。
    pub save_button_index: usize,
    /// Close 按钮在下标（1）。
    pub close_button_index: usize,
}

impl WebCamPane {
    /// 对应 `new WebCamPane(saveFunc)`。
    pub fn new(save_func: Option<String>) -> Self {
        let mut dialog = DialogBox::new(None);
        dialog.add_title("Camera");
        let container = DialogWidget::new("container", CONTAINER_WIDTH, CONTAINER_HEIGHT);
        dialog.add_widget(container.clone());

        let picture_data = BitmapData::new(PICTURE_WIDTH, PICTURE_HEIGHT);
        let rect = Rectangle::new(0.0, 0.0, PICTURE_WIDTH as f64, PICTURE_HEIGHT as f64);

        let mut check_box = CheckBox::new();
        check_box.button.x = 10.0;
        check_box.button.y = 245.0;

        let label_text = "Remove Background".to_string();
        let label_format = TextFormatSpec::new(css::FONT, 10.0, 0, true);
        let label_width = approx_text_width(&label_text, 10, true) as f64;
        let label_height = approx_text_height(10) as f64;

        let mut slider = Slider::new(0.33, 0.02);
        slider.x = 10.0;
        slider.y = 265.0;
        // 构造中 value=0.3 有效（0.02..0.33），此时监听器尚未添加。
        slider.set_value(0.3);
        slider.take_events();

        let mut save_button = Button::new("Save", Some("save"));
        save_button.mouse_enabled = true;
        let mut close_button = Button::new("Close", Some("close"));
        close_button.mouse_enabled = true;
        dialog.add_button_object(save_button, false);
        dialog.add_button_object(close_button, false);
        let save_button_index = 0;
        let close_button_index = 1;

        Self {
            dialog,
            rgb_threshold_filter: WebCamPaneRgbThresholdFilter,
            rgb_shader_upper_limit: None,
            rgb_shader_lower_limit: None,
            rgb_shader_replacement: None,
            camera_button: None,
            clone_bitmap: None,
            clone_bitmap_blend_mode: "alpha".to_string(),
            clone_bitmap_disposed: false,
            container,
            picture_data,
            picture_visible: false,
            original_data: None,
            rect,
            state: None,
            video_width: PICTURE_WIDTH,
            video_height: PICTURE_HEIGHT,
            video_smoothing: true,
            video_camera_attached: true,
            video_visible: true,
            video_frame: None,
            check_box,
            check_box_visible: false,
            label_text,
            label_format,
            label_x: 25.0,
            label_y: 250.0,
            label_width,
            label_height,
            label_visible: false,
            slider,
            slider_visible: false,
            edge_detector: None,
            save_func,
            save_count: 0,
            saved_bitmaps: Vec::new(),
            callback_events: Vec::new(),
            closed: false,
            picture_container_children: vec!["picture".to_string(), "cloneBitmap".to_string()],
            save_button_index,
            close_button_index,
        }
    }

    /// 无保存回调的便捷构造。
    pub fn with_default_save() -> Self {
        Self::new(None)
    }

    pub fn picture(&self) -> &BitmapData {
        &self.picture_data
    }

    pub fn picture_mut(&mut self) -> &mut BitmapData {
        &mut self.picture_data
    }

    pub fn rect(&self) -> &Rectangle {
        &self.rect
    }

    pub fn state(&self) -> Option<&str> {
        self.state.as_deref()
    }

    /// 对应 `set state(param1:String)`：切换可见性并按 `WebCamPaneState` 分支。
    pub fn set_state(&mut self, state: &str) {
        self.state = Some(state.to_string());
        match state {
            WebCamPaneState::CAMERA => {
                self.picture_visible = false;
                self.video_visible = true;
                self.check_box_visible = false;
                self.label_visible = false;
                self.slider_visible = false;
            }
            WebCamPaneState::PICTURE => {
                self.video_visible = false;
                self.picture_visible = true;
                self.check_box_visible = true;
                self.label_visible = true;
                self.slider_visible = true;
            }
            _ => {}
        }
    }

    /// 对应 `fixLayout()`（`DialogBox` 继承方法）。
    pub fn fix_layout(&mut self) {
        self.dialog.fix_layout();
    }

    /// 对应继承自 Sprite 的 `width`（`DialogBox::fixSize` 的 `w`）。
    pub fn width(&self) -> f64 {
        self.dialog.w
    }

    pub fn height(&self) -> f64 {
        self.dialog.h
    }

    /// 对应 `savePicture()`：把 `_video` 画入照片；若 `_saveFunc != null`
    /// 则回传照片副本。
    pub fn save_picture(&mut self) {
        self.draw_video_into_picture();
        self.save_count += 1;
        if let Some(func) = self.save_func.clone() {
            let snapshot = self.picture_data.clone();
            self.saved_bitmaps.push(snapshot);
            self.callback_events.push(func);
        }
    }

    /// 对应 `closeDialog()`：断开摄像头并移除面板（不调用 `DialogBox.cancel()`）。
    pub fn close_dialog(&mut self) {
        self.video_camera_attached = false;
        if self.dialog.parent_attached {
            self.dialog.parent_attached = false;
        }
        self.closed = true;
    }

    /// 对应私有 `showCamera()`。
    pub fn show_camera(&mut self) {
        self.set_state(WebCamPaneState::CAMERA);
    }

    /// 对应私有 `takePicture()`。
    pub fn take_picture(&mut self) {
        self.draw_video_into_picture();
        self.original_data = Some(self.picture_data.clone());
        self.check_box.turn_off();
        // 原版 `_slider.value = 6` 超出 Slider(0.33, 0.02) 范围，setter 忽略。
        let _ = self.slider.set_value(6.0);
        self.set_state(WebCamPaneState::PICTURE);
    }

    fn draw_video_into_picture(&mut self) {
        if let Some(frame) = self.video_frame.clone() {
            // 无 Camera 层：用注入帧近似 `_picture.bitmapData.draw(_video)`。
            self.picture_data = frame;
        }
        // 无 frame 时 draw 空 video 为空操作（照片保持原样）。
    }

    /// 对应私有 `updateBackground(event:SliderEvent)`：复选框开启时重新阈值。
    pub fn update_background(&mut self) {
        if self.check_box.is_on() {
            self.toggle_background();
        }
    }

    /// 模拟滑块数值变化并触发 `SliderEvent.UPDATE` 监听：仅当复选框开启时
    /// 调用 `update_background`。
    pub fn set_slider_value(&mut self, v: f64) -> bool {
        let changed = self.slider.set_value(v);
        let events = self.slider.take_events();
        if !events.is_empty() {
            self.update_background();
        }
        changed
    }

    /// 对应复选框点击动作：`CheckBox.click` 切换状态后调用 `toggleBackground`。
    pub fn click_checkbox(&mut self) -> bool {
        let _ = self.check_box.click(false);
        self.toggle_background();
        self.check_box.is_on()
    }

    /// 对应私有 `toggleBackground(param1:IconButton)`：恢复 `_originalData`，
    /// 若复选框开启则执行 `threshold8`。
    pub fn toggle_background(&mut self) {
        if let Some(orig) = self.original_data.clone() {
            self.picture_data = orig;
            if self.check_box.is_on() {
                self.threshold8();
            }
        }
    }

    /// 点击对话框按钮（`"Save"` / `"Close"` 或自定义按钮），返回动作标识。
    pub fn click_button(&mut self, label: &str) -> Option<String> {
        let idx = self
            .dialog
            .buttons
            .iter()
            .position(|b| b.label() == Some(label))?;
        let action = self.dialog.trigger_button(idx);
        match action.as_deref() {
            Some("save") => self.save_picture(),
            Some("close") => self.close_dialog(),
            _ => {}
        }
        action
    }

    pub fn click_save_button(&mut self) {
        let _ = self.dialog.trigger_button(self.save_button_index);
        self.save_picture();
    }

    pub fn click_close_button(&mut self) {
        let _ = self.dialog.trigger_button(self.close_button_index);
        self.close_dialog();
    }

    fn background_color(original: &BitmapData) -> u32 {
        ColorUtils::get_background_color(original)
    }

    fn original_or_picture(&self) -> BitmapData {
        self.original_data
            .clone()
            .unwrap_or_else(|| self.picture_data.clone())
    }

    /// 4 邻域泛洪填充（对应 `BitmapData.floodFill(x, y, color)` 的近似）。
    fn flood_fill(data: &mut BitmapData, x: i32, y: i32, replacement: u32) {
        if x < 0 || y < 0 || x >= data.width as i32 || y >= data.height as i32 {
            return;
        }
        let w = data.width as usize;
        let h = data.height as usize;
        let idx = y as usize * w + x as usize;
        let target = data.pixels[idx];
        if target == replacement {
            return;
        }
        let mut stack = vec![idx];
        while let Some(i) = stack.pop() {
            if data.pixels[i] != target {
                continue;
            }
            data.pixels[i] = replacement;
            let cx = (i % w) as i32;
            let cy = (i / w) as i32;
            if cx > 0 {
                let n = i - 1;
                if data.pixels[n] == target {
                    stack.push(n);
                }
            }
            if cx + 1 < w as i32 {
                let n = i + 1;
                if data.pixels[n] == target {
                    stack.push(n);
                }
            }
            if cy > 0 {
                let n = i - w;
                if data.pixels[n] == target {
                    stack.push(n);
                }
            }
            if cy + 1 < h as i32 {
                let n = i + w;
                if data.pixels[n] == target {
                    stack.push(n);
                }
            }
        }
    }

    /// 对应 `_picture.bitmapData.draw(_pictureContainer)`：照片层自身 + 叠加层
    /// `_cloneBitmap`（`BlendMode.ALPHA`）的 source-over 近似。
    fn composite_clone_over_picture(&mut self, clone: &BitmapData) {
        let w = self.picture_data.width as usize;
        let h = self.picture_data.height as usize;
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                let src = if x < clone.width as usize && y < clone.height as usize {
                    clone.pixels[y * clone.width as usize + x]
                } else {
                    0
                };
                let sa = ((src >> 24) & 255) as f64 / 255.0;
                if sa <= 0.0 {
                    continue;
                }
                let dst = self.picture_data.pixels[idx];
                let da = ((dst >> 24) & 255) as f64 / 255.0;
                let out_a = sa + da * (1.0 - sa);
                if out_a <= 0.0 {
                    self.picture_data.pixels[idx] = 0;
                    continue;
                }
                let sr = ((src >> 16) & 255) as f64;
                let sg = ((src >> 8) & 255) as f64;
                let sb = (src & 255) as f64;
                let dr = ((dst >> 16) & 255) as f64;
                let dg = ((dst >> 8) & 255) as f64;
                let db = (dst & 255) as f64;
                let r = ((sr * sa + dr * da * (1.0 - sa)) / out_a) as u32 & 255;
                let g = ((sg * sa + dg * da * (1.0 - sa)) / out_a) as u32 & 255;
                let b = ((sb * sa + db * da * (1.0 - sa)) / out_a) as u32 & 255;
                let a = ((out_a * 255.0).round() as u32) & 255;
                self.picture_data.pixels[idx] = (a << 24) | (r << 16) | (g << 8) | b;
            }
        }
    }

    /// 对应私有 `threshold0()`：`BitmapData.threshold(..., "==", bg, 0, 0xC0C0C0, true)`。
    pub fn threshold0(&mut self) {
        let orig = self.original_or_picture();
        let bg = Self::background_color(&orig);
        let mask: u32 = 12_632_256; // 12632256 = 0xC0C0C0
        let w = self.picture_data.width as usize;
        let h = self.picture_data.height as usize;
        for y in 0..h {
            for x in 0..w {
                let idx = y * w + x;
                if x >= orig.width as usize || y >= orig.height as usize {
                    continue;
                }
                let sp = orig.pixels[y * orig.width as usize + x];
                self.picture_data.pixels[idx] = if (sp & mask) == (bg & mask) {
                    0
                } else {
                    sp
                };
            }
        }
    }

    /// 对应拼写为 `theshold1()` 的阈值实验：`range/hMult/sMult/lMult` 在反编译
    /// 中均未赋值，参与运算得 `NaN`，`ColorUtils.inRange(...)` 恒为假，因此
    /// `hslThreshold` 的合成函数返回原像素（不改变照片）。
    pub fn theshold1(&mut self) {
        let orig = self.original_or_picture();
        let bg = Self::background_color(&orig);
        let hsl = ColorUtils::rgb_to_hsl(bg);
        let range = f64::NAN;
        let h_mult = f64::NAN;
        let s_mult = f64::NAN;
        let l_mult = f64::NAN;
        let mut max_h = hsl[0] + range * h_mult;
        max_h -= if max_h > 360.0 { 360.0 } else { 0.0 };
        let mut min_h = hsl[0] - range * h_mult;
        min_h += if min_h < 0.0 { 360.0 } else { 0.0 };
        let max_s = hsl[1] + range * s_mult;
        let min_s = hsl[1] - range * s_mult;
        let max_l = hsl[2] + range * l_mult;
        let min_l = hsl[2] - range * l_mult;
        let src = self.picture_data.clone();
        ColorUtils::hsl_threshold(
            &mut self.picture_data,
            &src,
            &self.rect,
            |h, s, l| {
                ColorUtils::in_range(h, max_h, min_h)
                    && ColorUtils::in_range(s, max_s, min_s)
                    && ColorUtils::in_range(l, max_l, min_l)
            },
            ColorUtils::empty_pixel32,
        );
    }

    /// 对应私有 `threshold2()`：`hslRange/hMult` 未赋值导致 `maxH/minH = NaN`，
    /// 闭包中的 HSL 条件恒假，照片不变。
    pub fn threshold2(&mut self) {
        let orig = self.original_or_picture();
        let bg = Self::background_color(&orig);
        let rgb = ColorUtils::rgb_to_comp(bg);
        let range = 255.0 / self.slider.value();
        let max_r = rgb[0] as f64 + range;
        let min_r = rgb[0] as f64 - range;
        let max_g = rgb[1] as f64 + range;
        let min_g = rgb[1] as f64 - range;
        let max_b = rgb[2] as f64 + range;
        let min_b = rgb[2] as f64 - range;
        let hsl = ColorUtils::rgb_to_hsl(bg);
        let hsl_range = f64::NAN;
        let h_mult = f64::NAN;
        let mut max_h = hsl[0] + hsl_range * h_mult;
        max_h -= if max_h > 360.0 { 360.0 } else { 0.0 };
        let mut min_h = hsl[0] - hsl_range * h_mult;
        min_h += if min_h < 0.0 { 360.0 } else { 0.0 };
        let src = self.picture_data.clone();
        ColorUtils::rgb_threshold(
            &mut self.picture_data,
            &src,
            &self.rect,
            |r, g, b| {
                let ok = ColorUtils::in_range(r as f64, max_r, min_r)
                    && ColorUtils::in_range(g as f64, max_g, min_g)
                    && ColorUtils::in_range(b as f64, max_b, min_b);
                let c = (r << 16) | (g << 8) | b;
                let hsl = ColorUtils::rgb_to_hsl(c);
                ok && ColorUtils::in_range(hsl[0], max_h, min_h)
            },
            ColorUtils::empty_pixel32,
        );
    }

    /// 对应私有 `threshold3()`：`blur` 未赋值（`NaN`）、`range/hMult/sMult/lMult`
    /// 未赋值（`NaN`），无像素变化。
    pub fn threshold3(&mut self) {
        let orig = self.original_or_picture();
        let bg = Self::background_color(&orig);
        let hsl = ColorUtils::rgb_to_hsl(bg);
        let range = f64::NAN;
        let h_mult = f64::NAN;
        let s_mult = f64::NAN;
        let l_mult = f64::NAN;
        let mut max_h = hsl[0] + range * h_mult;
        max_h -= if max_h > 360.0 { 360.0 } else { 0.0 };
        let mut min_h = hsl[0] - range * h_mult;
        min_h += if min_h < 0.0 { 360.0 } else { 0.0 };
        let max_s = hsl[1] + range * s_mult;
        let min_s = hsl[1] - range * s_mult;
        let max_l = hsl[2] + range * l_mult;
        let min_l = hsl[2] - range * l_mult;
        // BlurFilter(NaN, NaN, HIGH) 无可用实现；无赋值模糊 -> 视为原图副本。
        let src = self.picture_data.clone();
        let rect = Rectangle::new(0.0, 0.0, self.picture_data.width as f64, self.picture_data.height as f64);
        ColorUtils::hsl_threshold(
            &mut self.picture_data,
            &src,
            &rect,
            |h, s, l| {
                ColorUtils::in_range(h, max_h, min_h)
                    && ColorUtils::in_range(s, max_s, min_s)
                    && ColorUtils::in_range(l, max_l, min_l)
            },
            ColorUtils::empty_pixel32,
        );
    }

    /// 对应私有 `threshold4()`：`distance:uint` 未赋值，比较恒假，照片不变。
    pub fn threshold4(&mut self) {
        let orig = self.original_or_picture();
        let bg = Self::background_color(&orig);
        let rgb = ColorUtils::rgb_to_comp(bg);
        let distance = f64::NAN;
        let src = self.picture_data.clone();
        ColorUtils::rgb_threshold(
            &mut self.picture_data,
            &src,
            &self.rect,
            |r, g, b| {
                (rgb[0] as f64 - r as f64).abs() as f64
                    + (rgb[1] as f64 - g as f64).abs() as f64
                    + (rgb[2] as f64 - b as f64).abs() as f64
                    <= distance
            },
            ColorUtils::empty_pixel32,
        );
    }

    /// 对应私有 `threshold5()`：RGB 范围阈值 + 背景标记近似不透明 + 角点泛洪。
    pub fn threshold5(&mut self) {
        let orig = self.original_or_picture();
        let rgb = ColorUtils::rgb_to_comp(Self::background_color(&orig));
        let range = self.slider.value();
        let max_r = rgb[0] as f64 + range;
        let min_r = rgb[0] as f64 - range;
        let max_g = rgb[1] as f64 + range;
        let min_g = rgb[1] as f64 - range;
        let max_b = rgb[2] as f64 + range;
        let min_b = rgb[2] as f64 - range;
        let mut clone = orig.clone();
        let source = clone.clone();
        ColorUtils::rgb_threshold(
            &mut clone,
            &source,
            &self.rect,
            |r, g, b| {
                ColorUtils::in_range(r as f64, max_r, min_r)
                    && ColorUtils::in_range(g as f64, max_g, min_g)
                    && ColorUtils::in_range(b as f64, max_b, min_b)
            },
            |p, flag| if flag { 4_261_412_864 } else { p },
        );
        let pic_width = self.picture_data.width as i32;
        Self::flood_fill(&mut clone, 0, 0, 0);
        Self::flood_fill(&mut clone, pic_width, 0, 0);
        self.clone_bitmap = Some(clone.clone());
        self.clone_bitmap_disposed = true;
        self.composite_clone_over_picture(&clone);
    }

    /// 对应私有 `threshold6()`：记录 Shader 参数（`upperLimit/lowerLimit/replacement`），
    /// 用 CPU 范围替换近似 `ShaderFilter` 后叠加。
    pub fn threshold6(&mut self) {
        let orig = self.original_or_picture();
        let rgb = ColorUtils::rgb_to_comp(Self::background_color(&orig));
        let r = rgb[0] as f64;
        let g = rgb[1] as f64;
        let b = rgb[2] as f64;
        let s = self.slider.value();
        let upper_r = 1.0_f64.min((r + s) / 255.0);
        let lower_r = 0.0_f64.max((r - s) / 255.0);
        let upper_g = 1.0_f64.min((g + s) / 255.0);
        let lower_g = 0.0_f64.max((g - s) / 255.0);
        let upper_b = 1.0_f64.min((b + s) / 255.0);
        let lower_b = 0.0_f64.max((b - s) / 255.0);
        self.rgb_shader_upper_limit = Some([upper_r, upper_g, upper_b]);
        self.rgb_shader_lower_limit = Some([lower_r, lower_g, lower_b]);
        self.rgb_shader_replacement = Some([0.0, 0.0, 0.0, 254.0 / 255.0]);
        let mut clone = orig.clone();
        let replacement: u32 = 0xFE00_0000;
        for p in clone.pixels.iter_mut() {
            let rn = ((*p >> 16) & 255) as f64 / 255.0;
            let gn = ((*p >> 8) & 255) as f64 / 255.0;
            let bn = (*p & 255) as f64 / 255.0;
            if rn >= lower_r
                && rn <= upper_r
                && gn >= lower_g
                && gn <= upper_g
                && bn >= lower_b
                && bn <= upper_b
            {
                *p = replacement;
            }
        }
        let pic_width = self.picture_data.width as i32;
        Self::flood_fill(&mut clone, 0, 0, 0);
        Self::flood_fill(&mut clone, pic_width, 0, 0);
        self.clone_bitmap = Some(clone.clone());
        self.clone_bitmap_disposed = true;
        self.composite_clone_over_picture(&clone);
    }

    /// 对应私有 `threshold7()`：`hMult/sMult/lMult` 未赋值（HSL 阈值恒假），
    /// 但 `range`、`maxS/minS`、`maxL/minL` 有效；仍按原版对 `_originalData`
    /// 副本执行角点泛洪并叠加到照片。
    pub fn threshold7(&mut self) {
        let orig = self.original_or_picture();
        let hsl = ColorUtils::rgb_to_hsl(Self::background_color(&orig));
        let range = self.slider.value();
        let h_mult = f64::NAN;
        let s_mult = f64::NAN;
        let l_mult = f64::NAN;
        let mut max_h = hsl[0] + range * h_mult;
        max_h -= if max_h > 360.0 { 360.0 } else { 0.0 };
        let mut min_h = hsl[0] - range * h_mult;
        min_h += if min_h < 0.0 { 360.0 } else { 0.0 };
        let max_s = hsl[1] + 0.2;
        let min_s = hsl[1] - 0.2;
        let max_l = hsl[2] + 0.4;
        let min_l = hsl[2] - 0.4;
        let _ = s_mult;
        let _ = l_mult;
        let mut clone = orig.clone();
        let source = clone.clone();
        ColorUtils::hsl_threshold(
            &mut clone,
            &source,
            &self.rect,
            |h, s, l| {
                ColorUtils::in_range(h, max_h, min_h)
                    && ColorUtils::in_range(s, max_s, min_s)
                    && ColorUtils::in_range(l, max_l, min_l)
            },
            |p, flag| if flag { 4_261_412_864 } else { p },
        );
        let pic_width = self.picture_data.width as i32;
        Self::flood_fill(&mut clone, 0, 0, 0);
        Self::flood_fill(&mut clone, pic_width, 0, 0);
        self.clone_bitmap = Some(clone.clone());
        self.clone_bitmap_disposed = true;
        self.composite_clone_over_picture(&clone);
    }

    /// 对应私有 `threshold8()`：Canny 边缘检测（原版 `InspiritCannyEdgeDetector`，
    /// 阈值 `low=0.02`、`high=slider.value`）后叠加到照片。
    ///
    /// 无 AGAL shader 运行时，采用 `inspirit` 模块的 CPU 近似。
    pub fn threshold8(&mut self) {
        let orig = self.original_or_picture();
        let mut clone = orig.clone();
        self.clone_bitmap = Some(clone.clone());
        let mut detector = InspiritCannyEdgeDetector::new(0.02, self.slider.value());
        let edges = detector.detect(&clone);
        detector.width = clone.width;
        detector.height = clone.height;
        self.edge_detector = Some(detector);
        // detectEdgesBold 在输入位图上原位输出边缘；这里用近似结果覆盖副本。
        clone = edges;
        let pic_width = self.picture_data.width as i32;
        Self::flood_fill(&mut clone, 0, 0, 0);
        Self::flood_fill(&mut clone, pic_width, 0, 0);
        self.clone_bitmap = Some(clone.clone());
        self.clone_bitmap_disposed = true;
        self.composite_clone_over_picture(&clone);
    }
}

impl Deref for WebCamPane {
    type Target = DialogBox;
    fn deref(&self) -> &Self::Target {
        &self.dialog
    }
}

impl DerefMut for WebCamPane {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.dialog
    }
}

impl Default for WebCamPane {
    fn default() -> Self {
        Self::new(None)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn solid(w: u32, h: u32, color: u32) -> BitmapData {
        BitmapData::from_pixels(w, h, vec![color; (w * h) as usize])
    }

    #[test]
    fn constructor_widgets_state_and_slider_quirk() {
        let mut pane = WebCamPane::new(Some("savePhoto".to_string()));
        assert_eq!(pane.dialog.title_text(), Some("Camera"));
        assert_eq!(pane.dialog.buttons.len(), 2);
        assert_eq!(pane.dialog.buttons[0].label(), Some("Save"));
        assert_eq!(pane.dialog.buttons[1].label(), Some("Close"));
        assert_eq!(pane.rect.width, 320.0);
        assert_eq!(pane.rect.height, 240.0);
        assert_eq!(pane.picture_data.width, 320);
        assert_eq!(pane.picture_data.height, 240);
        assert_eq!(pane.video_smoothing, true);
        assert!(pane.video_camera_attached);
        assert!(pane.video_visible);
        assert!(!pane.picture_visible);
        assert!(!pane.check_box_visible);
        assert!(!pane.label_visible);
        assert!(!pane.slider_visible);
        assert_eq!(pane.check_box.button.x, 10.0);
        assert_eq!(pane.check_box.button.y, 245.0);
        assert_eq!(pane.label_text, "Remove Background");
        assert_eq!(pane.label_x, 25.0);
        assert_eq!(pane.label_y, 250.0);
        assert_eq!(pane.label_format.size, 10.0);
        assert!(pane.label_format.bold);
        assert_eq!(pane.slider.max_value, 0.33);
        assert_eq!(pane.slider.min_value, 0.02);
        assert_eq!(pane.slider.x, 10.0);
        assert_eq!(pane.slider.y, 265.0);
        // 构造中 value=0.3 生效：thumb_x = (0.3-0.02)/(0.33-0.02)*100
        let expected_thumb = (0.3 - 0.02) / (0.33 - 0.02) * 100.0;
        assert!((pane.slider.thumb_x - expected_thumb).abs() < 1e-9);
        assert!(pane.slider.take_events().is_empty());
        assert_eq!(pane.clone_bitmap_blend_mode, "alpha");
        assert_eq!(pane.state(), None);
        assert_eq!(pane.container.width, 320.0);
        assert!((pane.container.height - CONTAINER_HEIGHT).abs() < 1e-9);
        // state setter 仅切换可见性
        pane.set_state(WebCamPaneState::PICTURE);
        assert!(pane.picture_visible);
        assert!(!pane.video_visible);
        assert!(pane.check_box_visible);
        assert!(pane.label_visible);
        assert!(pane.slider_visible);
        pane.set_state(WebCamPaneState::CAMERA);
        assert!(!pane.picture_visible);
        assert!(pane.video_visible);
        assert!(!pane.check_box_visible);
        assert!(!pane.label_visible);
        assert!(!pane.slider_visible);
        // 未知 state 只改状态串
        pane.set_state("other");
        assert_eq!(pane.state(), Some("other"));
        assert!(pane.video_visible);
        // fixLayout 后尺寸（widget 320 -> +30 = 350；高度 > 300）
        pane.fix_layout();
        assert_eq!(pane.width(), 350.0);
        assert!(pane.height() > 300.0);
        assert_eq!(pane.dialog.widget.as_ref().unwrap().x, 15.0);
    }

    #[test]
    fn take_picture_save_close_and_slider_ignored() {
        let mut pane = WebCamPane::new(Some("savePhoto".to_string()));
        // 注入 320x240 红色帧
        pane.video_frame = Some(solid(320, 240, 0xFFFF0000));
        pane.take_picture();
        assert_eq!(pane.state(), Some(WebCamPaneState::PICTURE));
        assert!(pane.picture_visible);
        assert!(pane.original_data.is_some());
        assert_eq!(pane.picture_data.pixels[0], 0xFFFF0000);
        assert_eq!(pane.original_data.as_ref().unwrap().pixels[0], 0xFFFF0000);
        assert!(!pane.check_box.is_on());
        // Slider value=6 越界：保持 0.3 左右，不派发事件
        assert!((pane.slider.value() - 0.3).abs() < 1e-9);
        assert!(pane.slider.take_events().is_empty());
        // savePicture 调用回调，传副本
        pane.save_picture();
        assert_eq!(pane.save_count, 1);
        assert_eq!(pane.saved_bitmaps.len(), 1);
        assert_eq!(pane.saved_bitmaps[0].pixels[0], 0xFFFF0000);
        assert_eq!(pane.callback_events, vec!["savePhoto".to_string()]);
        // 无 saveFunc 时不记录回调/快照
        let mut pane2 = WebCamPane::new(None);
        pane2.save_picture();
        assert_eq!(pane2.save_count, 1);
        assert!(pane2.saved_bitmaps.is_empty());
        assert!(pane2.callback_events.is_empty());
        // 点击按钮
        pane.click_save_button();
        assert_eq!(pane.save_count, 2);
        pane.parent_attached = true;
        pane.click_close_button();
        assert!(pane.closed);
        assert!(!pane.video_camera_attached);
        assert!(!pane.parent_attached);
        assert_eq!(pane.cancel_calls, 0); // closeDialog 移除 parent 不调用 cancel()
    }

    #[test]
    fn threshold0_mask_and_toggle_background() {
        // 位图 320x240：顶部两角区域全为背景色 0xFF8040C0，由
        // ColorUtils.get_background_color 平均得 bg = 0x8040C0。
        let mut orig = BitmapData::from_pixels(320, 240, vec![0xFF8040C0; 320 * 240]);
        // 非角区域放两个掩码不同的像素
        let p2_idx = 100 * 320 + 100;
        orig.pixels[p2_idx] = 0xFFC0C0C0; // & 0xC0C0C0 = 0xC0C0C0 != 0x8040C0
        let p3_idx = 101 * 320 + 100;
        orig.pixels[p3_idx] = 0xFF404040; // & 0xC0C0C0 = 0x404040 != 0x8040C0
        let mut pane = WebCamPane::new(None);
        // 目标照片初始为别的颜色，threshold0 会 copySource 或写 0
        pane.picture_data = solid(320, 240, 0xFF00FF00);
        pane.original_data = Some(orig.clone());
        pane.threshold0();
        // 背景像素被清为透明 0
        assert_eq!(pane.picture_data.pixels[0], 0);
        // 不匹配像素 copySource：复制 originalData 的像素
        assert_eq!(pane.picture_data.pixels[p2_idx], 0xFFC0C0C0);
        assert_eq!(pane.picture_data.pixels[p3_idx], 0xFF404040);

        // toggle_background 恢复 original_data；复选框开启时运行 threshold8
        let orig8 = solid(320, 240, 0xFF112233);
        pane.original_data = Some(orig8.clone());
        pane.check_box.set_on(false);
        pane.toggle_background();
        assert_eq!(pane.picture_data.pixels[0], 0xFF112233);
        assert!(pane.edge_detector.is_none());
        pane.check_box.set_on(true);
        pane.toggle_background();
        assert!(pane.edge_detector.is_some());
        let det = pane.edge_detector.as_ref().unwrap();
        assert_eq!((det.width, det.height), (320, 240));
        assert!((det.low_threshold - 0.02).abs() < 1e-9);
        assert!((det.high_threshold - pane.slider.value()).abs() < 1e-9);
    }

    #[test]
    fn threshold5_6_7_8_record_clone_and_shader_params() {
        let mut pane = WebCamPane::new(None);
        // 背景为纯蓝 (0,0,255) 填充两角区域；前景红点放在中央 (100,100)
        let mut px = vec![0xFF0000FFu32; 320 * 240];
        px[100 * 320 + 100] = 0xFFFF0000;
        let orig = BitmapData::from_pixels(320, 240, px);
        pane.original_data = Some(orig.clone());
        pane.picture_data = orig.clone();

        // threshold5：背景 RGB 范围 ±slider.value（±0.3）标记为 0xFE000000，
        // 角点 floodFill 将相连背景透明化；红点不在阈值内保持原色。
        pane.threshold5();
        let cb = pane.clone_bitmap.as_ref().unwrap();
        assert!(pane.clone_bitmap_disposed);
        assert_eq!(cb.pixels[0], 0); // 背景被 floodFill 清为透明
        assert_eq!(cb.pixels[100 * 320 + 100], 0xFFFF0000);
        // 叠加到旧照片上：红点保留，背景透明处露出旧照片蓝色
        assert_eq!(pane.picture_data.pixels[100 * 320 + 100], 0xFFFF0000);
        assert_eq!(pane.picture_data.pixels[0], 0xFF0000FF);

        // threshold6：记录 shader 参数；背景蓝 -> r/g upper=s/255, b upper=1
        let mut pane = WebCamPane::new(None);
        pane.original_data = Some(orig.clone());
        pane.picture_data = orig.clone();
        pane.threshold6();
        let upper = pane.rgb_shader_upper_limit.unwrap();
        let lower = pane.rgb_shader_lower_limit.unwrap();
        let repl = pane.rgb_shader_replacement.unwrap();
        let s = pane.slider.value();
        assert!((upper[0] - (s / 255.0)).abs() < 1e-12);
        assert!((upper[1] - (s / 255.0)).abs() < 1e-12);
        assert!((upper[2] - 1.0).abs() < 1e-12);
        assert!((lower[0] - 0.0).abs() < 1e-12);
        assert!((lower[2] - (255.0 - s) / 255.0).abs() < 1e-12);
        assert_eq!(repl[3], 254.0 / 255.0);
        assert!(pane.clone_bitmap.is_some());
        assert!(pane.clone_bitmap_disposed);

        // threshold7 与 threshold8 不 panic 且设置 clone_bitmap
        let mut pane = WebCamPane::new(None);
        pane.original_data = Some(orig.clone());
        pane.picture_data = orig.clone();
        pane.threshold7();
        assert!(pane.clone_bitmap.is_some());
        assert!(pane.clone_bitmap_disposed);
        let mut pane = WebCamPane::new(None);
        pane.original_data = Some(orig.clone());
        pane.picture_data = orig.clone();
        pane.threshold8();
        assert!(pane.clone_bitmap.is_some());
        assert!(pane.clone_bitmap_disposed);
        assert!(pane.edge_detector.is_some());
        // threshold1/2/3/4 不改变照片（Uninitialized/NaN 局部变量原样保留）
        let mut pane_noop = WebCamPane::new(None);
        pane_noop.picture_data = orig.clone();
        pane_noop.original_data = Some(orig.clone());
        let before = pane_noop.picture_data.clone();
        pane_noop.theshold1();
        pane_noop.threshold2();
        pane_noop.threshold3();
        pane_noop.threshold4();
        assert_eq!(pane_noop.picture_data, before);
    }

    #[test]
    fn slider_event_triggers_update_only_when_checkbox_on() {
        let mut pane = WebCamPane::new(None);
        let orig = solid(320, 240, 0xFF00FF00);
        pane.original_data = Some(orig.clone());
        pane.picture_data = orig.clone();
        // 复选框关闭：setValue 有效但 updateBackground 不做事
        assert!(pane.set_slider_value(0.2));
        assert!(pane.edge_detector.is_none());
        // 模拟用户点击复选框：click 切换为开并执行 toggleBackground -> threshold8
        pane.check_box.set_on(false);
        assert!(pane.click_checkbox());
        assert!(pane.check_box.is_on());
        assert!(pane.edge_detector.is_some());
        // 再次点击：关，toggleBackground 仍恢复 originalData（不跑 threshold8）
        let prev_detector_low = pane.edge_detector.as_ref().unwrap().low_threshold;
        assert!(!pane.click_checkbox());
        assert!(!pane.check_box.is_on());
        assert_eq!(pane.edge_detector.as_ref().unwrap().low_threshold, prev_detector_low);
    }
}
